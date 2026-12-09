//! A name published on the daemon (podssh's `relay_serve_publish.rs`), on
//! the loopback. The daemon's TLS listener has a leaf of the test's CA for
//! its own name and the loopback's address, with the cleartext road beside
//! it; its ssh road publishes `site.publish.test` to a pair whose node,
//! `pod-relay`'s own, dials an HTTPS server of the test's, which ends TLS
//! itself with its own leaf. A TLS client of the published name gets the
//! server's leaf, never the daemon's, in any case of the name, and its bytes
//! come back whole; a client of the daemon's own name, a client by address,
//! a request in cleartext and a ClientHello cut short go to the daemon as
//! before; a CA's validation (`acme-tls/1`) of the daemon's name gets the
//! daemon's leaf of TLS-ALPN-01, and one of the published name the node's. A
//! published name whose pair has no node, or that names no pair, closes. The
//! ClientHellos that rustls writes are read as the daemon reads them.

mod publish_harness;
mod reverse_harness;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::pair::{self, Pair};
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, SessionId, Settings, Wire};
use pod_relay_core::ssh::sni;
use pod_relay_serve::ssh::{now_ms, published};
use pod_relay_serve::{Budget, Daemon, Limits, Roads};
use pod_tls::Trust;
use pod_tls::server::{ACME_TLS_1, HTTP1};
use publish_harness::{Certs, ROLE, SITE, acceptor, captured_hello, site, visit};
use reverse_harness::{LIMIT, Role, context};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::oneshot;

/// How long the daemon waits for a ClientHello here: the 10 s of
/// `published::WAIT`, made short so that a test of a cut hello is.
const HELLO_WAIT: Duration = Duration::from_secs(1);

/// The node's side: each session one connection to the HTTPS server at
/// `port`, counted.
struct Site {
    port: u16,
    opened: Arc<AtomicUsize>,
}

impl Handler for Site {
    type Stream = TcpStream;

    fn open(&self, _id: SessionId) -> Opening<TcpStream> {
        self.opened.fetch_add(1, Ordering::SeqCst);
        let port = self.port;
        Box::pin(async move { TcpStream::connect(("127.0.0.1", port)).await.map_err(|e| e.to_string()) })
    }
}

/// `pod-relay`'s node for `pair`, on the plain wire, until `stop`.
async fn node(pair: Pair, handler: Site, stop: oneshot::Receiver<()>) -> Exit {
    let (trust, ctx) = (Trust::Default, context());
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: Settings::default(),
        repair: None,
        wire: Wire::PlainLoopback,
        say: None,
    };
    reverse::run(&mut config, Arc::new(handler), async {
        let _ = stop.await;
    })
    .await
}

/// The road, its node's sessions counted, the port of the daemon's TLS, and
/// what stops its node.
struct Rig {
    role: Role,
    certs: Certs,
    door: u16,
    opened: Arc<AtomicUsize>,
    pair: String,
    _stop: Option<oneshot::Sender<()>>,
}

/// The road with the daemon's TLS listener, which publishes [`SITE`] to a
/// pair of its own: with its node online when `online`, and to a pair of no
/// such name when `pair` names one.
async fn start(online: bool, pair: Option<&str>) -> Rig {
    let certs = Certs::new();
    let made = Arc::new(Mutex::new(None));
    let kept = made.clone();
    let named = pair.map(str::to_string);
    let role = Role::shaped(move |ssh| {
        let at = now_ms();
        let pair = ssh.pairs.make(at).expect("a pair");
        let name = named.unwrap_or_else(|| pair.name.clone());
        let table = published::table(&[format!("{SITE}={name}")]).unwrap().waiting(HELLO_WAIT);
        ssh.published = Arc::new(table);
        *kept.lock().unwrap() = Some((pair, at, name));
    })
    .await;
    let (made, at, name) = made.lock().unwrap().take().unwrap();
    let body = serde_json::json!({
        "name": made.name, "node_token": made.node, "connect_token": made.connect,
        "stop_token": made.stop, "expires": made.expires_ms,
    });
    let client_pair = pair::parse(&role.relay, body.to_string().as_bytes(), at as i64).expect("the road's pair");
    let opened = Arc::new(AtomicUsize::new(0));
    let stop = match online {
        true => {
            let handler = Site { port: site(&certs).await, opened: opened.clone() };
            let (stop, stopped) = oneshot::channel();
            tokio::spawn(node(client_pair, handler, stopped));
            role.until_said("reverse node").await;
            Some(stop)
        }
        false => None,
    };
    let acceptor = acceptor(Certs::served(&certs.role, ROLE, &certs.role_challenge));
    let roads = Roads { ssh: Some(role.ssh.clone()), ..Roads::default() };
    let budget = Budget::new(Limits { connections: 64, per_address: 0, memory: None });
    let daemon = Daemon::new(roads, budget, acceptor, Arc::new(|_: pod_core::Event| {}));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(daemon.serve_tls(listener));
    Rig { role, certs, door: port, opened, pair: name, _stop: stop }
}

impl Rig {
    fn sessions(&self) -> usize {
        self.opened.load(Ordering::SeqCst)
    }

    fn published_lines(&self) -> usize {
        self.role.events.lock().unwrap().iter().filter(|line| line.starts_with("publish ")).count()
    }
}

/// Bytes from a fixed xorshift, so that a byte out of place shows.
fn pattern(len: usize) -> Vec<u8> {
    let mut x: u32 = 0x9e37_79b9;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

/// `GET /health` on `stream`, and the status line of its answer.
async fn health<S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin>(stream: &mut S) -> String {
    let ask = format!("GET /health HTTP/1.1\r\nHost: {ROLE}\r\nConnection: close\r\n\r\n");
    stream.write_all(ask.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(LIMIT, stream.read_to_end(&mut answer)).await;
    String::from_utf8_lossy(&answer).lines().next().unwrap_or_default().to_string()
}

/// The published name, in its case and in another, reaches the node's
/// HTTPS server, whose leaf the client gets, never the daemon's; 256 KiB go
/// up and come back whole; the road says the name and the visitor, at the
/// start and at the end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_published_name_reaches_the_node_s_server_with_its_own_certificate() {
    let p = start(true, None).await;
    for asked in [SITE, "Site.Publish.TEST"] {
        let got = visit(&p.certs, p.door, asked, &[HTTP1]).await.unwrap_or_else(|why| panic!("{asked}: {why}"));
        assert!(got.leaf == p.certs.site.der, "{asked}: the node's server's leaf");
        assert!(got.leaf != p.certs.role.der, "{asked}: not the daemon's");
        let (mut down, mut up) = tokio::io::split(got.tls);
        let sent = pattern(256 * 1024);
        // Its close_notify after the bytes: the server's echo, then its own,
        // ends the session at the node.
        let writer = {
            let sent = sent.clone();
            tokio::spawn(async move {
                let _ = up.write_all(&sent).await;
                let _ = up.shutdown().await;
            })
        };
        let mut back = vec![0u8; sent.len()];
        let read = tokio::time::timeout(LIMIT, down.read_exact(&mut back)).await;
        assert!(matches!(read, Ok(Ok(_))), "{asked}: the echo came back: {read:?}");
        assert!(back == sent, "{asked}: each byte, in order");
        writer.await.unwrap();
    }
    assert_eq!(p.sessions(), 2, "one session of the node for each visit");
    p.role.until_said(&format!("publish {SITE} from 127.0.0.1: to the node of {}", p.pair)).await;
    p.role.until_said(&format!("publish {SITE} from 127.0.0.1 ended after")).await;
}

/// The daemon's own name, an address with no name, and a request in
/// cleartext are the daemon's, as before: no session of the node, and no
/// line of a published name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_role_s_own_name_an_address_and_cleartext_go_to_the_role() {
    let p = start(true, None).await;
    for asked in [ROLE, "127.0.0.1"] {
        let mut got = visit(&p.certs, p.door, asked, &[HTTP1]).await.unwrap_or_else(|why| panic!("{asked}: {why}"));
        assert!(got.leaf == p.certs.role.der, "{asked}: the daemon's own leaf");
        assert_eq!(health(&mut got.tls).await, "HTTP/1.1 200 OK", "{asked}");
    }
    let mut plain = TcpStream::connect(("127.0.0.1", p.door)).await.unwrap();
    assert_eq!(health(&mut plain).await, "HTTP/1.1 200 OK", "the cleartext road");
    assert_eq!((p.sessions(), p.published_lines()), (0, 0));
}

/// A ClientHello of the published name, as rustls writes it, cut short: the
/// daemon waits for it within its bound, then gives what came to its own
/// TLS, which answers the rest; the node never hears of it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_hello_cut_short_goes_to_the_role_s_tls() {
    let p = start(true, None).await;
    let hello = captured_hello(&p.certs, SITE, &[HTTP1]).await;
    let mut tcp = TcpStream::connect(("127.0.0.1", p.door)).await.unwrap();
    tcp.write_all(&hello[..hello.len() / 2]).await.unwrap();
    tokio::time::sleep(HELLO_WAIT * 2).await;
    tcp.write_all(&hello[hello.len() / 2..]).await.unwrap();
    let mut first = [0u8; 1];
    let read = tokio::time::timeout(LIMIT, tcp.read_exact(&mut first)).await;
    assert!(matches!(read, Ok(Ok(_))), "the daemon's TLS answered: {read:?}");
    // A record of TLS's: its ServerHello, or its alert.
    assert!(matches!(first[0], 0x15 | 0x16), "{first:?}");
    assert_eq!((p.sessions(), p.published_lines()), (0, 0));
}

/// A CA's validation of the daemon's own name gets the daemon's leaf of
/// TLS-ALPN-01, and the handshake alone; one of the published name goes to
/// the node, whose server answers it with its own.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn acme_tls_1_of_the_role_s_name_is_the_role_s_and_of_the_published_name_the_node_s() {
    let p = start(true, None).await;
    let mut own = visit(&p.certs, p.door, ROLE, &[ACME_TLS_1]).await.expect("the daemon's validation");
    assert!(own.leaf == p.certs.role_challenge.der, "the daemon's leaf of TLS-ALPN-01");
    assert_eq!(own.alpn.as_deref(), Some(ACME_TLS_1));
    let mut rest = Vec::new();
    let _ = tokio::time::timeout(LIMIT, own.tls.read_to_end(&mut rest)).await;
    assert!(rest.is_empty(), "the handshake alone");
    assert_eq!((p.sessions(), p.published_lines()), (0, 0), "the daemon's own validation");
    let theirs = visit(&p.certs, p.door, SITE, &[ACME_TLS_1]).await.expect("the node's validation");
    assert!(theirs.leaf == p.certs.site_challenge.der, "the node's leaf of TLS-ALPN-01");
    assert_eq!(theirs.alpn.as_deref(), Some(ACME_TLS_1));
    assert_eq!(p.sessions(), 1);
    p.role.until_said(&format!("publish a CA's validation of {SITE} from 127.0.0.1: to the node of")).await;
}

/// A published name whose pair's node is away closes, and so does one that
/// names no pair of the road's; each says why on the road's lines.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_published_name_with_no_node_closes_and_says_why() {
    let away = start(false, None).await;
    assert!(visit(&away.certs, away.door, SITE, &[HTTP1]).await.is_err(), "no TLS answers for the name");
    away.role.until_said("node unavailable").await;
    let none = start(false, Some("p-nopairofthisname")).await;
    assert!(visit(&none.certs, none.door, SITE, &[HTTP1]).await.is_err(), "no TLS answers for the name");
    none.role.until_said("its pair p-nopairofthisname is not one of this relay's").await;
}

/// The ClientHellos that rustls writes, read as the daemon reads them: the
/// name as written, and a CA's validation by its ALPN alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_client_hellos_of_rustls_are_read_as_the_role_reads_them() {
    let certs = Certs::new();
    let read = |name: &str, acme: bool| sni::Read::Hello(sni::Hello { name: Some(name.to_string()), acme });
    assert_eq!(sni::read(&captured_hello(&certs, SITE, &[HTTP1]).await), read(SITE, false));
    assert_eq!(sni::read(&captured_hello(&certs, "Site.Publish.TEST", &[]).await), read("Site.Publish.TEST", false));
    assert_eq!(sni::read(&captured_hello(&certs, SITE, &[ACME_TLS_1]).await), read(SITE, true));
    let both = captured_hello(&certs, SITE, &[&b"h2"[..], ACME_TLS_1]).await;
    assert_eq!(sni::read(&both), read(SITE, false));
    // Each part of a whole hello waits for more.
    let hello = captured_hello(&certs, ROLE, &[HTTP1]).await;
    assert!((0..hello.len()).all(|cut| sni::read(&hello[..cut]) == sni::Read::More));
}
