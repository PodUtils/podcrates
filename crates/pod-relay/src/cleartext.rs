//! The cleartext road on the relay's port (podssh T-326, the operator's ruling
//! podssh Q45), tried last by [`mod@crate::open`]: once each relay host failed, one host
//! of each deployment whose TLS failed on the way
//! ([`pod_ws::cleartext::tls_failed`]) is asked in cleartext, through the
//! same proxy, for a token of one session (`POST /v1/mint?once=1`, signed by
//! this client's key where the relay asks, podssh T-448), and the upgrade goes with
//! it, in cleartext too. No other token goes on this road: not the cache's,
//! not the one that the user gave. The token of one session is never cached,
//! and a relay whose answer does not say `"once": true`, with an end within
//! [`ONCE_MAX_MS`], gets no upgrade. Each hop reads the target and that
//! token; SSH inside stays end to end. The relay role serves the road; the
//! default relay's edge serves TLS alone on its port, so its mint is refused
//! there. The word `no` of `Settings::cleartext` turns it off.

use std::time::Duration;

use pod_core::entropy::OsEntropy;
use pod_identity::file;
use pod_proxy::http::Response;
use pod_ws::{ConnectError, Endpoint, RelaySession, Trust, WsClientConfig};
use serde::Deserialize;
use zeroize::Zeroizing;

pub use crate::cleartext_mint::MintError;
use crate::context::Context;
use crate::open::{CONNECT_TIMEOUT, HOST_DEADLINE, OpenError, Tried};
use crate::relay::Relay;
use crate::token::{self, Origin, TokenError};

/// The longest life of a token of one session that the client sends in
/// cleartext: the relay role's live 5 minutes.
pub const ONCE_MAX_MS: i64 = 10 * 60 * 1000;

/// The mint, and the query that asks it for a token of one session.
const MINT: &str = "/v1/mint";
const ONCE: &str = "?once=1";

/// The largest answer of the mint read.
const MINT_BODY: usize = 64 * 1024;

/// Whether the road is on: unset, empty or yes; no turns it off; another
/// word is refused, with why, which names the setting `name`.
pub fn on_from(value: Option<&str>, name: &str) -> Result<bool, String> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "yes" | "on" | "true" | "1") => Ok(true),
        Some("no" | "off" | "false" | "0") => Ok(false),
        Some(_) => Err(format!("{name}: yes or no")),
    }
}

/// [`on_from`] of the settings of `ctx`.
pub fn on(ctx: &Context) -> Result<bool, String> {
    on_from(ctx.settings.cleartext.as_deref(), &ctx.settings.names.cleartext)
}

/// Whether a host's failure is one that the cleartext road may pass: TLS
/// itself failed once the connection opened, for the mint or the upgrade.
pub fn may_help(e: &OpenError) -> bool {
    match e {
        OpenError::Connect { error, .. } | OpenError::Token(TokenError::Connect(error)) => {
            pod_ws::cleartext::tls_failed(error)
        }
        _ => false,
    }
}

/// The hosts of `hosts` that the road tries, in order: those whose TLS
/// failed in `attempts`, the first of each deployment alone, as the hosts
/// of one deployment share their front, and so its answer.
pub fn hosts_for(hosts: &[Relay], attempts: &[Tried]) -> Vec<Relay> {
    let mut deployments: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for relay in hosts {
        let failed = attempts.iter().any(|t| t.host == relay.host && may_help(&t.error));
        let deployment = token::token_key(relay);
        if failed && !deployments.contains(&deployment) {
            deployments.push(deployment);
            out.push(relay.clone());
        }
    }
    out
}

/// Why the TLS of `host` failed in `attempts`, in plain words where the
/// words of TLS say it ([`pod_tls::handshake_cause`]: a certificate for another
/// name, one that no trusted CA signed), else the text of the error.
pub fn tls_cause(host: &str, attempts: &[Tried]) -> String {
    // Strict ECH has its own words, and no road in cleartext follows it:
    // its text is never searched for a certificate's words.
    let strict = attempts.iter().filter(|t| t.host == host).find_map(|t| match &t.error {
        OpenError::Connect { error: ConnectError::EchStrict(strict), .. }
        | OpenError::Token(TokenError::Connect(ConnectError::EchStrict(strict))) => Some(strict.to_string()),
        _ => None,
    });
    if let Some(words) = strict {
        return words;
    }
    let failed = attempts.iter().filter(|t| t.host == host && may_help(&t.error)).find_map(|t| match &t.error {
        OpenError::Connect { error, .. } | OpenError::Token(TokenError::Connect(error)) => Some(error),
        _ => None,
    });
    match failed {
        Some(error) => {
            let text = error.to_string();
            pod_tls::handshake_cause(&text).unwrap_or(text)
        }
        None => "no cause was kept".to_string(),
    }
}

/// The road after the TLS road failed with `attempts`: the session of the
/// first of [`hosts_for`] that opens, each within [`HOST_DEADLINE`], one at a
/// time; `notes` hears each step, with the cause of the TLS failure of each
/// host ([`tls_cause`]). The attempts that failed come with the session, as
/// [`Tried`] of the road [`crate::open::Road::Cleartext`], for [`crate::open::Failure`].
pub async fn last(
    ctx: &Context,
    hosts: &[Relay],
    attempts: &[Tried],
    path: &str,
    notes: &mut (dyn FnMut(&str) + Send),
) -> (Option<(Relay, RelaySession)>, Vec<Tried>) {
    let tried = hosts_for(hosts, attempts).into_iter().map(|r| {
        let cause = tls_cause(&r.host, attempts);
        (r, cause)
    });
    over(ctx, tried.collect(), path, notes).await
}

/// The road to `tried`, in order, each with the cause of its TLS failure,
/// as [`last`] takes it: the session of the first that opens, and the
/// attempts that failed before it, each as said by a note.
pub async fn over(
    ctx: &Context,
    tried: Vec<(Relay, String)>,
    path: &str,
    notes: &mut (dyn FnMut(&str) + Send),
) -> (Option<(Relay, RelaySession)>, Vec<Tried>) {
    let mut failed = Vec::new();
    if tried.is_empty() {
        return (None, failed);
    }
    match on(ctx) {
        Ok(true) => {}
        Ok(false) => return (None, failed),
        Err(why) => {
            notes(&format!("{why}; the cleartext road is not tried"));
            return (None, failed);
        }
    }
    let (app, name) = (&ctx.settings.names.app, &ctx.settings.names.cleartext);
    for (relay, cause) in tried {
        let shown = token::relay_name(&relay);
        notes(&format!(
            "each relay host failed, and the TLS of {shown} failed on the way ({cause}): {app} asks {shown} in \
             cleartext for a token of one session, and opens the session with it; each hop reads the target and \
             that token, and SSH inside stays end to end ({name}=no turns this off)"
        ));
        let error = match tokio::time::timeout(HOST_DEADLINE, attempt(ctx, &relay, path, CONNECT_TIMEOUT)).await {
            Ok(Ok(session)) => {
                notes(&format!("{shown} carries the session in cleartext, with a token of one session"));
                return (Some((relay, session)), failed);
            }
            Ok(Err(e)) => {
                notes(&format!("{shown} in cleartext: {}", words(&e)));
                e
            }
            Err(_) => {
                notes(&format!("{shown} in cleartext: no session within {} s", HOST_DEADLINE.as_secs()));
                OpenError::Deadline
            }
        };
        failed.push(Tried::cleartext(relay.host, error));
    }
    (None, failed)
}

/// The words of a note for the failure of an attempt of this road.
fn words(e: &OpenError) -> String {
    match e {
        OpenError::Mint(m) => m.to_string(),
        OpenError::Connect { error, .. } => error.to_string(),
        other => other.lines("the target").join("; "),
    }
}

/// One host in cleartext through the way of `ctx`: the mint of a token of
/// one session, then the upgrade at `path` with it, each step within `step`.
pub async fn attempt(ctx: &Context, relay: &Relay, path: &str, step: Duration) -> Result<RelaySession, OpenError> {
    let token = mint_once(ctx, relay, step).await.map_err(OpenError::Mint)?;
    let config = WsClientConfig {
        endpoint: Endpoint { host: relay.host.clone(), port: relay.port, path: path.to_string() },
        // No TLS on this road: neither is read.
        trust: Trust::Default,
        server_name: relay.host.clone(),
        timeout: step,
        idle_timeout: Some(pod_ws::DEFAULT_IDLE_TIMEOUT),
        way: ctx.way.clone(),
        limits: pod_ws::Limits::RELAY,
    };
    let opened = pod_ws::cleartext::connect(&config, &token).await;
    drop(token);
    // The token of this road is minted in cleartext, and so is no cached one.
    opened.map_err(|error| OpenError::Connect { error, origin: Origin::Minted })
}

/// A token of one session, minted at `relay` in cleartext, once more with
/// this client's key when the relay asks for one.
async fn mint_once(ctx: &Context, relay: &Relay, step: Duration) -> Result<Zeroizing<String>, MintError> {
    let (host, port) = (relay.host.as_str(), relay.port);
    // The `Host` that the request sends, and that a key's proof signs.
    let named = crate::keyed::host_header(host, port);
    let first = post(ctx, host, port, &named, b"{}", step).await?;
    let response = match crate::keyed::challenge_of(&first) {
        None => first,
        Some(challenge) => {
            let key = file::load(&ctx.cache.places, &file::client_place(), &mut OsEntropy)
                .map_err(|why| MintError::Key(why.to_string()))?;
            let body = crate::keyed::proof(&key.identity, &named, MINT, &challenge);
            post(ctx, host, port, &named, &body, step).await?
        }
    };
    once_token(&response, crate::pool::now_ms())
}

/// The line of a mint that gave no answer: how the hop cut it, in the words of
/// the system with no code.
fn no_answer(e: &std::io::Error) -> MintError {
    let cut = pod_proxy::Cut::of(e.kind()).words();
    MintError::NoAnswer(format!(
        "the mint gave no answer ({cut}: {}): a hop may cut cleartext",
        pod_core::text::io_words(e)
    ))
}

/// `POST /v1/mint?once=1` with `body`, in cleartext, within `step`.
async fn post(
    ctx: &Context,
    host: &str,
    port: u16,
    named: &str,
    body: &[u8],
    step: Duration,
) -> Result<Response, MintError> {
    // The caller's headers go in cleartext only where it allows them.
    let extra = ctx.way.extra_in_cleartext(host).map_err(MintError::Headers)?;
    let mut tcp = ctx.way.tcp(host, port, step).await.map_err(MintError::Dial)?.io;
    let mut headers = vec![("Content-Type", "application/json"), ("Accept", "application/json")];
    headers.extend(extra.iter());
    let target = format!("{MINT}{ONCE}");
    let user_agent = &ctx.way.user_agent;
    let asked = pod_proxy::http::exchange(&mut tcp, user_agent, "POST", named, &target, &headers, body, MINT_BODY);
    match tokio::time::timeout(step, asked).await {
        Err(_) => Err(MintError::Silent { secs: step.as_secs() }),
        Ok(Err(e)) => Err(no_answer(&e)),
        // A refusal may quote a value back.
        Ok(Ok(mut response)) if !(200..300).contains(&response.status) && !extra.is_empty() => {
            response.body = extra.mask(&String::from_utf8_lossy(&response.body)).into_bytes();
            Ok(response)
        }
        Ok(Ok(response)) => Ok(response),
    }
}

#[derive(Deserialize)]
struct Minted {
    token: String,
    /// Milliseconds since the epoch.
    expires: i64,
    #[serde(default)]
    once: bool,
}

/// The token of one session of the mint's answer, at `now_ms`: refused when
/// the relay did not say that it is one, or when it lives longer than
/// [`ONCE_MAX_MS`], as no other token goes in cleartext. A body of 2xx is
/// never quoted: it may hold a token.
pub fn once_token(response: &Response, now_ms: i64) -> Result<Zeroizing<String>, MintError> {
    match response.status {
        200..=299 => {}
        429 => return Err(MintError::Braked),
        503 => return Err(MintError::NotIssued),
        status => {
            return Err(MintError::Refused { status, body: response.body_words(200) });
        }
    }
    let minted: Minted = serde_json::from_slice(&response.body).map_err(|_| MintError::NotJson)?;
    let token = Zeroizing::new(minted.token);
    let lives = minted.expires.saturating_sub(now_ms);
    if !minted.once || lives <= 0 || lives > ONCE_MAX_MS {
        return Err(MintError::NotOnce);
    }
    if !crate::cache::valid_token(&token) {
        return Err(MintError::Unusable);
    }
    Ok(token)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_ws::ConnectError;

    #[test]
    fn a_mint_that_was_cut_shows_the_words_of_the_system_with_no_code() {
        let (code, words) = pod_testkit::os::RESET;
        let line = no_answer(&std::io::Error::from_raw_os_error(code)).to_string();
        assert!(line.contains(&format!("(reset: {words})")), "{line}");
        assert!(!line.contains("os error"), "{line}");
        assert!(line.ends_with("): a hop may cut cleartext"), "{line}");
    }

    #[test]
    fn the_variable_is_yes_or_no() {
        let on_from = |value| on_from(value, "PODSSH_CLEARTEXT");
        assert_eq!(on_from(None), Ok(true));
        for yes in ["", " yes ", "On", "1", "true"] {
            assert_eq!(on_from(Some(yes)), Ok(true), "{yes:?}");
        }
        for no in ["no", "OFF", "0", "false"] {
            assert_eq!(on_from(Some(no)), Ok(false), "{no:?}");
        }
        assert_eq!(on_from(Some("maybe")), Err("PODSSH_CLEARTEXT: yes or no".into()));
    }

    fn connect(error: ConnectError) -> OpenError {
        OpenError::Connect { error, origin: token::Origin::Minted }
    }

    /// One host of each deployment whose TLS failed, in the order of the
    /// list; a host that failed otherwise is not tried.
    #[test]
    fn a_host_of_each_deployment_whose_tls_failed_is_tried() {
        let default = crate::relay::default_relay_host();
        let relay = |host: &str| Relay { host: host.into(), port: 443 };
        let pool = "tcp-eu-west-3.ssh.relay.ajam.dev";
        let hosts = [relay(default), relay(pool), relay("a.example"), relay("b.example")];
        let tls = || connect(ConnectError::Tls("invalid peer certificate: UnknownIssuer".into()));
        let mint_tls = || OpenError::Token(TokenError::Connect(ConnectError::Tls("reset".into())));
        let refused =
            connect(ConnectError::Refused { status: 403, body: "not in the ALLOW list".into(), relay: false });
        let attempts = vec![
            Tried::unnoted(default, tls()),
            Tried::unnoted(pool, mint_tls()),
            Tried::unnoted("a.example", refused),
            Tried::unnoted("b.example", mint_tls()),
        ];
        let tried: Vec<String> = hosts_for(&hosts, &attempts).into_iter().map(|r| r.host).collect();
        assert_eq!(tried, [default, "b.example"], "a host of each deployment, in order");
        assert!(
            !may_help(&OpenError::Deadline)
                && !may_help(&OpenError::Token(TokenError::NotIssued { give: String::new() }))
        );
        assert!(hosts_for(&hosts, &[]).is_empty(), "no failure, no road");
        // The cause of each host's TLS failure, in plain words where TLS
        // says it (PodUtils/podssh#315).
        assert_eq!(tls_cause(default, &attempts), "a certificate that no trusted CA signed");
        assert!(tls_cause("b.example", &attempts).contains("reset"), "{}", tls_cause("b.example", &attempts));
        let named = vec![Tried::unnoted(
            "other.test",
            connect(ConnectError::Tls(
                "invalid peer certificate: certificate not valid for name \"other.test\"; certificate is only \
                 valid for DnsName(\"listed.test\")"
                    .into(),
            )),
        )];
        assert_eq!(tls_cause("other.test", &named), "a certificate for listed.test, not other.test");
    }

    fn answer(status: u16, body: &str) -> Response {
        Response {
            status,
            reason: String::new(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            url: String::new(),
        }
    }

    /// A token of one session is taken; a token of 72 h, an answer that
    /// does not say once, and a refusal are not, and a 2xx body is never
    /// quoted.
    #[test]
    fn only_a_token_of_one_session_is_taken_from_the_mint() {
        let now = 1_000_000;
        let once = format!(r#"{{"token":"once1.1.n.t","expires":{},"scope":"forward","once":true}}"#, now + 300_000);
        assert_eq!(once_token(&answer(200, &once), now).unwrap().as_str(), "once1.1.n.t");
        let long = format!(r#"{{"token":"SECRET-TOKEN","expires":{},"once":true}}"#, now + 72 * 3_600_000);
        let unsaid = format!(r#"{{"token":"SECRET-TOKEN","expires":{}}}"#, now + 300_000);
        let ended = format!(r#"{{"token":"SECRET-TOKEN","expires":{},"once":true}}"#, now - 1);
        for body in [long, unsaid, ended] {
            let refused = once_token(&answer(200, &body), now).unwrap_err().to_string();
            assert!(refused.contains("no token of one session") && !refused.contains("SECRET"), "{refused}");
        }
        let edge =
            once_token(&answer(400, "The plain HTTP request was sent to HTTPS port"), now).unwrap_err().to_string();
        assert!(edge.ends_with("HTTP 400: The plain HTTP request was sent to HTTPS port"), "{edge}");
        assert!(matches!(once_token(&answer(503, ""), now), Err(MintError::NotIssued)));
        assert!(matches!(once_token(&answer(200, "not json"), now), Err(MintError::NotJson)));
    }

    /// A refusal of strict ECH is no TLS failure to pass: no road in
    /// cleartext follows it, and its words are its own, never searched for
    /// a certificate's words.
    #[test]
    fn a_strict_ech_refusal_is_no_cleartext_road_and_its_words_are_kept() {
        let words = "relay.example: the sealed hello failed (invalid peer certificate: UnknownIssuer); with \
                     PODSSH_ECH=strict no plain hello went";
        let strict = || {
            connect(ConnectError::EchStrict(pod_tls::StrictRefused::new(
                "relay.example",
                "the sealed hello failed (invalid peer certificate: UnknownIssuer)".into(),
                words.into(),
            )))
        };
        assert!(!may_help(&strict()));
        let hosts = [Relay { host: "relay.example".into(), port: 443 }];
        let attempts = vec![Tried::unnoted("relay.example", strict())];
        assert!(hosts_for(&hosts, &attempts).is_empty());
        assert_eq!(tls_cause("relay.example", &attempts), words);
    }

    /// A proxy's page as the mint's answer is said as a page of the
    /// proxy's, never whole.
    #[test]
    fn a_page_of_a_proxy_is_not_quoted_from_the_mint() {
        let page = "<!DOCTYPE html><html><body><h1>Access blocked</h1></body></html>";
        let said = once_token(&answer(403, page), 1).unwrap_err().to_string();
        assert!(said.ends_with("HTTP 403: a page of the proxy's"), "{said}");
    }
}
