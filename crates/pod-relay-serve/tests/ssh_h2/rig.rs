//! The daemon of `ssh_h2.rs` behind TLS on the loopback, with the ssh road
//! minting for anyone and dialing the loopback, its TLS a self-signed leaf
//! of [`NAME`] that offers the protocols that a test names; a counter of
//! its TCP connections in front of it; and the clients of the tests.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use bytes::Bytes;
use pod_core::Event;
use pod_relay_core::ssh::nets::OwnerId;
use pod_relay_core::ssh::said;
use pod_relay_core::token::{self, Scope};
use pod_relay_serve::ssh::{self, Ssh};
use pod_relay_serve::{Budget, Daemon, Limits, Roads};
use pod_tls::server::Served;
use pod_ws::frame::OPCODE_BINARY;
use pod_ws::h2_road::{self, Pool, Road};
use pod_ws::{ConnectError, Endpoint, RelaySession, Trust, WsClientConfig};
use sha2::{Digest, Sha256};
use tokio::net::{TcpListener, TcpStream};

pub const NAME: &str = "relay.h2.test";
pub const GREETING: &[u8] = b"SSH-2.0-echo-of-the-test\r\n";
pub const H2: &[u8] = pod_relay_core::http2::ALPN;
pub const HTTP1: &[u8] = pod_tls::server::HTTP1;
pub const LIMIT: Duration = Duration::from_secs(60);

/// The connections of the tests: each test has its own port, so its own
/// hosts.
static POOL: Pool = Pool::new();

/// The daemon, its port, its TLS connections counted, and what it said.
pub struct Tls {
    pub port: u16,
    pub accepted: Arc<AtomicUsize>,
    events: Arc<Mutex<Vec<String>>>,
    root: PathBuf,
    cert: String,
}

impl Tls {
    pub async fn start(alpn: &'static [&'static [u8]], tag: &str) -> Tls {
        let events = Arc::new(Mutex::new(Vec::new()));
        let said = events.clone();
        let sink = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
        let mut road = Ssh::new(vec![crate::common::secret()], sink.clone()).expect("random bytes");
        road.policy.private = true;
        // The nets of a relay in memory, for the refusal of a body too large.
        let keep: ssh::nets::Keep = Arc::new(|_: &OwnerId, _: Option<&[u8]>| Ok(()));
        let limits = ssh::nets::Limits::default();
        let held = ssh::nets::Nets::open(Vec::new(), keep, None, limits, Arc::new(|| 0), ssh::now_ms());
        road.nets = Some(Arc::new(held));
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let cert = rcgen::CertificateParams::new(vec![NAME.to_string()]).unwrap().self_signed(&key).unwrap();
        let (cert, key) = (cert.pem(), key.serialize_pem());
        let served = Served::new(None);
        served.set(pod_tls::server::certified(cert.as_bytes(), key.as_bytes()).unwrap());
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let acceptor = pod_tls::server::acceptor_for(provider, served, alpn).unwrap();
        let roads = Roads { ssh: Some(Arc::new(road)), ..Roads::default() };
        let budget = Budget::new(Limits { connections: 1024, per_address: 0, memory: None });
        let daemon = Daemon::new(roads, budget, acceptor, sink);
        let inner = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let daemon_port = inner.local_addr().unwrap().port();
        tokio::spawn(daemon.serve_tls(inner));
        // The counter: each TCP connection, carried to the daemon whole.
        let front = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = front.local_addr().unwrap().port();
        let accepted = Arc::new(AtomicUsize::new(0));
        let counted = accepted.clone();
        tokio::spawn(async move {
            while let Ok((mut tcp, _)) = front.accept().await {
                counted.fetch_add(1, Ordering::SeqCst);
                tokio::spawn(async move {
                    let Ok(mut to) = TcpStream::connect(("127.0.0.1", daemon_port)).await else { return };
                    let _ = tokio::io::copy_bidirectional(&mut tcp, &mut to).await;
                });
            }
        });
        // A directory of each call, not of each tag: two tests of one tag
        // would write their roots over each other's, and a pid alone is not
        // unique across PID namespaces.
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        let call = CALLS.fetch_add(1, Ordering::SeqCst);
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-h2-{}-{tag}-{call}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let root = dir.join("root.pem");
        std::fs::write(&root, &cert).unwrap();
        Tls { port, accepted, events, root, cert }
    }

    pub fn trust(&self) -> Trust {
        Trust::File(self.root.clone())
    }

    pub fn config(&self, target: u16) -> WsClientConfig {
        let path = pod_relay::relay::forward_path("127.0.0.1", target).unwrap();
        WsClientConfig {
            endpoint: Endpoint { host: NAME.into(), port: self.port, path },
            trust: self.trust(),
            server_name: NAME.into(),
            timeout: LIMIT,
            idle_timeout: Some(LIMIT),
            way: way(),
            limits: pod_ws::Limits::RELAY,
        }
    }

    /// A `forward` token of the road that lives one hour.
    pub fn token(&self) -> String {
        token::mint(&crate::common::secret(), Scope::Forward, ssh::now_ms(), 3_600_000).unwrap()
    }

    pub fn events(&self) -> Vec<String> {
        self.events.lock().unwrap().clone()
    }

    /// How many times the daemon said `line`: its words, whole, before its
    /// fields.
    pub fn said(&self, line: &str) -> usize {
        self.lines(line).len()
    }

    /// The daemon's lines whose words are `line`.
    pub fn lines(&self, line: &str) -> Vec<String> {
        self.events().into_iter().filter(|l| said::words(l) == line).collect()
    }
}

impl Drop for Tls {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.root.parent().unwrap());
    }
}

/// The way of the tests, which finds [`NAME`] on the loopback.
pub fn way() -> pod_ws::Way {
    let pins = vec![(NAME.to_string(), "127.0.0.1".parse().unwrap())];
    let settings = pod_proxy::Settings::new("pod-relay-serve", pod_proxy::ProxyChoice::Direct);
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(pins));
    let dialer = Arc::new(pod_proxy::Dialer::new(settings, resolve));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    pod_ws::Way::new(tls, dialer, "pod-relay-serve/test")
}

/// A session of `config` with `token` on the road of HTTP/2.
pub async fn connect(config: &WsClientConfig, token: &str) -> Result<(RelaySession, Road), ConnectError> {
    tokio::time::timeout(LIMIT * 2, h2_road::connect(&POOL, config, token)).await.expect("an answer within the limit")
}

pub fn digest(data: &[u8]) -> [u8; 32] {
    Sha256::digest(data).into()
}

/// The greeting, then `size` bytes out through `session` in messages of 64
/// KiB while the echo is read: each byte back once, in order, by digest.
pub async fn each_way(session: RelaySession, size: usize, seed: u64) {
    let session = Arc::new(session);
    let out = crate::http_road_harness::bytes(size, seed);
    let sent = digest(&out);
    let writer = {
        let session = session.clone();
        tokio::spawn(async move {
            for chunk in out.chunks(64 * 1024) {
                session.send_binary(chunk).await.expect("a message out");
            }
        })
    };
    let (mut back, mut got, mut greeting) = (Sha256::new(), 0, Vec::new());
    let read = async {
        while got < size {
            let frame = session.read_frame().await.expect("a message back");
            assert_eq!(frame.opcode, OPCODE_BINARY);
            let mut payload = &frame.payload[..];
            if greeting.len() < GREETING.len() {
                let n = (GREETING.len() - greeting.len()).min(payload.len());
                greeting.extend_from_slice(&payload[..n]);
                payload = &payload[n..];
            }
            got += payload.len();
            back.update(payload);
        }
    };
    // The limit guards a hang; eight sessions at once are slow in an emulator.
    let limit = pod_testkit::host::scaled(LIMIT);
    tokio::time::timeout(limit, read).await.expect("the echo within the limit");
    writer.await.unwrap();
    assert_eq!(greeting, GREETING, "the target's greeting first");
    assert_eq!(got, size, "each byte came back once");
    assert_eq!(<[u8; 32]>::from(back.finalize()), sent, "the digests are equal");
    let _ = session.send_close(1000, "").await;
}

/// HTTP/2 to the daemon, as a client of the test's own: TLS for [`NAME`]
/// that offers `h2` alone.
pub async fn h2_client(tls: &Tls) -> h2::client::SendRequest<Bytes> {
    let mut roots = rustls::RootCertStore::empty();
    let der: rustls::pki_types::CertificateDer =
        rustls::pki_types::pem::PemObject::from_pem_slice(tls.cert.as_bytes()).unwrap();
    roots.add(der).unwrap();
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    config.alpn_protocols = vec![H2.to_vec()];
    let tcp = TcpStream::connect(("127.0.0.1", tls.port)).await.unwrap();
    let name = rustls::pki_types::ServerName::try_from(NAME.to_string()).unwrap();
    let stream = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(name, tcp).await.unwrap();
    let (sender, connection) = h2::client::handshake(stream).await.unwrap();
    tokio::spawn(async move {
        let _ = connection.await;
    });
    sender
}

/// One request on `sender`, with `body`: its status and its body as text.
pub async fn ask(
    sender: &h2::client::SendRequest<Bytes>,
    request: http::Request<()>,
    body: &[u8],
) -> Result<(u16, String), h2::Error> {
    let mut sender = sender.clone().ready().await?;
    let (response, mut send) = sender.send_request(request, body.is_empty())?;
    if !body.is_empty() {
        send.send_data(Bytes::copy_from_slice(body), true)?;
    }
    let response = tokio::time::timeout(LIMIT, response).await.expect("an answer in time")?;
    let status = response.status().as_u16();
    let mut recv = response.into_body();
    let mut text = Vec::new();
    while let Some(chunk) = recv.data().await {
        let chunk = chunk?;
        let _ = recv.flow_control().release_capacity(chunk.len());
        text.extend_from_slice(&chunk);
    }
    Ok((status, String::from_utf8_lossy(&text).into_owned()))
}
