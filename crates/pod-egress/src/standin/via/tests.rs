//! The faces, the modes, the map of names and the MITM of the stand-in
//! proxy, with `pod_proxy::Dialer` as the client (and h2's own client for
//! the MITM of HTTP/2's CONNECT).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use pod_core::Target;
use pod_proxy::{DialError, Dialer, Proxy, ProxyChoice, Settings};
use rustls::crypto::CryptoProvider;
use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{Ca, Connect, Face, Mitm, Mode, Plan, Refusal, SOCKS5, Stand, serve, target_of};
use crate::standin::{BANNER, Task, echo};

const LIMIT: Duration = Duration::from_secs(20);
const PROXY: &str = "proxy.standin.test";
const ORIGIN: &str = "origin.test";
const USER: &str = "podnet";
const LO: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

/// The test's own password, made of parts so that no scanner takes the
/// line for a credential.
fn password() -> String {
    ["pw", "-of-", "the-standin"].concat()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Plain,
    Socks5,
    Tls,
}

const KINDS: [Kind; 3] = [Kind::Plain, Kind::Socks5, Kind::Tls];

fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

/// A TLS client that trusts `ca` alone and offers `alpn`.
fn client_config(ca: &Ca, alpn: &[&[u8]]) -> Arc<rustls::ClientConfig> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(ca.der().clone()).expect("the root of the test");
    let mut config = rustls::ClientConfig::builder_with_provider(provider())
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
    Arc::new(config)
}

/// The plan of the tests: the test's credentials, `mode`, and `names`.
fn plan(mode: Mode, names: &[(&str, SocketAddr)]) -> Plan {
    let names = names.iter().map(|(name, address)| (name.to_string(), *address)).collect();
    Plan { alpn: vec![b"http/1.1".to_vec()], mode, credentials: Some((USER.into(), password())), names, mitm: None }
}

/// A stand-in with the face of `kind`, and a dialer through it with the
/// test's credentials.
async fn proxied(kind: Kind, plan: Plan) -> (Stand, Dialer) {
    let proxy_ca = Ca::new("stand-in proxy CA").expect("a CA");
    let face = match kind {
        Kind::Plain => Face::Plain,
        Kind::Socks5 => Face::Socks5,
        Kind::Tls => Face::Tls(proxy_ca.server_config(PROXY, provider()).expect("a TLS face")),
    };
    let stand = serve(face, plan).await.expect("a stand-in");
    let (scheme, host) = match kind {
        Kind::Plain => ("http", "127.0.0.1"),
        Kind::Socks5 => ("socks5h", "127.0.0.1"),
        Kind::Tls => ("https", PROXY),
    };
    let url = format!("{scheme}://{USER}:{}@{host}:{}", password(), stand.port);
    let proxy = Proxy::parse(&url).expect("a proxy URL");
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(vec![(PROXY.to_string(), LO)]));
    let mut dialer = Dialer::new(Settings::new("podnet", ProxyChoice::Via(proxy)), resolve);
    if kind == Kind::Tls {
        let words = pod_tls::Settings::new(pod_tls::Words::new("podnet"));
        let context = Arc::new(pod_tls::Context::new(provider(), words));
        let trust = pod_tls::Trust::caller(client_config(&proxy_ca, &[])).expect("a trust");
        dialer = dialer.with_proxy_tls(context, trust);
    }
    (stand, dialer)
}

async fn open(dialer: &Dialer, host: &str, port: u16) -> Result<pod_proxy::stream::Stream, DialError> {
    let dialed = tokio::time::timeout(LIMIT, dialer.stream(host, port, LIMIT)).await.expect("an answer in time");
    dialed.map(|(stream, _)| stream)
}

/// The version line of [`echo`], then `sent` back.
async fn carries<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, sent: &[u8]) {
    let mut banner = vec![0u8; BANNER.len()];
    let mut back = vec![0u8; sent.len()];
    let both = async {
        stream.read_exact(&mut banner).await.expect("the version line");
        stream.write_all(sent).await.expect("the bytes out");
        stream.read_exact(&mut back).await.expect("the bytes back");
    };
    tokio::time::timeout(LIMIT, both).await.expect("the bytes in time");
    assert_eq!((banner.as_slice(), back.as_slice()), (BANNER, sent));
}

fn version(kind: Kind) -> &'static str {
    if kind == Kind::Socks5 { SOCKS5 } else { "HTTP/1.1" }
}

/// The CONNECTs that the stand-in saw, with no credential.
fn seen(stand: &Stand) -> Vec<Connect> {
    stand.seen.connects().into_iter().map(|c| Connect { authorization: None, ..c }).collect()
}

fn connect(kind: Kind, target: &str, refused: Option<Refusal>) -> Connect {
    Connect { version: version(kind), target: target.into(), authorization: None, refused }
}

/// The status of a refusal, and its words.
fn refusal(failed: Result<pod_proxy::stream::Stream, DialError>) -> (u16, String) {
    match failed {
        Err(DialError::ProxyRefused { status, reason, .. }) => (status, reason),
        Err(other) => panic!("a refusal of the proxy, not {other}"),
        Ok(_) => panic!("a refusal of the proxy, not a tunnel"),
    }
}

#[test]
fn an_authority_with_an_ip_literal_is_an_address() {
    assert!(matches!(target_of("127.0.0.1:22"), Some(Target::Addr(_))));
    assert!(matches!(target_of("[::1]:22"), Some(Target::Addr(_))));
    assert!(matches!(target_of("origin.test:443"), Some(Target::Name { .. })));
    assert_eq!(target_of("origin.test"), None);
    assert_eq!((Refusal::Literal.status(), Refusal::Literal.reply()), (403, 2));
    assert_eq!((Refusal::UnknownName.status(), Refusal::UnknownName.reply()), (502, 4));
}

/// Each face carries a name of the map to its address, with the test's
/// credentials; the stand-in alone resolves the name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_face_carries_a_name_of_the_map() {
    pod_testkit::need_loopback!();
    let target = echo().await.expect("a target");
    let at = SocketAddr::new(LO, target.port);
    for kind in KINDS {
        let (stand, dialer) = proxied(kind, plan(Mode::Carry, &[(ORIGIN, at)])).await;
        let mut stream = open(&dialer, ORIGIN, 443).await.unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        carries(&mut stream, b"through the stand-in").await;
        assert_eq!(seen(&stand), vec![connect(kind, "origin.test:443", None)], "{kind:?}");
        assert_eq!(stand.seen.accepted(), 1, "{kind:?}");
    }
}

/// In the mode of names alone, each face refuses an IP literal (403, the
/// SOCKS5 reply 2) and carries a name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn names_only_refuses_an_ip_literal_on_each_face() {
    pod_testkit::need_loopback!();
    let target = echo().await.expect("a target");
    let at = SocketAddr::new(LO, target.port);
    for kind in KINDS {
        let (stand, dialer) = proxied(kind, plan(Mode::NamesOnly, &[(ORIGIN, at)])).await;
        let (status, reason) = refusal(open(&dialer, "127.0.0.1", target.port).await);
        assert_eq!(status, 403, "{kind:?}: {reason}");
        if kind == Kind::Socks5 {
            assert!(reason.starts_with("SOCKS5 reply 2,"), "{reason}");
        }
        let mut stream = open(&dialer, ORIGIN, 443).await.unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        carries(&mut stream, b"a name goes through").await;
        let literal = connect(kind, &format!("127.0.0.1:{}", target.port), Some(Refusal::Literal));
        assert_eq!(seen(&stand), vec![literal, connect(kind, "origin.test:443", None)], "{kind:?}");
    }
}

/// With a map, a name out of it gets 502 (the SOCKS5 reply 4); in the mode
/// [`Mode::Carry`] an IP literal goes through.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_out_of_the_map_is_refused_and_a_literal_is_carried() {
    pod_testkit::need_loopback!();
    let target = echo().await.expect("a target");
    let at = SocketAddr::new(LO, target.port);
    for kind in KINDS {
        let (stand, dialer) = proxied(kind, plan(Mode::Carry, &[(ORIGIN, at)])).await;
        let (status, reason) = refusal(open(&dialer, "other.test", 443).await);
        assert_eq!(status, 502, "{kind:?}: {reason}");
        if kind == Kind::Socks5 {
            assert!(reason.starts_with("SOCKS5 reply 4,"), "{reason}");
        }
        let mut stream = open(&dialer, "127.0.0.1", target.port).await.unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        carries(&mut stream, b"an address goes through").await;
        let other = connect(kind, "other.test:443", Some(Refusal::UnknownName));
        let literal = connect(kind, &format!("127.0.0.1:{}", target.port), None);
        assert_eq!(seen(&stand), vec![other, literal], "{kind:?}");
    }
}

/// A TLS origin on the loopback for [`ORIGIN`], with a leaf of `ca`: the
/// version line of [`echo`], then an echo.
async fn tls_origin(ca: &Ca) -> (SocketAddr, Task) {
    let config = ca.server_config(ORIGIN, provider()).expect("the TLS of the origin");
    let acceptor = tokio_rustls::TlsAcceptor::from(config);
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a listener");
    let address = listener.local_addr().expect("its address");
    let task = tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                if tls.write_all(BANNER).await.is_ok() {
                    let mut buf = vec![0u8; 4096];
                    while let Ok(n @ 1..) = tls.read(&mut buf).await {
                        if tls.write_all(&buf[..n]).await.is_err() {
                            return;
                        }
                    }
                }
            });
        }
    });
    (address, Task::of(task))
}

/// The plan of a MITM: the origin at its address, a CA of the stand-in, the
/// trust of the origin's CA.
fn mitm_plan(at: SocketAddr, origin_ca: &Ca) -> (Plan, Arc<Ca>) {
    let ca = Arc::new(Ca::new("stand-in MITM CA").expect("a CA"));
    let mut plan = plan(Mode::NamesOnly, &[(ORIGIN, at)]);
    plan.mitm = Some(Mitm { ca: ca.clone(), origin: client_config(origin_ca, &[]) });
    (plan, ca)
}

/// The TLS of a client to [`ORIGIN`] over `stream`, with the trust of `ca`
/// alone.
async fn tls_to_origin<S>(stream: S, ca: &Ca) -> tokio_rustls::client::TlsStream<S>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let connector = tokio_rustls::TlsConnector::from(client_config(ca, &[]));
    let name = ServerName::try_from(ORIGIN).expect("a name");
    let tls = tokio::time::timeout(LIMIT, connector.connect(name, stream)).await.expect("a TLS in time");
    tls.expect("the TLS of the MITM, which the CA of the stand-in signs")
}

/// On each face, the stand-in ends the TLS of the client with a leaf of its
/// CA, opens its own to the origin, and keeps the SNI and the first bytes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_mitm_ends_the_tls_of_the_client_on_each_face() {
    pod_testkit::need_loopback!();
    let origin_ca = Ca::new("origin CA").expect("a CA");
    let (at, _origin) = tls_origin(&origin_ca).await;
    for kind in KINDS {
        let (plan, ca) = mitm_plan(at, &origin_ca);
        let (stand, dialer) = proxied(kind, plan).await;
        let stream = open(&dialer, ORIGIN, 443).await.unwrap_or_else(|e| panic!("{kind:?}: {e}"));
        let mut tls = tls_to_origin(stream, &ca).await;
        carries(&mut tls, b"GET / HTTP/1.1\r\nHost: origin.test\r\n\r\n").await;
        let seen = stand.seen.intercepted();
        assert_eq!(seen.len(), 1, "{kind:?}");
        assert_eq!((seen[0].target.as_str(), seen[0].sni.as_deref()), ("origin.test:443", Some(ORIGIN)));
        assert!(seen[0].first.starts_with(b"GET / HTTP/1.1\r\n"), "{kind:?}: {:?}", seen[0].first);
        assert_eq!(seen[0].origin_error, None);
    }
}

/// An origin whose CA the plan does not trust: the client's TLS ends, and
/// the stand-in keeps why.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_mitm_keeps_why_the_tls_to_the_origin_failed() {
    pod_testkit::need_loopback!();
    let (origin_ca, other_ca) = (Ca::new("origin CA").expect("a CA"), Ca::new("other CA").expect("a CA"));
    let (at, _origin) = tls_origin(&origin_ca).await;
    let (plan, ca) = mitm_plan(at, &other_ca);
    let (stand, dialer) = proxied(Kind::Plain, plan).await;
    let stream = open(&dialer, ORIGIN, 443).await.expect("a tunnel");
    let mut tls = tls_to_origin(stream, &ca).await;
    let mut byte = [0u8; 1];
    let read = tokio::time::timeout(LIMIT, tls.read(&mut byte)).await.expect("an end in time");
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    let seen = stand.seen.intercepted();
    assert!(seen[0].origin_error.as_deref().is_some_and(|e| e.contains("certificate")), "{seen:?}");
}

/// Over HTTP/2's CONNECT, the TLS of the client is in a stream, and the
/// MITM ends it as on HTTP/1.1.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_mitm_ends_the_tls_of_the_client_in_an_http2_stream() {
    pod_testkit::need_loopback!();
    let origin_ca = Ca::new("origin CA").expect("a CA");
    let (at, _origin) = tls_origin(&origin_ca).await;
    let (mut plan, ca) = mitm_plan(at, &origin_ca);
    plan.alpn = vec![b"h2".to_vec()];
    let proxy_ca = Ca::new("stand-in proxy CA").expect("a CA");
    let face = Face::Tls(proxy_ca.server_config(PROXY, provider()).expect("a TLS face"));
    let stand = serve(face, plan.clone()).await.expect("a stand-in");
    let tcp = tokio::net::TcpStream::connect((LO, stand.port)).await.expect("the stand-in");
    let connector = tokio_rustls::TlsConnector::from(client_config(&proxy_ca, &[b"h2"]));
    let tls = connector.connect(ServerName::try_from(PROXY).expect("a name"), tcp).await.expect("the TLS face");
    let (mut h2, connection) = h2::client::handshake(tls).await.expect("HTTP/2");
    tokio::spawn(connection);
    let request = http::Request::builder()
        .method(http::Method::CONNECT)
        .uri("origin.test:443")
        .header("proxy-authorization", plan.basic().expect("a Basic"))
        .body(())
        .expect("a CONNECT");
    let (response, send) = h2.send_request(request, false).expect("a stream");
    let response = tokio::time::timeout(LIMIT, response).await.expect("an answer in time").expect("an answer");
    assert_eq!(response.status(), 200);
    let (near, far) = tokio::io::duplex(64 * 1024);
    tokio::spawn(super::http2::bridge(response.into_body(), send, far));
    let mut tls = tls_to_origin(near, &ca).await;
    carries(&mut tls, b"in a stream of HTTP/2").await;
    let seen = stand.seen.intercepted();
    assert_eq!((seen.len(), seen[0].sni.as_deref()), (1, Some(ORIGIN)));
    assert_eq!(stand.seen.connects()[0].version, "HTTP/2");
}
