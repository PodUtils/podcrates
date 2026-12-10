//! The daemon on the loopback with a self-signed certificate of two names
//! (and of the address of the loopback, which iroh's client dials), and a
//! client of its TLS.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use iroh::{EndpointId, RelayUrl, SecretKey};
use iroh_relay::client::{Client, ClientBuilder};
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::relay::{ClientToRelayMsg, Datagrams, RelayToClientMsg};
use n0_future::{SinkExt, StreamExt};
use pod_core::entropy::OsEntropy;
use pod_core::{Event, Events};
use pod_derp::server::{Admission, DerpServer};
use pod_iroh::serve::{Gate, Relay};
use pod_relay_core::token::{self, Scope, Secret};
use pod_relay_serve::ssh::Mint;
use pod_relay_serve::{Budget, Daemon, Limits, Roads};
use pod_tls::server::{HTTP1, Served};
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::client::TlsStream;

pub const LIMIT: Duration = Duration::from_secs(20);
pub const NAMES: [&str; 2] = ["derp.test", "iroh.test"];
/// A name of the certificate whose label names the ts relay.
pub const TS_NAME: &str = "derp.ts.test";
const SECRET: &[u8] = b"test-mint-secret-0123456789abcdef";

pub fn events() -> Arc<dyn Events> {
    Arc::new(|event: Event| eprintln!("daemon: {event}"))
}

pub fn secret() -> Secret {
    Secret::new(SECRET).unwrap()
}

/// An `iroh` token that lives one hour.
pub fn iroh_token() -> String {
    token::mint(&secret(), Scope::Iroh, pod_iroh::serve::now_ms(), 3_600_000).unwrap()
}

/// The certificate of [`NAMES`], [`TS_NAME`] and 127.0.0.1, and its key,
/// in PEM.
pub fn certificate() -> (String, String) {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let names = NAMES.iter().chain([&TS_NAME]).map(|n| n.to_string()).collect::<Vec<_>>();
    let mut params = rcgen::CertificateParams::new(names).unwrap();
    params.subject_alt_names.push(rcgen::SanType::IpAddress([127, 0, 0, 1].into()));
    let cert = params.self_signed(&key).unwrap();
    (cert.pem(), key.serialize_pem())
}

/// iroh's resolver of the tests: each name is the loopback, so that a
/// client dials a name of the certificate.
#[derive(Debug, Clone)]
pub struct Loopback;

type Lookup<T> = n0_future::boxed::BoxFuture<Result<iroh_dns::dns::BoxIter<T>, iroh_dns::dns::DnsError>>;

impl iroh_dns::dns::Resolver for Loopback {
    fn lookup_ipv4(&self, _host: String) -> Lookup<std::net::Ipv4Addr> {
        Box::pin(async { Ok(Box::new([std::net::Ipv4Addr::LOCALHOST].into_iter()) as iroh_dns::dns::BoxIter<_>) })
    }

    fn lookup_ipv6(&self, _host: String) -> Lookup<std::net::Ipv6Addr> {
        Box::pin(async { Ok(Box::new(std::iter::empty()) as iroh_dns::dns::BoxIter<_>) })
    }

    fn lookup_txt(&self, _host: String) -> Lookup<iroh_dns::dns::TxtRecordData> {
        Box::pin(async { Ok(Box::new(std::iter::empty()) as iroh_dns::dns::BoxIter<_>) })
    }

    fn clear_cache(&self) {}

    fn reset(&self) -> Box<dyn iroh_dns::dns::Resolver> {
        Box::new(Loopback)
    }
}

/// A running daemon and what its tests read.
pub struct Running {
    pub at: SocketAddr,
    pub daemon: Arc<Daemon>,
    pub root: CertificateDer<'static>,
    /// The resident memory that the budget reads.
    pub memory: Arc<AtomicU64>,
    /// The pair of each name, for a UDP road of a test.
    pub served: Arc<Served>,
    /// The certificate in PEM, for a client that reads a file of roots.
    pub cert: String,
}

/// A daemon with the DERP road of `derp`, the iroh road that admits a
/// live `iroh` token and the forward road that dials private targets, under a cap of `connections` and a ceiling of 1000
/// bytes of the memory that [`Running::memory`] gives (0 at the start).
pub async fn daemon(derp: Admission, connections: usize) -> Running {
    daemon_with(derp, connections, Mint::Anyone).await
}

/// [`daemon`] whose ssh road mints for `mint`: where it mints for keys, the
/// iroh road admits the endpoints of those keys alone, as `podrelay serve`
/// builds it.
pub async fn daemon_with(derp: Admission, connections: usize, mint: Mint) -> Running {
    let (cert, key) = certificate();
    let pair = pod_tls::server::certified(cert.as_bytes(), key.as_bytes()).unwrap();
    let served = Served::new(None);
    served.set_for(&NAMES, pair.clone());
    served.set_for(&[TS_NAME], pair.clone());
    served.set(pair);
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    // HTTP/2 first, as `podrelay serve` offers it: the clients of DERP and
    // iroh choose by ALPN.
    let alpn = [pod_relay_core::http2::ALPN, HTTP1];
    let acceptor = pod_tls::server::acceptor_for(provider, served.clone(), &alpn).unwrap();
    let derp = DerpServer::new(pod_derp::Secret::random(&mut OsEntropy).unwrap(), derp, events(), Box::new(OsEntropy));
    // The forward road dials the test's targets on the loopback.
    let mut ssh = pod_relay_serve::ssh::Ssh::new(vec![secret()], events()).unwrap();
    ssh.policy.private = true;
    // A mint at the name of the iroh relay gives its scope, and
    // `/relays.json` names the two meeting points.
    ssh.iroh = vec![secret()];
    ssh.meet = pod_relay_serve::ssh::Meet { iroh: true, derp: Some(derp.clone()) };
    let gate = Gate::tokens(vec![secret()]);
    let iroh = Some(match pod_relay_serve::ssh::meet::door(mint.clone(), events()) {
        Some(door) => Relay::with(gate, None, Arc::new(door)),
        None => Relay::new(gate),
    });
    ssh.mint = mint;
    let roads = Roads { derp: Some(derp), iroh, ssh: Some(Arc::new(ssh)), qad_port: Some(7842), ..Roads::default() };
    let memory = Arc::new(AtomicU64::new(0));
    let read = memory.clone();
    let meter = Arc::new(move || Some(read.load(Ordering::SeqCst)));
    let budget = Budget::with_meter(Limits { connections, per_address: 0, memory: Some(1000) }, meter);
    let daemon = Daemon::new(roads, budget, acceptor, events());
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    // The names of the certificate, as `podrelay serve` gives them: iroh's
    // version 3 at each of them.
    let names: Vec<String> = NAMES.iter().map(|n| n.to_string()).chain(["127.0.0.1".to_string()]).collect();
    daemon.roads().iroh.as_ref().unwrap().set_urls(pod_iroh::serve::urls_of(&names, at.port()));
    tokio::spawn(daemon.clone().serve_tls(listener));
    let root = rustls::pki_types::pem::PemObject::from_pem_slice(cert.as_bytes()).unwrap();
    Running { at, daemon, root, memory, served, cert }
}

impl Running {
    /// A client configuration of TLS that trusts the daemon's certificate.
    pub fn client_config(&self) -> rustls::ClientConfig {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(self.root.clone()).unwrap();
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth()
    }

    /// A TLS connection to the daemon with the server name `name`.
    pub async fn connect(&self, name: &str) -> TlsStream<TcpStream> {
        let tcp = TcpStream::connect(self.at).await.unwrap();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(self.client_config()));
        let name = ServerName::try_from(name.to_string()).unwrap();
        tokio::time::timeout(LIMIT, connector.connect(name, tcp)).await.unwrap().expect("a TLS handshake")
    }

    /// The whole answer of `request` on a connection of the name `name`.
    pub async fn ask_bytes(&self, name: &str, request: &str) -> Vec<u8> {
        let mut tls = self.connect(name).await;
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut out = Vec::new();
        let _ = tokio::time::timeout(LIMIT, tls.read_to_end(&mut out)).await.unwrap();
        out
    }

    /// [`Running::ask_bytes`] as text.
    pub async fn ask(&self, name: &str, request: &str) -> String {
        String::from_utf8_lossy(&self.ask_bytes(name, request).await).into_owned()
    }

    /// `GET path` on a connection of the name `name`, which asks the close:
    /// a probe keeps a connection that does not.
    pub async fn get(&self, name: &str, path: &str) -> String {
        self.ask(name, &format!("GET {path} HTTP/1.1\r\nHost: {name}\r\nConnection: close\r\n\r\n")).await
    }
}

/// The head and the body of one answer of `Content-Length` on `tls`, which
/// stays open after it.
pub async fn one_answer<S: tokio::io::AsyncRead + Unpin>(tls: &mut S) -> (String, Vec<u8>) {
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\r\n\r\n") {
        let n = tokio::time::timeout(LIMIT, tls.read(&mut byte)).await.unwrap().unwrap();
        assert!(n > 0, "the end before a head: {}", String::from_utf8_lossy(&got));
        got.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&got).into_owned();
    let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(str::to_string));
    let mut body = vec![0u8; length.and_then(|l| l.trim().parse().ok()).unwrap_or(0)];
    tokio::time::timeout(LIMIT, tls.read_exact(&mut body)).await.unwrap().unwrap();
    (head, body)
}

/// An iroh client of the key of `seed` through the daemon, with `token`.
pub async fn iroh_client(running: &Running, seed: u8, token: &str) -> Result<Client, String> {
    iroh_client_at(running, "127.0.0.1", seed, token, ProtocolVersion::OLDEST).await
}

/// An iroh client that dials `host` on the daemon's port, with the versions
/// from `min` on.
pub async fn iroh_client_at(
    running: &Running,
    host: &str,
    seed: u8,
    token: &str,
    min: ProtocolVersion,
) -> Result<Client, String> {
    let url: RelayUrl = format!("https://{host}:{}", running.at.port()).parse().unwrap();
    let dns = iroh_dns::dns::DnsResolver::custom(Loopback);
    let builder = ClientBuilder::new(url, SecretKey::from_bytes(&[seed; 32]), dns).min_protocol_version(min);
    let builder = builder.tls_client_config(running.client_config()).auth_token(token);
    tokio::time::timeout(LIMIT, builder.connect()).await.unwrap().map_err(|e| format!("{e:#}"))
}

/// Send from `from` to `to` each 50 ms until `to` reads a datagram of
/// `from`: a client may not be in the registry when its handshake ends.
pub async fn reach(from: &mut Client, to: &mut Client, to_id: EndpointId, from_id: EndpointId) {
    let deadline = tokio::time::Instant::now() + LIMIT;
    loop {
        let datagram = ClientToRelayMsg::Datagrams { dst_endpoint_id: to_id, datagrams: Datagrams::from(&b"hi"[..]) };
        from.send(datagram).await.expect("the relay takes a datagram");
        if let Ok(got) = tokio::time::timeout(std::time::Duration::from_millis(50), to.next()).await {
            match got {
                Some(Ok(RelayToClientMsg::Datagrams { remote_endpoint_id, .. })) if remote_endpoint_id == from_id => {
                    return;
                }
                Some(Ok(_)) => {}
                other => panic!("the relay ended the client: {other:?}"),
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "the datagram never came through the daemon");
    }
}

/// The options of a run against `running`: each name on the loopback, the
/// certificate of the daemon alone as the trust.
pub fn options(running: &Running, tag: &str) -> pod_relay_serve::conform::Options {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-conform-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ca = dir.join("ca.pem");
    std::fs::write(&ca, &running.cert).unwrap();
    let loopback = std::net::IpAddr::from([127, 0, 0, 1]);
    let pins = NAMES.iter().chain([&TS_NAME]).map(|n| (n.to_string(), loopback)).collect();
    pod_relay_serve::conform::Options {
        resolve: Arc::new(pod_proxy::resolve::System::with_pins(pins)),
        trust: pod_tls::Trust::File(ca),
        provider: Arc::new(pod_tls::crypto::ring_classical()),
        target: None,
        stun_port: None,
        qad_port: None,
        limit: Duration::from_secs(20),
    }
}
