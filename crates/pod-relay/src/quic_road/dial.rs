//! The QUIC arm of the race (podssh T-667): whether a session takes it, and
//! its session. Its UDP socket is the connection's own, on a port that the
//! system picks, and nothing listens on it; before it, the probe of
//! `pod-quic` sends one packet of a version that no server speaks to the
//! first address of each family, which a server of QUIC answers with a
//! Version Negotiation within 300 ms, so that QUIC is tried only where UDP
//! passes. What a host's UDP did is kept for the run of the `Context`: a
//! host that failed is not tried again over QUIC, and one that answered is
//! not probed again, for [`super::REMEMBERED`].

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::{Duration, Instant};

use noq::crypto::rustls::QuicClientConfig;
use noq::{ClientConfig, Connection, ConnectionError, Endpoint, IdleTimeout, TransportConfig, VarInt};
use pod_core::{Event, Resolve};
use pod_proxy::DialError;
use pod_quic::probe;
use pod_tls::QuicHello;
use pod_ws::url::Stream;
use pod_ws::{ConnectError, RelaySession, Trust, WsClientConfig};

use super::stream::QuicStream;
use super::{ALPN, Choice, REMEMBERED, WORDS};
use crate::context::Context;
use crate::relay::Relay;

/// How long QUIC's handshake may take, as the quick tunnel's.
pub const HANDSHAKE_WAIT: Duration = Duration::from_secs(5);
/// A silence that ends a connection, and the keepalive that keeps a live
/// one, and its mapping in a NAT, within it: a session's own frames may be
/// 25 s apart.
pub const SILENCE: Duration = Duration::from_secs(30);
pub const KEEPALIVE: Duration = Duration::from_secs(10);
/// The first packets: 1200 bytes fit a path whose MTU is 1280, IPv6's least.
pub const FIRST_PACKET: u16 = 1200;

/// What a run learned of a host's UDP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Learned {
    /// QUIC answered at this address.
    Answered(SocketAddr),
    /// The probe, or the handshake, failed.
    Failed,
}

/// The key of a host's UDP port in the memory.
fn key(host: &str, port: u16) -> String {
    format!("{}:{port}", host.trim_end_matches('.').to_ascii_lowercase())
}

/// What the run of `ctx` learned of `host`'s UDP `port` within
/// [`REMEMBERED`].
pub fn learned(ctx: &Context, host: &str, port: u16) -> Option<Learned> {
    let memory = ctx.quic_memory().lock().unwrap_or_else(|e| e.into_inner());
    memory.get(&key(host, port)).filter(|(at, _)| at.elapsed() < REMEMBERED).map(|(_, learned)| *learned)
}

/// Keep `learned` of `host`'s UDP `port`.
pub fn learn(ctx: &Context, host: &str, port: u16, learned: Learned) {
    let mut memory = ctx.quic_memory().lock().unwrap_or_else(|e| e.into_inner());
    memory.insert(key(host, port), (Instant::now(), learned));
}

/// Where QUIC goes for a session, and the configuration of its sealed
/// hello where ECH seals it.
#[derive(Debug, Clone)]
pub struct Offer {
    /// The UDP port.
    pub port: u16,
    /// The configuration that seals the hello with the name's list; `None`
    /// for a plain hello.
    pub sealed: Option<Arc<rustls::ClientConfig>>,
}

/// The kind of the note that QUIC is held back for ECH, once for each host
/// in a run.
pub const HELD: &str = "relay.quic.held";

/// The UDP port of QUIC for a session of `config` to a host of a list that
/// the user named when `explicit`, where [`Choice`] and the host's kept offer
/// give one; none where a proxy is set for the host, where the caller gave
/// its own TLS configuration, or where the run saw the host's UDP fail.
/// Under ECH, the hello is sealed with the list that a TCP road read, and
/// QUIC is held back where a hello over QUIC would name a host that the TCP
/// road seals (PodUtils/podssh#438): a note of the kind [`HELD`] says it,
/// once for each host.
pub fn offered(ctx: &Context, config: &WsClientConfig, explicit: bool) -> Option<Offer> {
    let choice = Choice::of(ctx).ok()?;
    if choice == Choice::No || (choice == Choice::Auto && !explicit) {
        return None;
    }
    let host = &config.endpoint.host;
    // The offer is kept with the resumable layer's, from /relays.json.
    let relay = Relay { host: host.clone(), port: config.endpoint.port };
    let kept = crate::forward_layer::kept::kept_now(&ctx.cache, &relay).and_then(|offer| offer.quic);
    let port = choice.port(explicit, kept, config.endpoint.port)?;
    let own_tls = matches!(config.trust, Trust::Caller(_));
    if !ctx.direct_to(host) || own_tls || learned(ctx, host, port) == Some(Learned::Failed) {
        return None;
    }
    match config.way.tls.quic_hello(&config.server_name, &config.trust, &[ALPN]) {
        QuicHello::Plain => Some(Offer { port, sealed: None }),
        QuicHello::Sealed(sealed) => Some(Offer { port, sealed: Some(sealed) }),
        QuicHello::Held(why) => {
            if ctx.quic_held_first(host) {
                ctx.tell(Event::info(HELD, format!("not over QUIC: {why}")));
            }
            None
        }
    }
}

/// TLS 1.3 alone, as QUIC needs, on `provider`, with the roots of the
/// session's trust and the role's ALPN.
pub fn tls(
    provider: Arc<rustls::crypto::CryptoProvider>,
    roots: &pod_tls::TlsRoots,
) -> Result<Arc<rustls::ClientConfig>, String> {
    pod_quic::connect::tls(provider, Arc::new(roots.roots.clone()), &[ALPN], None).map_err(|f| f.chain())
}

/// The settings of a client's connection: the role opens no stream to it.
fn transport() -> TransportConfig {
    let mut transport = TransportConfig::default();
    transport
        .max_idle_timeout(IdleTimeout::try_from(SILENCE).ok())
        .keep_alive_interval(Some(KEEPALIVE))
        .initial_mtu(FIRST_PACKET)
        .max_concurrent_bidi_streams(VarInt::from_u32(0))
        .max_concurrent_uni_streams(VarInt::from_u32(0));
    transport
}

/// A QUIC connection to `addr` as `server_name`, within the handshake's wait.
async fn connect(
    endpoint: &Endpoint,
    addr: SocketAddr,
    server_name: &str,
    tls: Arc<rustls::ClientConfig>,
) -> Result<Connection, String> {
    let crypto = QuicClientConfig::try_from(tls)
        .map_err(|e| format!("QUIC's TLS: {}", pod_core::text::plain(&e.to_string())))?;
    let mut config = ClientConfig::new(Arc::new(crypto));
    config.transport_config(Arc::new(transport()));
    let connecting = endpoint
        .connect_with(config, addr, server_name)
        .map_err(|e| format!("{addr}: {}", pod_core::text::plain(&e.to_string())))?;
    match tokio::time::timeout(HANDSHAKE_WAIT, connecting).await {
        Ok(Ok(connection)) => Ok(connection),
        Ok(Err(ConnectionError::TimedOut)) | Err(_) => {
            Err(format!("{addr}: no answer over QUIC within {} s", HANDSHAKE_WAIT.as_secs()))
        }
        Ok(Err(e)) => Err(format!("{addr}: QUIC: {}", pod_core::text::plain(&e.to_string()))),
    }
}

/// The session of `config` with `token` over QUIC to the host's UDP port of
/// `offer`, with its sealed hello where it has one:
/// the probe, unless QUIC answered the run there lately; the handshake;
/// one stream, and the contract's upgrade on it. QUIC's own failure is a
/// dial's, which ends no race; the relay's refusal on the stream is the
/// upgrade's, as on TCP.
pub async fn session(
    ctx: &Context,
    config: &WsClientConfig,
    token: &str,
    offer: Offer,
) -> Result<RelaySession, ConnectError> {
    let port = offer.port;
    config.validate().map_err(ConnectError::Config)?;
    if token.contains(['\r', '\n']) {
        return Err(ConnectError::Config("the relay token contains a line break".into()));
    }
    let host = config.endpoint.host.as_str();
    // Checked before anything goes out.
    let extra = config.way.extra(host)?;
    let failed = |detail: String| {
        let target = format!("UDP {}", pod_proxy::host::authority(host, port));
        ConnectError::Dial(DialError::Connect { target, detail, cut: None, kind: None })
    };
    let tls = match offer.sealed {
        Some(sealed) => sealed,
        None => {
            let roots = config.way.tls.roots_for(&config.trust).map_err(|e| failed(e.to_string()))?;
            tls(config.way.tls.provider().clone(), &roots).map_err(failed)?
        }
    };
    let deadline = tokio::time::Instant::now() + config.timeout;
    let addrs = resolve(ctx, host, port, deadline).await.map_err(failed)?;
    let addr = match learned(ctx, host, port) {
        Some(Learned::Answered(at)) if addrs.contains(&at) => at,
        _ => {
            let firsts = [addrs.iter().find(|a| a.is_ipv4()), addrs.iter().find(|a| a.is_ipv6())];
            let firsts: Vec<SocketAddr> = firsts.into_iter().flatten().copied().collect();
            match probe::probe(&firsts, probe::WAIT).await {
                Ok((at, _)) => at,
                Err(why) => {
                    learn(ctx, host, port, Learned::Failed);
                    return Err(failed(why.chain()));
                }
            }
        }
    };
    let endpoint = pod_quic::endpoint::system(addr.is_ipv6()).map_err(|f| failed(f.chain()))?;
    let connection = match connect(&endpoint, addr, &config.server_name, tls).await {
        Ok(connection) => connection,
        Err(why) => {
            learn(ctx, host, port, Learned::Failed);
            return Err(failed(why));
        }
    };
    learn(ctx, host, port, Learned::Answered(addr));
    let (send, recv) = connection
        .open_bi()
        .await
        .map_err(|e| failed(format!("no stream: {}", pod_core::text::plain(&e.to_string()))))?;
    let stream = QuicStream::client(send, recv, connection, endpoint);
    upgrade_on(stream, config, token, &extra).await
}

/// The contract's upgrade on `stream`, a stream of QUIC, with `token` and
/// the headers of the caller in `extra` after it, as on TCP.
async fn upgrade_on<S>(
    stream: S,
    config: &WsClientConfig,
    token: &str,
    extra: &pod_ws::Extra,
) -> Result<RelaySession, ConnectError>
where
    S: pod_ws::url::Carried + 'static,
{
    let host_header = pod_proxy::host::authority(&config.endpoint.host, config.endpoint.port);
    let path = &config.endpoint.path;
    let upgrading = pod_ws::client::upgrade_taking(stream, &host_header, path, token, extra);
    let late = |_| ConnectError::Timeout { step: "the WebSocket upgrade over QUIC", after: config.timeout };
    let (stream, pending, offer) = tokio::time::timeout(config.timeout, upgrading).await.map_err(late)??;
    let carried = Stream::Carried(Box::new(stream));
    let session = RelaySession::new(carried, pending, config.idle_timeout, pod_ws::client::WRITE_TIMEOUT);
    Ok(session.with_road(WORDS.to_string()).with_taken(offer))
}

/// The addresses of `host:port` through the resolver of the way of `ctx`,
/// where the caller gave one, else the system's, each within `deadline`.
async fn resolve(
    ctx: &Context,
    host: &str,
    port: u16,
    deadline: tokio::time::Instant,
) -> Result<Vec<SocketAddr>, String> {
    let found = match &ctx.resolver {
        Some(resolver) => resolver.resolve(host, port, deadline).await,
        None => pod_proxy::resolve::System::new().resolve(host, port, deadline).await,
    };
    // The chain: the error of the system under "system resolver".
    found.map_err(|f| f.chain())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host's UDP is kept by its name and port, in any case, and a later
    /// word replaces an earlier one.
    #[test]
    fn what_a_host_s_udp_did_is_kept_by_its_name_and_port() {
        let ctx = crate::testing::context();
        let at: SocketAddr = "192.0.2.7:443".parse().unwrap();
        assert_eq!(learned(&ctx, "udp-kept.example", 443), None);
        learn(&ctx, "UDP-Kept.example.", 443, Learned::Failed);
        assert_eq!(learned(&ctx, "udp-kept.example", 443), Some(Learned::Failed));
        assert_eq!(learned(&ctx, "udp-kept.example", 8443), None, "another port is another host");
        learn(&ctx, "udp-kept.example", 443, Learned::Answered(at));
        assert_eq!(learned(&ctx, "udp-kept.example", 443), Some(Learned::Answered(at)));
    }

    /// The upgrade on a stream of QUIC carries the caller's headers after
    /// the token; a 403 keeps its status and shows no value.
    #[tokio::test]
    async fn the_upgrade_over_quic_carries_the_caller_s_headers() {
        use pod_ws::headers::{MASK, Zeroizing};
        use tokio::io::AsyncWriteExt;
        let secret = "made-up-secret-of-the-test-0123";
        let headers = pod_ws::Headers::new(move |_| vec![("CF-Access-Client-Secret", Zeroizing::new(secret.into()))]);
        let extra = headers.for_host("relay.example").unwrap();
        let config = WsClientConfig {
            endpoint: pod_ws::Endpoint { host: "relay.example".into(), port: 443, path: "/v1/node/p".into() },
            trust: Trust::Default,
            server_name: "relay.example".into(),
            timeout: Duration::from_secs(20),
            idle_timeout: None,
            way: crate::testing::way(),
            limits: pod_ws::Limits::RELAY,
        };
        for refuse in [false, true] {
            let (ours, mut theirs) = tokio::io::duplex(64 * 1024);
            let relay = tokio::spawn(async move {
                let (head, _) = pod_proxy::http::request::read_request(&mut theirs, Vec::new()).await.unwrap();
                let key = pod_ws::server::check_upgrade(&head).unwrap();
                let answer = match refuse {
                    true => format!("HTTP/1.1 403 No\r\nContent-Length: {}\r\n\r\ndenied {secret}", 7 + secret.len()),
                    false => String::from_utf8(pod_ws::server::switching(&key)).unwrap(),
                };
                theirs.write_all(answer.as_bytes()).await.unwrap();
                (head.headers.into_iter().map(|(n, _)| n).collect::<Vec<_>>(), theirs)
            });
            let upgraded = upgrade_on(ours, &config, "tok", &extra).await;
            let (names, _theirs) = relay.await.unwrap();
            let at = names.iter().position(|n| n == "x-relay-token").expect("the token");
            assert_eq!(names[at..], ["x-relay-token", "cf-access-client-secret", "x-podssh-proto"]);
            match upgraded {
                Ok(_) => assert!(!refuse),
                Err(e) => {
                    assert_eq!(e, ConnectError::Refused { status: 403, body: format!("denied {MASK}"), relay: false })
                }
            }
        }
    }

    /// A name that the system does not resolve: the words of the dial say
    /// the error of the system, not only "system resolver"
    /// (PodUtils/podssh#360, ask 1).
    #[tokio::test]
    async fn a_failed_lookup_keeps_the_error_of_the_system() {
        let ctx = crate::testing::context();
        let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
        let said = resolve(&ctx, "nul\0name.example", 443, deadline).await.expect_err("a name with a NUL");
        let cause = said.strip_prefix("system resolver: ").unwrap_or_default();
        assert!(!cause.is_empty(), "{said}");
    }

    /// The list of Cloudflare's resolvers for `crypto.cloudflare.com`, as
    /// a TCP road would keep it for a name.
    const LIST: [u8; 71] = [
        0x00, 0x45, 0xfe, 0x0d, 0x00, 0x41, 0xe2, 0x00, 0x20, 0x00, 0x20, 0x74, 0x6a, 0x21, 0x42, 0x67, 0xa6, 0x77,
        0xd3, 0x0d, 0x5e, 0x00, 0x6d, 0xf1, 0x43, 0xd7, 0xc9, 0xf3, 0xfa, 0x35, 0xeb, 0xcf, 0x19, 0x1c, 0xa7, 0xcf,
        0x31, 0xdf, 0xae, 0x98, 0x2e, 0x64, 0x1b, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01, 0x00, 0x12, 0x63, 0x6c, 0x6f,
        0x75, 0x64, 0x66, 0x6c, 0x61, 0x72, 0x65, 0x2d, 0x65, 0x63, 0x68, 0x2e, 0x63, 0x6f, 0x6d, 0x00, 0x00,
    ];

    /// What `offered` gives under `mode` with QUIC asked for each host, the
    /// list kept for the name when `listed`, and the notes that it said.
    fn offer_under(mode: pod_tls::ech::Mode, listed: bool) -> (Option<Offer>, Vec<Event>) {
        let notes = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = notes.clone();
        let events = Arc::new(move |e: Event| sink.lock().unwrap().push(e));
        let settings = crate::settings::Settings { quic: Some("yes".into()), ..Default::default() };
        let ctx = crate::testing::context().with_settings(settings).with_events(events);
        let config = WsClientConfig {
            endpoint: pod_ws::Endpoint { host: "relay.example.org".into(), port: 443, path: "/v1/node/p".into() },
            trust: Trust::Default,
            server_name: "relay.example.org".into(),
            timeout: Duration::from_secs(20),
            idle_timeout: None,
            way: ctx.way.clone(),
            limits: pod_ws::Limits::RELAY,
        };
        ctx.way.tls.ech().set_mode(mode);
        if listed {
            ctx.way.tls.ech().cache().remember("relay.example.org", LIST.to_vec(), Duration::from_secs(300));
        }
        let first = offered(&ctx, &config, false);
        // A second session of the run says no second note.
        let _ = offered(&ctx, &config, false);
        let said = notes.lock().unwrap().clone();
        (first, said)
    }

    /// ECH off: QUIC with a plain hello. Strict, or on, with no list read
    /// for the name: no QUIC, and one note that says why. A list kept: QUIC
    /// with a hello sealed by it (PodUtils/podssh#438, ask 1).
    #[test]
    fn ech_holds_back_a_plain_quic_hello_and_seals_one_with_a_kept_list() {
        use pod_tls::ech::Mode;
        let (off, said) = offer_under(Mode::Off, true);
        assert!(off.is_some_and(|o| o.port == 443 && o.sealed.is_none()), "off: a plain hello");
        assert!(said.is_empty());
        for mode in [Mode::Strict, Mode::On] {
            let (held, said) = offer_under(mode, false);
            assert!(held.is_none(), "{mode:?}: QUIC raced with a plain hello");
            let [note] = &said[..] else { panic!("{mode:?}: one note: {said:?}") };
            assert_eq!(note.kind, HELD);
            assert!(note.text.starts_with("not over QUIC: relay.example.org:"), "{}", note.text);
            let (sealed, said) = offer_under(mode, true);
            assert!(sealed.is_some_and(|o| o.sealed.is_some()), "{mode:?}: a sealed hello");
            assert!(said.is_empty(), "{mode:?}");
        }
        let (strict, said) = offer_under(Mode::Strict, false);
        assert!(strict.is_none() && said[0].text.contains("no plain hello goes over QUIC"), "{said:?}");
    }

    /// QUIC's TLS offers the role's ALPN alone, over TLS 1.3, which QUIC's
    /// configuration takes.
    #[test]
    fn the_tls_of_quic_offers_the_role_s_alpn_alone() {
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let tls = tls(provider, &pod_tls::roots_from_compiled_set()).expect("a configuration");
        assert_eq!(tls.alpn_protocols, vec![ALPN.to_vec()]);
        assert!(QuicClientConfig::try_from(tls).is_ok(), "QUIC takes it");
    }
}
