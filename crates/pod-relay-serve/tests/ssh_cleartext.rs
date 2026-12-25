//! The cleartext road at the daemon's TLS listener, as podssh's
//! `relay_serve_cleartext.rs` runs its role, on the loopback: the listener
//! takes TLS, or, by the first byte of a connection, the cleartext road. A
//! stand-in proxy of the test's, the host's proxy of the client, intercepts
//! TLS: it resets each ClientHello and carries cleartext. `pod_relay::open`
//! tries the TLS road first, which fails at the proxy, then, last, the
//! cleartext road: a token of one session minted in cleartext, and the
//! session with it, to a target that greets with OpenSSH's version line.
//! The token works once, and a second use is refused; a token of 72 h is
//! refused in cleartext, and so is each request that the road does not
//! need. With the road off, a request in cleartext gets no answer of HTTP.

mod common;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::Event;
use pod_relay::Context;
use pod_relay::cache::Cache;
use pod_relay::failover::Mode;
use pod_relay::open::Request;
use pod_relay::relay::{Relay, RelayList};
use pod_relay_core::ssh::said;
use pod_relay_core::token::{self, Scope};
use pod_relay_serve::ssh::{self, Ssh};
use pod_relay_serve::{Budget, Daemon, Limits, Roads};
use pod_tls::server::{HTTP1, Served};
use pod_ws::cleartext::{self, Heard};
use pod_ws::client::ConnectError;
use pod_ws::frame::OPCODE_BINARY;
use pod_ws::{Endpoint, RelaySession, Trust, WsClientConfig};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const LIMIT: Duration = Duration::from_secs(20);

/// OpenSSH's version line, in the form that its sshd sends it first.
const BANNER: &[u8] = b"SSH-2.0-OpenSSH_9.6p1 Ubuntu-3ubuntu13.5\r\n";

/// The daemon on a free port of the loopback, and what it said.
struct Role {
    port: u16,
    events: Arc<Mutex<Vec<String>>>,
}

impl Role {
    /// The daemon with the forward road, minting for anyone, its targets on
    /// the loopback allowed, with the cleartext road beside TLS when
    /// `cleartext`.
    async fn start(cleartext: bool) -> Role {
        let events = Arc::new(Mutex::new(Vec::new()));
        let said = events.clone();
        let sink = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
        let mut road = Ssh::new(vec![common::secret()], sink.clone()).expect("random bytes");
        road.policy.private = true;
        road.cleartext = cleartext;
        let (cert, key) = common::certificate();
        let served = Served::new(None);
        served.set(pod_tls::server::certified(cert.as_bytes(), key.as_bytes()).unwrap());
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let acceptor = pod_tls::server::acceptor_for(provider, served, &[HTTP1]).unwrap();
        let roads = Roads { ssh: Some(Arc::new(road)), ..Roads::default() };
        let budget = Budget::new(Limits { connections: 1024, per_address: 0, memory: None });
        let daemon = Daemon::new(roads, budget, acceptor, sink);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
        let port = listener.local_addr().unwrap().port();
        tokio::spawn(daemon.serve_tls(listener));
        Role { port, events }
    }

    fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    /// Whether the daemon said `line`: its words, whole, before its fields.
    fn said(&self, line: &str) -> bool {
        self.events().iter().any(|l| said::words(l) == line)
    }
}

/// A target on the loopback that sends [`BANNER`] to each connection, then
/// reads until its end.
async fn banner() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(BANNER).await;
                let mut sink = vec![0u8; 4096];
                while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
            });
        }
    });
    port
}

/// The stand-in proxy: each CONNECT taken, whatever it names; then a
/// ClientHello reset and cleartext carried to the daemon's port, as a proxy
/// that intercepts TLS by its SNI or its certificate does. It keeps the
/// first byte of each tunnel, in order.
struct Interceptor {
    port: u16,
    firsts: Arc<Mutex<Vec<u8>>>,
}

impl Interceptor {
    async fn start(role: u16) -> Interceptor {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let firsts = Arc::new(Mutex::new(Vec::new()));
        let kept = firsts.clone();
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                tokio::spawn(tunnel(tcp, role, kept.clone()));
            }
        });
        Interceptor { port, firsts }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn firsts(&self) -> Vec<u8> {
        self.firsts.lock().unwrap().clone()
    }
}

async fn tunnel(mut tcp: TcpStream, role: u16, firsts: Arc<Mutex<Vec<u8>>>) {
    // The CONNECT's head byte by byte, so that nothing of the tunnel is read.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match tokio::time::timeout(LIMIT, tcp.read(&mut byte)).await {
            Ok(Ok(1)) if head.len() < 16 * 1024 => head.push(byte[0]),
            _ => return,
        }
    }
    if tcp.write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n").await.is_err() {
        return;
    }
    let mut first = [0u8; 1];
    let Ok(Ok(1)) = tokio::time::timeout(LIMIT, tcp.peek(&mut first)).await else { return };
    firsts.lock().unwrap().push(first[0]);
    if first[0] == 0x16 {
        // A reset, as such a proxy ends a ClientHello that it does not carry.
        let _ = tcp.set_zero_linger();
        return;
    }
    let Ok(mut to) = TcpStream::connect(("127.0.0.1", role)).await else { return };
    let _ = tokio::io::copy_bidirectional(&mut tcp, &mut to).await;
}

/// The context of the client, through `proxy` or directly, with no cache,
/// so that no token of an earlier run is read.
fn context(proxy: pod_proxy::ProxyChoice) -> Context {
    let settings = pod_proxy::Settings::new("pod-relay-serve", proxy);
    let dialer = Arc::new(pod_proxy::Dialer::new(settings, Arc::new(pod_proxy::resolve::System::new())));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    Context::new(pod_ws::Way::new(tls, dialer, "pod-relay-serve/test"), Cache::none())
}

/// The first payload of `session`, past the road's empty keepalives.
async fn first_bytes(session: &RelaySession) -> Vec<u8> {
    loop {
        let frame = tokio::time::timeout(LIMIT, session.read_frame()).await.expect("a frame in time").expect("a frame");
        assert_eq!(frame.opcode, OPCODE_BINARY, "{:?}", String::from_utf8_lossy(&frame.payload));
        if !frame.payload.is_empty() {
            return frame.payload;
        }
    }
}

/// One request in cleartext straight to the daemon: its status and its body.
async fn http(port: u16, method: &str, path: &str) -> (u16, String) {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    let body = if method == "POST" { "Content-Length: 2\r\n\r\n{}" } else { "\r\n" };
    let request = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n{body}");
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(LIMIT, tcp.read_to_end(&mut answer)).await.expect("an answer in time").unwrap();
    let text = String::from_utf8_lossy(&answer).into_owned();
    let status = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    (status, body)
}

/// The road's upgrade at `path`, straight to the daemon.
fn straight(ctx: &Context, port: u16, path: &str) -> WsClientConfig {
    WsClientConfig {
        endpoint: Endpoint { host: "127.0.0.1".into(), port, path: path.to_string() },
        trust: Trust::Default,
        server_name: "127.0.0.1".into(),
        timeout: LIMIT,
        idle_timeout: Some(LIMIT),
        way: ctx.way.clone(),
        limits: pod_ws::Limits::RELAY,
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn after_the_tls_road_failed_the_session_opens_in_cleartext() {
    let target = banner().await;
    let role = Role::start(true).await;
    let proxy = Interceptor::start(role.port).await;
    let ctx = context(pod_proxy::ProxyChoice::Via(pod_proxy::Proxy::parse(&proxy.url()).unwrap()));
    // The daemon by a name that only the proxy reaches, as a relay's name is.
    let relays = RelayList { hosts: vec![Relay { host: "relay-a.test".into(), port: role.port }], explicit: true };
    let path = pod_relay::relay::forward_path("127.0.0.1", target).unwrap();
    let (shown, trust) = (format!("127.0.0.1:{target}"), Trust::Default);
    let request = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: &shown,
        rounds: 1,
        failover: Mode::Staggered,
    };
    let mut notes: Vec<String> = Vec::new();
    let opened = pod_relay::open(&request, &mut |note: &str| notes.push(note.to_string())).await;
    let opened = opened.unwrap_or_else(|failure| panic!("{:?}; notes {notes:?}", failure.lines(&shown)));
    assert!(opened.cleartext, "the cleartext road carries it");
    let firsts = proxy.firsts();
    let clear = firsts.iter().position(|b| *b != 0x16).expect("a request in cleartext");
    assert!(clear > 0 && firsts[clear..].iter().all(|b| *b != 0x16), "the TLS road first: {firsts:?}");
    assert_eq!(first_bytes(&opened.session).await, BANNER, "OpenSSH's version line through the session");
    for line in ["cleartext POST /v1/mint", "mint once", "cleartext GET /connect/", "upgrade"] {
        assert!(role.said(line), "the daemon said no {line:?}: {:?}", role.events());
    }
    assert!(!role.said("mint"), "no token of 72 h was minted: {:?}", role.events());
    // The session's line names the client, the proxy here, and its target.
    let upgrade = role.events().into_iter().find(|l| said::words(l) == "upgrade").unwrap_or_default();
    let fields = (said::field(&upgrade, "client"), said::field(&upgrade, "target"));
    assert_eq!(fields, (Some("127.0.0.1"), Some(&*shown)), "{upgrade}");
    assert!(notes.iter().any(|n| n.contains("carries the session in cleartext")), "{notes:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_one_session_works_once_and_no_other_token_goes_in_cleartext() {
    let target = banner().await;
    let role = Role::start(true).await;
    let path = pod_relay::relay::forward_path("127.0.0.1", target).unwrap();
    // The client's road, its mint and its upgrade, straight to the daemon.
    let ctx = context(pod_proxy::ProxyChoice::Direct);
    let relay = Relay { host: "127.0.0.1".into(), port: role.port };
    let session = pod_relay::cleartext::attempt(&ctx, &relay, &path, LIMIT).await;
    assert_eq!(first_bytes(&session.expect("the road")).await, BANNER);
    // A token of one session, minted in cleartext as the road mints it: its
    // first upgrade passes, a second is refused.
    let (status, body) = http(role.port, "POST", "/v1/mint?once=1").await;
    assert_eq!(status, 200, "{body}");
    let minted: serde_json::Value = serde_json::from_str(&body).expect("JSON");
    assert_eq!(minted["once"], true, "{body}");
    let token = minted["token"].as_str().expect("a token").to_string();
    let config = straight(&ctx, role.port, &path);
    let first = cleartext::connect(&config, &token).await.expect("the first use");
    assert_eq!(first.taken(), Some(0), "the client asks for the window by itself");
    assert_eq!(first_bytes(&first).await, BANNER);
    let Err(second) = cleartext::connect(&config, &token).await else { panic!("a second use is refused") };
    let words = "a token of one session alone";
    assert!(matches!(&second, ConnectError::Refused { status: 403, body, .. } if body.contains(words)), "{second:?}");
    // A token of 72 h, as the contract mints it: refused in cleartext.
    let long = token::mint(&common::secret(), Scope::Forward, ssh::now_ms(), 72 * 3600 * 1000).unwrap();
    let Err(refused) = cleartext::connect(&config, &long).await else {
        panic!("a token of 72 h is refused in cleartext")
    };
    assert!(matches!(&refused, ConnectError::Refused { status: 403, .. }), "{refused:?}");
    // The mint of a token of 72 h, the documents and the reverse road go
    // over TLS alone.
    for (method, path) in [("POST", "/v1/mint"), ("GET", "/relays.json"), ("POST", "/v1/pair"), ("GET", "/trace")] {
        let (status, body) = http(role.port, method, path).await;
        assert_eq!(status, 403, "{method} {path}: {body}");
    }
    // The daemon's `/health`, as over TLS.
    let (status, body) = http(role.port, "GET", "/health").await;
    assert!(status == 200 && body.contains("tcp-ssh-relay"), "{status}: {body}");
    assert!(role.said("cleartext GET /health"), "{:?}", role.events());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_the_road_off_a_request_in_cleartext_gets_no_answer_of_http() {
    let role = Role::start(false).await;
    let ctx = context(pod_proxy::ProxyChoice::Direct);
    let heard = cleartext::probe(&ctx.way, "127.0.0.1", role.port, LIMIT).await;
    assert!(matches!(heard, Heard::Tls | Heard::Cut(_)), "TLS alone: {heard:?}");
    assert!(!heard.passed());
    assert!(role.events().is_empty(), "nothing was served: {:?}", role.events());
}
