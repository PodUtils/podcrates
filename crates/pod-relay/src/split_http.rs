//! Split-HTTP relay transport (`/s/<sid>`): carries a full-duplex byte stream
//! over bounded HTTP/1.1 `POST` (client-to-target) and `GET` (target-to-client,
//! capped at 256 KiB per response with exact `Content-Length`) plus `DELETE` on
//! close. Passes L7 TLS-MITM proxies that strip `Upgrade: websocket` (such as
//! Squid 6.13 default `ssl_bump`) and proxies that buffer full HTTP responses,
//! while keeping Cloudflare SQLite Durable Object CPU per request under 10 ms.

use std::sync::Arc;
use std::time::Duration;

use pod_core::BoxedIo;
use pod_ws::{ConnectError, Trust};
mod pump;
use pump::{PumpConfig, pump};

use crate::context::Context;
use crate::http_road::conn::{Conn, Dial, request};
use crate::open::{self, CONNECT_TIMEOUT, Failure, OpenError, Request, Road, Tried};
use crate::relay::{Relay, parse_relay};
use crate::stream::{CloseSlot, PIPE, RelayStream};
use crate::token::{self, MintContext, Origin};

/// Maximum bytes transferred in one `POST` or bounded `GET` response (256 KiB).
pub const MAX_CHUNK: usize = 256 * 1024;
/// Wait in milliseconds on initial/piggybacked `POST`.
pub const POST_WAIT_MS: u64 = 30;
/// Long-poll wait in milliseconds on bounded `GET`.
pub const GET_WAIT_MS: u64 = 2000;
/// Per-request HTTP timeout on the Split-HTTP transport.
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
/// Best-effort timeout for `DELETE /s/<sid>` teardown.
pub const CLOSE_TIMEOUT: Duration = Duration::from_secs(5);
/// Header signaling clean upstream TCP EOF from the relay.
pub const EOF_HEADER: &str = "x-relay-eof";

/// Transport used to carry an opened relay byte stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Transport {
    /// Standard WebSocket forward session (`/connect/<host>/<port>`).
    WebSocket,
    /// Split-HTTP forward session (`/s/<sid>`).
    SplitHttp,
}

/// An opened forward byte stream over either WebSocket or Split-HTTP, sharing
/// [`BoxedIo`] and `RelayBudget` / `Limits::own`.
pub struct OpenedStream {
    pub io: BoxedIo,
    pub relay: Relay,
    pub transport: Transport,
    pub cleartext: bool,
    /// The egress of the connection ([`crate::open::Opened::egress`]);
    /// `None` on Split-HTTP, which does not say.
    pub egress: Option<String>,
}

/// Parse a relay URL that may request Split-HTTP via `split+https://`,
/// `split+http://`, or a `?transport=split` query parameter. Returns
/// `(relay, prefer_split)`.
pub fn parse_relay_with_transport(value: &str) -> Result<(Relay, bool), String> {
    let trimmed = value.trim();
    let (without_prefix, prefix_split) = match trimmed.strip_prefix("split+") {
        Some(rest) => (rest, true),
        None => (trimmed, false),
    };
    let (base, query_split) = match without_prefix.split_once('?') {
        Some((head, query)) => {
            let mut split = false;
            let mut saw_transport = false;
            for pair in query.split('&').filter(|p| !p.is_empty()) {
                match pair.split_once('=') {
                    Some((k, v)) if k.eq_ignore_ascii_case("transport") && v.eq_ignore_ascii_case("split") => {
                        split = true;
                        saw_transport = true;
                    }
                    Some((k, v)) if k.eq_ignore_ascii_case("transport") && v.eq_ignore_ascii_case("ws") => {
                        split = false;
                        saw_transport = true;
                    }
                    _ => return Err(format!("bad relay {value:?}: unsupported query parameter {pair:?}")),
                }
            }
            if !saw_transport {
                return Err(format!("bad relay {value:?}: unsupported query parameter {query:?}"));
            }
            (head, split)
        }
        None => (without_prefix, false),
    };
    let relay = parse_relay(base)?;
    Ok((relay, prefix_split || query_split))
}

/// True when `err` indicates that an intermediary stripped or refused the
/// WebSocket upgrade (`426`, `200`, or a non-relay `400`/`403`/`405`/`501`).
pub fn is_ws_stripped(err: &OpenError) -> bool {
    match err {
        OpenError::Connect { error, .. } => {
            crate::way_refusal::upgrade_refused(error)
                || matches!(
                    error,
                    ConnectError::Refused { status: 426, .. } | ConnectError::Refused { status: 200, relay: false, .. }
                )
        }
        _ => false,
    }
}

/// Extract `(host, port)` from a forward path `/connect/<host>/<port>`.
pub fn parse_target_path(path: &str) -> Result<(String, u16), String> {
    let rest = path.strip_prefix("/connect/").ok_or_else(|| format!("not a forward path: {path:?}"))?;
    let (host, port_str) = rest.rsplit_once('/').ok_or_else(|| format!("missing port in path: {path:?}"))?;
    crate::relay::check_target(host).map_err(|e| e.to_string())?;
    let port = port_str.parse::<u16>().ok().filter(|p| *p != 0).ok_or_else(|| format!("bad port in path: {path:?}"))?;
    Ok((host.to_string(), port))
}

/// Open a forward byte stream over TLS: uses WebSocket by default and
/// automatically falls back to Split-HTTP when the WebSocket upgrade is
/// refused/stripped on the way (`426`, `200`, proxy `400`/`403`/`405`/`501`)
/// or when `ctx.settings.prefer_split` is set.
pub async fn open_stream(req: &Request<'_>, notes: &mut (dyn FnMut(&str) + Send)) -> Result<OpenedStream, Failure> {
    open_stream_with(req, notes, false).await
}

/// [`open_stream`] over plain HTTP/WS to stand-in relays on the loopback.
#[cfg(feature = "plain-ws")]
pub async fn open_stream_on_loopback(
    req: &Request<'_>,
    notes: &mut (dyn FnMut(&str) + Send),
) -> Result<OpenedStream, Failure> {
    open_stream_with(req, notes, true).await
}

async fn open_stream_with(
    req: &Request<'_>,
    notes: &mut (dyn FnMut(&str) + Send),
    plain_loopback: bool,
) -> Result<OpenedStream, Failure> {
    let (target_host, target_port) = parse_target_path(req.path).map_err(|why| Failure {
        attempts: vec![Tried::unnoted(
            req.relays.primary().host.clone(),
            OpenError::Connect { error: ConnectError::Config(why), origin: Origin::Environment },
        )],
    })?;
    if req.ctx.settings.prefer_split {
        return open_split_list(req, &target_host, target_port, plain_loopback).await;
    }
    let ws = if plain_loopback {
        #[cfg(feature = "plain-ws")]
        {
            open::open_on_loopback(req, notes).await
        }
        #[cfg(not(feature = "plain-ws"))]
        {
            unreachable!()
        }
    } else {
        open::open(req, notes).await
    };
    match ws {
        Ok(opened) => {
            let io =
                crate::stream::of_with_cap_refresh(opened.session, req.ctx, &opened.relay, req.trust, plain_loopback);
            let (relay, cleartext, egress) = (opened.relay, opened.cleartext, opened.egress);
            Ok(OpenedStream { io, relay, transport: Transport::WebSocket, cleartext, egress })
        }
        Err(ws_err) => {
            let stripped = ws_err.attempts.iter().any(|t| is_ws_stripped(&t.error));
            let offered = req
                .relays
                .hosts
                .iter()
                .any(|r| crate::forward_layer::kept::kept_now(&req.ctx.cache, r).is_some_and(|o| o.split));
            let retryable = ws_err.attempts.iter().any(|t| t.error.another_host_may_help());
            if !stripped && !(offered && retryable) {
                return Err(ws_err);
            }
            if stripped {
                notes("WebSocket upgrade refused on the way; trying Split-HTTP");
            } else {
                notes("WebSocket open failed on relay offering Split-HTTP; trying Split-HTTP");
            }
            match open_split_list(req, &target_host, target_port, plain_loopback).await {
                Ok(stream) => Ok(stream),
                Err(mut split_err) => {
                    let mut attempts = ws_err.attempts;
                    attempts.append(&mut split_err.attempts);
                    Err(Failure { attempts })
                }
            }
        }
    }
}

/// Stable-sort `hosts` so relays whose cached `/relays.json` advertises
/// Split-HTTP (`o.split == true`) are tried first, avoiding wasted RTTs on
/// WS-only regional/middleware hosts.
pub(crate) fn split_order(cache: &crate::cache::Cache, hosts: &[Relay]) -> Vec<Relay> {
    let mut ordered = hosts.to_vec();
    ordered.sort_by_key(|r| !crate::forward_layer::kept::kept_now(cache, r).is_some_and(|o| o.split));
    ordered
}

async fn open_split_list(
    req: &Request<'_>,
    target_host: &str,
    target_port: u16,
    plain_loopback: bool,
) -> Result<OpenedStream, Failure> {
    let primary = &req.relays.primary().host;
    let hosts = split_order(&req.ctx.cache, &req.relays.hosts);
    let mut attempts = Vec::new();
    for relay in &hosts {
        match open_split_for(
            req.ctx,
            relay,
            primary,
            req.relays.explicit,
            target_host,
            target_port,
            req.trust,
            plain_loopback,
        )
        .await
        {
            Ok(opened) => return Ok(opened),
            Err(error) => {
                let stop = !error.another_host_may_help();
                attempts.push(Tried { host: relay.host.clone(), road: Road::Tls, error, noted: false });
                if stop {
                    break;
                }
            }
        }
    }
    Err(Failure { attempts })
}

/// Open a single Split-HTTP session to `relay` targeting `target_host:target_port`.
#[allow(clippy::too_many_arguments)]
pub async fn open_split(
    ctx: &Context,
    relay: &Relay,
    explicit: bool,
    target_host: &str,
    target_port: u16,
    trust: &Trust,
    plain_loopback: bool,
) -> Result<OpenedStream, OpenError> {
    open_split_for(ctx, relay, &relay.host, explicit, target_host, target_port, trust, plain_loopback).await
}

#[allow(clippy::too_many_arguments)]
async fn open_split_for(
    ctx: &Context,
    relay: &Relay,
    primary: &str,
    explicit: bool,
    target_host: &str,
    target_port: u16,
    trust: &Trust,
    plain_loopback: bool,
) -> Result<OpenedStream, OpenError> {
    if ctx.settings.offline {
        return Err(OpenError::Offline);
    }
    let mint_ctx = MintContext { ctx, relay, trust, timeout: CONNECT_TIMEOUT };
    let mut tok = obtain_token(&mint_ctx, plain_loopback).await?;
    let extra = ctx.way.extra(&relay.host).map_err(|error| OpenError::Connect { error, origin: tok.origin })?;
    let dial = make_dial(ctx, relay, trust, plain_loopback);
    let authority = relay.name();
    let user_agent = ctx.way.user_agent.clone();
    let sid = random_sid().map_err(|why| OpenError::Connect { error: ConnectError::Http(why), origin: tok.origin })?;
    let query = target_query(target_host, target_port);

    let mut conn = Conn::new(dial.clone());
    let mut initial = send_open_post(&mut conn, &user_agent, &authority, &sid, &query, tok.secret(), &extra).await;

    // A cached token rejected with a relay 403 on TLS: forget and re-mint once.
    // Skip re-mint on policy refusal or proxy/cover 403.
    if !plain_loopback
        && tok.origin == Origin::Cache
        && let Err(refused @ ConnectError::Refused { status: 403, body, .. }) = &initial
        && !open::is_policy_refusal(body)
        && !crate::way_refusal::upgrade_refused(refused)
    {
        token::forget(ctx, &token::token_key(relay));
        tok = token::obtain(&mint_ctx, true).await.map_err(OpenError::Token)?;
        conn = Conn::new(dial.clone());
        initial = send_open_post(&mut conn, &user_agent, &authority, &sid, &query, tok.secret(), &extra).await;
    }

    let (first_rx, first_eof) = initial.map_err(|error| OpenError::Connect { error, origin: tok.origin })?;
    let secret = tok.secret().to_string();
    drop(tok);

    // Adopt relay limits from primary pool while preserving any existing
    // `ctx.in_use()` limits when dialing non-primary hosts with no standalone
    // pool file, then apply `relay::adopt` (covering explicit & default hosts).
    let prev = ctx.in_use();
    let cached = crate::pool::cached_limits(&ctx.cache, primary);
    let merged = crate::pool::Limits {
        idle_timeout_ms: cached.idle_timeout_ms.or(prev.idle_timeout_ms),
        max_session_ms: cached.max_session_ms.or(prev.max_session_ms),
        max_session_bytes: cached.max_session_bytes.or(prev.max_session_bytes),
        max_reverse_session_bytes: cached.max_reverse_session_bytes.or(prev.max_reverse_session_bytes),
        reverse_queue_bytes: cached.reverse_queue_bytes.or(prev.reverse_queue_bytes),
        max_frame_bytes: cached.max_frame_bytes.or(prev.max_frame_bytes),
        http_forms: cached.http_forms.or(prev.http_forms),
        own: false,
    };
    ctx.set_in_use(merged);
    crate::relay::adopt(ctx, explicit, relay);
    if !plain_loopback && (explicit || crate::relay::default_deployment(&relay.host)) {
        crate::relay::spawn_offer_refresh(ctx.clone(), relay.clone(), trust.clone());
    }

    let (ours, theirs) = tokio::io::duplex(PIPE);
    let (drop_tx, drop_rx) = tokio::sync::oneshot::channel();
    let close: CloseSlot = Arc::default();
    let cfg = PumpConfig {
        tx_conn: conn,
        dial,
        user_agent,
        authority,
        sid,
        query,
        token: secret,
        extra: extra.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        first_rx,
        first_eof,
        close: close.clone(),
        drop_rx,
        ctx: ctx.clone(),
        relay: relay.clone(),
        trust: trust.clone(),
        plain_loopback,
    };
    tokio::spawn(pump(theirs, cfg));
    let io: BoxedIo = Box::new(RelayStream { inner: ours, close, _drop_tx: Some(drop_tx) });
    Ok(OpenedStream { io, relay: relay.clone(), transport: Transport::SplitHttp, cleartext: false, egress: None })
}

async fn obtain_token(mint_ctx: &MintContext<'_>, plain_loopback: bool) -> Result<token::Token, OpenError> {
    if plain_loopback {
        token::kept(mint_ctx).map_err(OpenError::Token)?.ok_or_else(|| {
            OpenError::Token(token::TokenError::Connect(ConnectError::Config(
                "plain http:// to a relay on the loopback takes the token of the settings".into(),
            )))
        })
    } else {
        token::obtain(mint_ctx, false).await.map_err(OpenError::Token)
    }
}

fn make_dial(ctx: &Context, relay: &Relay, trust: &Trust, plain_loopback: bool) -> Dial {
    let way = ctx.way.clone();
    let host = relay.host.clone();
    let port = relay.port;
    let trust = trust.clone();
    Arc::new(move || {
        let (way, host, trust) = (way.clone(), host.clone(), trust.clone());
        Box::pin(async move {
            if plain_loopback {
                #[cfg(feature = "plain-ws")]
                {
                    let tcp = pod_ws::plain::loopback_tcp(&host, port, CONNECT_TIMEOUT).await?;
                    Ok(Box::new(tcp) as crate::http_road::conn::BoxIo)
                }
                #[cfg(not(feature = "plain-ws"))]
                {
                    Err(ConnectError::Config("plain-ws feature is not enabled".into()))
                }
            } else {
                let (tls, _) = way.open_tls(&host, port, &host, &trust, CONNECT_TIMEOUT, &[b"http/1.1"]).await?;
                Ok(Box::new(tls) as crate::http_road::conn::BoxIo)
            }
        })
    })
}

fn target_query(host: &str, port: u16) -> String {
    let encoded = host.replace(':', "%3A");
    format!("host={encoded}&port={port}")
}

fn random_sid() -> Result<String, String> {
    use pod_core::entropy::Entropy as _;
    let mut bytes = [0u8; 16];
    pod_core::entropy::OsEntropy
        .fill(&mut bytes)
        .map_err(|_| "no random bytes for Split-HTTP session id".to_string())?;
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

pub(super) fn auth_headers<'a>(token: &'a str, extra: &'a [(String, String)]) -> Vec<(&'a str, &'a str)> {
    let mut out = Vec::with_capacity(extra.len() + 1);
    if !token.is_empty() {
        out.push(("X-Relay-Token", token));
    }
    for (k, v) in extra {
        out.push((k.as_str(), v.as_str()));
    }
    out
}

async fn send_open_post(
    conn: &mut Conn,
    user_agent: &str,
    authority: &str,
    sid: &str,
    query: &str,
    token: &str,
    extra: &pod_ws::Extra,
) -> Result<(Vec<u8>, bool), ConnectError> {
    let path = format!("/s/{sid}?{query}&piggyback=1&max={MAX_CHUNK}&wait={POST_WAIT_MS}");
    let mut headers = Vec::new();
    if !token.is_empty() {
        headers.push(("X-Relay-Token", token));
    }
    headers.extend(extra.iter());
    let head_bytes = request("POST", user_agent, authority, &path, &headers, Some(0));
    let head = conn.ask(&head_bytes, &[], REQUEST_TIMEOUT).await?;
    if !(200..300).contains(&head.status) {
        let body = conn.drop_body(&head, Duration::from_secs(3)).await;
        let relay = head.header(pod_ws::client::ANSWER_HEADER) == Some(pod_ws::client::ANSWER);
        return Err(ConnectError::Refused {
            status: head.status,
            body: if body.is_empty() { head.reason } else { body },
            relay,
        });
    }
    let eof = head.header(EOF_HEADER).is_some_and(|v| v.trim() == "1");
    let body = conn.whole(&head, MAX_CHUNK, REQUEST_TIMEOUT).await?;
    Ok((body, eof))
}

#[cfg(test)]
#[path = "split_http/tests.rs"]
mod tests;
