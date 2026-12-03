//! The dial of a reverse TCP target through a proxy of the scheme `https`
//! (T-1434): the node's dial of its target and the local side of an
//! operator take the TLS stream of the dialer, where a plain TCP connection
//! was the only kind. The proxy is a stand-in on the loopback: TLS with a
//! certificate of the test CA of `pod-tls`, then CONNECT inside the TLS. A
//! roost's check of the SSH version line reads through the TLS and gives
//! the line back for the session (T-1930). A handover refuses to move such
//! a target, with its reason (T-1955).
#![cfg(feature = "pair")]

use std::net::IpAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_e2e::hold::Socket;
use pod_proxy::resolve::System;
use pod_proxy::{Dialer, Proxy, ProxyChoice, Settings, Stream};
use pod_relay::reverse::local::{Target, connect};
use pod_relay::reverse::tcp::{dial_target, socket};
use pod_testkit::echo;
use pod_tls::{Context, TlsRoots, Trust, Words};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};

// The certificates of the tests of pod-tls, minted in pure Rust.
#[allow(dead_code)]
mod cert {
    include!("../../pod-tls/tests/common/cert_for_test.rs");
}

const NAME: &str = "proxy.https.test";
const LIMIT: Duration = Duration::from_secs(10);
const BANNER: &[u8] = b"SSH-2.0-target\r\n";

/// A target on the loopback that writes [`BANNER`], then echoes: its port.
async fn target() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = stream.write_all(BANNER).await;
                let (mut read, mut write) = stream.split();
                let _ = tokio::io::copy(&mut read, &mut write).await;
            });
        }
    });
    port
}

/// A proxy over TLS for [`NAME`] on the loopback: each connection gives a
/// CONNECT inside the TLS, which goes to its target. Its port, the first
/// line of each CONNECT, and the caller's TLS (the test CA alone).
async fn proxy() -> (u16, Arc<Mutex<Vec<String>>>, Arc<Context>, Trust) {
    let (acceptor, roots) = cert::server_for(NAME).expect("a test server");
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let lines = seen.clone();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, lines) = (acceptor.clone(), lines.clone());
            tokio::spawn(async move {
                let Ok(tls) = acceptor.accept(tcp).await else { return };
                let mut tls = BufReader::new(tls);
                let mut first = String::new();
                if tls.read_line(&mut first).await.is_err() {
                    return;
                }
                loop {
                    let mut line = String::new();
                    match tls.read_line(&mut line).await {
                        Ok(n) if n > 0 && line != "\r\n" => {}
                        _ => break,
                    }
                }
                let first = first.trim_end().to_string();
                lines.lock().unwrap().push(first.clone());
                let Some(at) = first.strip_prefix("CONNECT ").and_then(|r| r.split(' ').next()) else { return };
                let Ok(mut out) = TcpStream::connect(at).await else { return };
                let mut tls = tls.into_inner();
                if tls.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await.is_err() {
                    return;
                }
                let _ = tokio::io::copy_bidirectional(&mut tls, &mut out).await;
            });
        }
    });
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let context = Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("podnet"))));
    let config = context
        .client_config(&TlsRoots { count: roots.len(), roots, source: "the test's own CA".into() })
        .expect("a configuration");
    (port, seen, context, Trust::caller(config).expect("no ALPN"))
}

/// A dialer through the proxy at `port`, with [`NAME`] at the loopback.
fn dialer(port: u16, context: Arc<Context>, trust: Trust) -> Dialer {
    let proxy = Proxy::parse(&format!("https://{NAME}:{port}")).expect("an https proxy URL");
    let pins = System::with_pins(vec![(NAME.into(), IpAddr::from([127, 0, 0, 1]))]);
    Dialer::new(Settings::new("podnet", ProxyChoice::Via(proxy)), Arc::new(pins)).with_proxy_tls(context, trust)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_through_an_https_proxy_is_reached() {
    pod_testkit::need_loopback!();
    let (to, (port, seen, context, trust)) = (target().await, proxy().await);
    let dialer = dialer(port, context, trust);

    let mut stream = dial_target(&dialer, "127.0.0.1", to, LIMIT, false).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(stream.get_ref(), Stream::Tls(_)), "{:?}", stream.get_ref());
    echo::carries(&mut stream, BANNER, b"the node's dial", LIMIT).await;

    let mut io = connect(&Target::Tcp { host: "127.0.0.1".into(), port: to }, &dialer, LIMIT)
        .await
        .unwrap_or_else(|e| panic!("{e}"));
    echo::carries(&mut io, BANNER, b"the operator's local side", LIMIT).await;

    let connects = seen.lock().unwrap().clone();
    assert_eq!(connects, vec![format!("CONNECT 127.0.0.1:{to} HTTP/1.1"); 2]);
}

/// A roost's check reads the version line through the TLS of the proxy,
/// and the session's client reads the same line after it: each byte that
/// the check read comes back first.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_roost_s_check_through_an_https_proxy_leaves_the_line_for_the_session() {
    pod_testkit::need_loopback!();
    let (to, (port, seen, context, trust)) = (target().await, proxy().await);
    let dialer = dialer(port, context, trust);
    let mut stream = dial_target(&dialer, "127.0.0.1", to, LIMIT, true).await.unwrap_or_else(|e| panic!("{e}"));
    assert!(matches!(stream.get_ref(), Stream::Tls(_)), "{:?}", stream.get_ref());
    echo::carries(&mut stream, BANNER, b"the roost's session", LIMIT).await;
    assert_eq!(seen.lock().unwrap().clone(), vec![format!("CONNECT 127.0.0.1:{to} HTTP/1.1")]);
}

/// The refusal of a handover's taker, or a panic.
fn refused(target: Socket) -> String {
    match target {
        Socket::Refused(why) => why,
        Socket::Moved(_) => panic!("a socket moved"),
        Socket::Other(_) => panic!("the taker did not know its own target"),
    }
}

/// A handover cannot move the TLS session to the proxy: the move of the
/// target says so, with its kind. A roost's line that the session did not
/// read yet cannot go with a socket either.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_through_an_https_proxy_refuses_a_handover_with_its_reason() {
    pod_testkit::need_loopback!();
    let (to, (port, _, context, trust)) = (target().await, proxy().await);
    let dialer = dialer(port, context, trust);
    let stream = dial_target(&dialer, "127.0.0.1", to, LIMIT, false).await.unwrap_or_else(|e| panic!("{e}"));
    let why = refused(socket(Box::new(stream)));
    assert!(why.contains("a TLS session to an https:// proxy"), "{why}");
    assert!(why.contains("only a plain TCP connection can move"), "{why}");
    let checked = dial_target(&dialer, "127.0.0.1", to, LIMIT, true).await.unwrap_or_else(|e| panic!("{e}"));
    let why = refused(socket(Box::new(checked)));
    assert!(why.contains("gave back") && why.contains("did not read yet"), "{why}");
    assert!(matches!(socket(Box::new(1u8)), Socket::Other(_)), "another kind goes to the next taker");
}
