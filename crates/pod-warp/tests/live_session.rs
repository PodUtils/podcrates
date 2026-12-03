//! A session that comes back, its TCP probe and its exit (podnet's
//! `src/warp/live.rs` and `src/warp/exit.rs`, T-339) against the stand-in
//! API and the stand-in edge on the loopback; an idle session whose proxy
//! ended its far side comes back with no packet of a client.

mod common;

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use common::edge::{self, Edge, Route};
use pod_core::{Dial, Target};
use pod_testkit::stand;
use pod_warp::live::{Closable, Live, LiveSettings};
use pod_warp::proxy::Tunnel;
use pod_warp::{Warp, WarpNet};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

const LIMIT: Duration = Duration::from_secs(10);
/// The port of the echo service inside the tunnel.
const ECHO_TCP: u16 = 80;
/// The body of the stand-in trace.
const TRACE: &str = "fl=1\nh=one.one.one.one\nip=104.28.0.9\ncolo=AMS\nloc=NL\nwarp=on\n";

/// The stand-in API, the edge with an echo route and a trace on port 443,
/// a registered device, and the TLS client that pins the key of the trace.
async fn world() -> (Edge, Arc<Warp>, Arc<rustls::ClientConfig>, stand::Stand) {
    let (edge, warp, tls, served, _) = world_with(None).await;
    (edge, warp, tls, served)
}

/// [`world`], with the doors behind a [`HalfOpen`] proxy when `keepalive`
/// is given, and that interval of the liveness check of a session.
async fn world_with(
    keepalive: Option<Duration>,
) -> (Edge, Arc<Warp>, Arc<rustls::ClientConfig>, stand::Stand, Option<HalfOpen>) {
    let echo = edge::echo_server().await;
    let (trace, tls) = trace_server().await;
    let api = stand::warp::Api::new("", "192.0.2.1", "2001:db8::1");
    let routes = vec![Route { port: ECHO_TCP, outside: echo }, Route { port: 443, outside: trace }];
    let edge = Edge::start(api.clone(), routes).await;
    api.serve_key(&edge.pem());
    let served = stand::http(api.handler()).unwrap();
    let proxy = match keepalive {
        Some(_) => Some(HalfOpen::start(edge.addr).await),
        None => None,
    };
    let door = proxy.as_ref().map_or(edge.addr, |p| p.addr);
    let moved = common::Moved::new(vec![(edge::door_v4(), door), (edge::door_v6(), door)]);
    let (mut settings, _) = common::settings(&format!("http://{}", served.addr()), moved);
    if let Some(every) = keepalive {
        settings.net.keepalive = every;
    }
    let warp = Warp::register(settings).await.unwrap();
    (edge, Arc::new(warp), tls, served, proxy)
}

/// A TCP proxy in front of the doors that a test cuts, as podnet's CONNECT
/// proxy that reset its far side (PodUtils/podnet#802): the cut ends the
/// far side of each connection open at that time, keeps the side of the
/// client open with nothing to read, and resets it at the first byte that
/// the client writes. A connection after the cut is not cut.
struct HalfOpen {
    addr: SocketAddr,
    cut: tokio::sync::watch::Sender<u32>,
    /// The bytes that a client wrote to a cut connection.
    written_after: Arc<std::sync::atomic::AtomicUsize>,
}

impl HalfOpen {
    async fn start(far: SocketAddr) -> HalfOpen {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (cut, cuts) = tokio::sync::watch::channel(0u32);
        let written_after = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let written = written_after.clone();
        tokio::spawn(async move {
            loop {
                let client = common::accept(&listener).await;
                let (mut cuts, written) = (cuts.clone(), written.clone());
                cuts.mark_unchanged();
                tokio::spawn(async move {
                    let Ok(far) = tokio::net::TcpStream::connect(far).await else { return };
                    let Some(client) = relay(client, far, &mut cuts).await else { return };
                    held_until_written(client, &written).await;
                });
            }
        });
        HalfOpen { addr, cut, written_after }
    }

    /// Cut each connection that is open now.
    fn cut(&self) {
        self.cut.send_modify(|n| *n += 1);
    }
}

/// The bytes of each side to the other, until a side ends (None) or the
/// cut comes (the client's side, with the far side ended).
async fn relay(
    mut client: tokio::net::TcpStream,
    mut far: tokio::net::TcpStream,
    cuts: &mut tokio::sync::watch::Receiver<u32>,
) -> Option<tokio::net::TcpStream> {
    let (mut up, mut down) = ([0u8; 16384], [0u8; 16384]);
    loop {
        tokio::select! {
            n = client.read(&mut up) => match n {
                Ok(n) if n > 0 => far.write_all(&up[..n]).await.ok()?,
                _ => return None,
            },
            n = far.read(&mut down) => match n {
                Ok(n) if n > 0 => client.write_all(&down[..n]).await.ok()?,
                _ => return None,
            },
            _ = cuts.changed() => {
                let _ = far.set_zero_linger();
                drop(far);
                return Some(client);
            }
        }
    }
}

/// Hold the client's side of a cut connection, then reset it at the first
/// byte that the client writes.
async fn held_until_written(mut client: tokio::net::TcpStream, written: &std::sync::atomic::AtomicUsize) {
    let mut byte = [0u8; 1];
    if let Ok(n) = client.read(&mut byte).await {
        written.fetch_add(n, std::sync::atomic::Ordering::SeqCst);
    }
    let _ = client.set_zero_linger();
}

/// An HTTPS server of the trace on the loopback with a key of its own, and
/// the TLS client that pins that key.
async fn trace_server() -> (SocketAddr, Arc<rustls::ClientConfig>) {
    let key = pod_warp::key::DeviceKey::generate().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let certified = Arc::new(key.certified(now - 60));
    let config = rustls::ServerConfig::builder_with_provider(common::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(One(certified)));
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let tcp = common::accept(&listener).await;
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                let mut head = Vec::new();
                let mut byte = [0u8; 1];
                while !head.ends_with(b"\r\n\r\n") && tls.read_exact(&mut byte).await.is_ok() {
                    head.push(byte[0]);
                }
                let text = String::from_utf8_lossy(&head);
                let body = match text.starts_with("GET /cdn-cgi/trace HTTP/1.0\r\n") {
                    true if text.contains("\r\nHost: one.one.one.one\r\n") => TRACE,
                    _ => "not the trace\n",
                };
                let answer = format!("HTTP/1.0 200 OK\r\ncontent-type: text/plain\r\n\r\n{body}");
                let _ = tls.write_all(answer.as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    let identity = pod_warp::Identity::generate().unwrap();
    let client = pod_warp::tls::client_config(common::provider(), &identity, key.spki(), b"h2").unwrap();
    (addr, client)
}

/// One certificate for each handshake.
#[derive(Debug)]
struct One(Arc<rustls::sign::CertifiedKey>);

impl rustls::server::ResolvesServerCert for One {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }
}

async fn echo_through(net: &dyn Dial) {
    let target = Target::Addr("203.0.113.9:80".parse().unwrap());
    let mut connected = net.dial(&target, tokio::time::Instant::now() + LIMIT).await.unwrap();
    connected.io.write_all(b"live").await.unwrap();
    let mut got = [0u8; 4];
    tokio::time::timeout(LIMIT, connected.io.read_exact(&mut got)).await.expect("an echo").unwrap();
    assert_eq!(&got, b"live");
}

/// PodUtils/podnet issue 75: the edge ends the session; `Live` opens a new
/// one, and the proxy's tunnel gives it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_session_comes_back_after_the_edge_ends_it() {
    pod_testkit::need_loopback!();
    let (edge, warp, _, _served) = world().await;
    let settings = LiveSettings { base: Duration::from_millis(50), probe: None, ..LiveSettings::default() };
    let live: Arc<Live<WarpNet>> = warp.connect_live(&settings).await.unwrap();
    let first = live.get().await.unwrap();
    echo_through(first.as_ref()).await;
    // A new session changes the report of the data path.
    let mut changes = live.report();
    edge.end_sessions();
    tokio::time::timeout(LIMIT, changes.changed()).await.expect("a new session").unwrap();
    let tunnel: Arc<dyn Tunnel> = live.clone();
    let next = tokio::time::timeout(LIMIT, tunnel.session()).await.expect("a new session").unwrap();
    echo_through(next.as_ref()).await;
    assert!(first.is_closed());
    assert_eq!(live.reconnects(), 1);
    assert_eq!(edge.tunnels(), 2);
}

/// PodUtils/podnet@T-068: the TCP probe of a session reaches its target
/// through the tunnel, and fails on a closed session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_tcp_probe_of_a_session_reaches_its_target() {
    pod_testkit::need_loopback!();
    let (_edge, warp, _, _served) = world().await;
    let net = warp.connect().await.unwrap();
    let target: SocketAddr = "203.0.113.9:80".parse().unwrap();
    assert!(Closable::probe_tcp(&net, target, LIMIT).await);
    Closable::close(&net, "the test closes it");
    assert_eq!(Closable::reason(&net).as_deref(), Some("the test closes it"));
    assert!(!Closable::probe_tcp(&net, target, LIMIT).await);
}

/// PodUtils/podnet issue 147: the exit of a session is the trace of
/// 1.1.1.1 over HTTPS through the tunnel, with the name of the trace.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_exit_of_a_session_is_read_from_the_trace() {
    pod_testkit::need_loopback!();
    let (_edge, warp, tls, _served) = world().await;
    let net = warp.connect().await.unwrap();
    let exit = pod_warp::exit::trace(&net, &tls).await.unwrap();
    assert_eq!(exit.colo, "AMS");
    assert_eq!(exit.loc.as_deref(), Some("NL"));
    assert_eq!(exit.ip.as_deref(), Some("104.28.0.9"));
    assert_eq!(exit.warp.as_deref(), Some("on"));
}

/// PodUtils/podnet#802, ask 1: a proxy ends the far side of an idle
/// session and keeps the side of the client open. The PING of the idle
/// session finds it: the session closes, and `Live` opens a new one with
/// no packet of a client.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_idle_session_that_a_proxy_cut_comes_back_with_no_packet_of_a_client() {
    pod_testkit::need_loopback!();
    let every = Duration::from_millis(200);
    let (edge, warp, _, _served, proxy) = world_with(Some(every)).await;
    let proxy = proxy.expect("the proxy");
    let settings = LiveSettings { base: Duration::from_millis(50), probe: None, ..LiveSettings::default() };
    let live: Arc<Live<WarpNet>> = warp.connect_live(&settings).await.unwrap();
    let first = live.get().await.unwrap();
    let mut changes = live.report();
    proxy.cut();
    tokio::time::timeout(LIMIT, changes.changed()).await.expect("a new session with no client").unwrap();
    assert!(first.is_closed());
    assert!(proxy.written_after.load(std::sync::atomic::Ordering::SeqCst) > 0, "the session wrote after the cut");
    // A busy host can miss one PING more and open one session more (T-1870):
    // each session is one tunnel of the edge, and no client sent a packet.
    // The report of the change can come before the count of the reconnect.
    let counted = tokio::time::timeout(LIMIT, async {
        while live.reconnects() == 0 {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await;
    assert!(counted.is_ok(), "no new session");
    let reconnects = live.reconnects();
    assert_eq!(edge.tunnels(), reconnects as usize + 1, "one tunnel for each session");
    let next = live.get().await.unwrap();
    echo_through(next.as_ref()).await;
}
