//! A covered daemon on the loopback (podssh's `cover_rig` and
//! `cover_harness`): the ssh road under the cover of a site tree of the
//! test's, with the documents on the owner's socket; its TLS is a leaf of
//! the name [`ROLE`], which a client of the test's trusts; and the requests
//! of each surface.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::Event;
use pod_cover::{Credential, Site, wire};
use pod_relay_serve::ssh::Ssh;
use pod_relay_serve::ssh::control::Control;
use pod_relay_serve::ssh::cover::{Cover, Issuer};
use pod_relay_serve::{Budget, Daemon, Limits, Roads};
use pod_tls::server::{HTTP1, Served};
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream, UnixStream};
use tokio_rustls::client::TlsStream;

pub const LIMIT: Duration = Duration::from_secs(20);
/// The name of the daemon's certificate and of its cover.
pub const ROLE: &str = "relay.cover.test";
/// The `Server` value of the cover site.
pub const SERVER: &str = "nginx/1.24.0";
/// The seed of the operator's issuer key.
pub const SEED: [u8; 32] = [0x11; 32];
const SECRET: &[u8] = b"test-cover-forward-secret-0123456789";

/// A site tree in the temporary directory, removed when the test ends.
pub struct Tree {
    dir: PathBuf,
}

impl Tree {
    pub fn new(tag: &str) -> Tree {
        let dir = std::env::temp_dir().join(format!("pod-relay-serve-cover-site-{}-{tag}", std::process::id()));
        std::fs::create_dir_all(dir.join("assets")).unwrap();
        std::fs::write(
            dir.join("index.html"),
            b"<!doctype html>\n<html><head><title>Example</title></head>\n<body><h1>Example</h1></body></html>\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("404.html"),
            b"<!doctype html>\n<html><head><title>Not here</title></head>\n<body><h1>Not here</h1></body></html>\n",
        )
        .unwrap();
        std::fs::write(dir.join("assets/style.css"), b"body { color: #222; }\n").unwrap();
        std::fs::write(dir.join("robots.txt"), b"User-agent: *\nDisallow:\n").unwrap();
        Tree { dir }
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The secret of the `forward` scope of the road.
pub fn secret() -> pod_relay_core::token::Secret {
    pod_relay_core::token::Secret::new(SECRET).unwrap()
}

/// A `forward` token that lives one hour.
pub fn token() -> String {
    let scope = pod_relay_core::token::Scope::Forward;
    pod_relay_core::token::mint(&secret(), scope, pod_relay_serve::ssh::now_ms(), 3_600_000).unwrap()
}

/// The covered daemon, where it listens, its socket and what it said.
pub struct Rig {
    pub port: u16,
    pub socket: PathBuf,
    pub ssh: Arc<Ssh>,
    pub cover: Arc<Cover>,
    pub events: Arc<Mutex<Vec<String>>>,
    root: CertificateDer<'static>,
    _control: Control,
    _tree: Option<Tree>,
}

/// The daemon with the ssh road under the cover of `tree`, its targets on
/// the loopback allowed, its documents on a socket of its own.
pub async fn start(tag: &str, tree: Tree) -> Rig {
    let site = Site::load(tree.path()).unwrap();
    launch(tag, site, Some(SERVER), Some(tree)).await
}

/// The daemon under the built-in site, as `podrelay serve` runs with no
/// cover flag: the `Server` of the site, and no tree.
pub async fn start_default(tag: &str) -> Rig {
    launch(tag, Site::neutral(), None, None).await
}

async fn launch(tag: &str, site: Site, server: Option<&str>, tree: Option<Tree>) -> Rig {
    let events = Arc::new(Mutex::new(Vec::new()));
    let said = events.clone();
    let sink = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
    let issuer = Issuer::from_signing(wire::issuer_signing_key(&SEED));
    let cover = Cover::new(site, ROLE, &[], issuer, server, None).unwrap();
    let mut road = Ssh::new(vec![secret()], sink.clone()).expect("random bytes");
    road.policy.private = true;
    road.cover = Some(cover.clone());
    let ssh = Arc::new(road);
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let cert = rcgen::CertificateParams::new(vec![ROLE.to_string()]).unwrap().self_signed(&key).unwrap();
    let root = cert.der().clone();
    let served =
        Served::new(Some(pod_tls::server::certified(cert.pem().as_bytes(), key.serialize_pem().as_bytes()).unwrap()));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let acceptor = pod_tls::server::acceptor_for(provider, served, &[HTTP1]).unwrap();
    let roads = Roads { ssh: Some(ssh.clone()), ..Roads::default() };
    let budget = Budget::new(Limits { connections: 1024, per_address: 0, memory: None });
    let daemon = Daemon::new(roads, budget, acceptor, sink);
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(daemon.clone().serve_tls(listener));
    let socket = std::env::temp_dir().join(format!("prs-cover-{tag}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let mut control = Control::bind(socket.to_str().unwrap()).unwrap();
    tokio::spawn(daemon.serve_local(control.take().expect("the socket's listener")));
    Rig { port, socket, ssh, cover, events, root, _control: control, _tree: tree }
}

impl Rig {
    /// A TLS connection to the daemon for the name `ROLE`.
    pub async fn visit(&self) -> TlsStream<TcpStream> {
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let connector = tokio_rustls::TlsConnector::from(self.client_config());
        let name = ServerName::try_from(ROLE.to_string()).unwrap();
        tokio::time::timeout(LIMIT, connector.connect(name, tcp)).await.unwrap().expect("the cover's TLS")
    }

    /// A client's TLS configuration that trusts the daemon's leaf alone,
    /// with no ALPN.
    pub fn client_config(&self) -> Arc<rustls::ClientConfig> {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(self.root.clone()).unwrap();
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        Arc::new(config)
    }

    /// `METHOD path` with the `Host` `host` and the lines of `extra` (which
    /// end the head when they hold its empty line) on a new connection: the
    /// status, the head and the body.
    pub async fn ask(&self, host: &str, method: &str, path: &str, extra: &str) -> (u16, String, String) {
        ask_on(self.visit().await, host, method, path, extra).await
    }
}

/// The exporter of a client's connection, which a credential binds.
pub fn exporter(tls: &TlsStream<TcpStream>) -> [u8; 32] {
    tls.get_ref().1.export_keying_material([0u8; 32], wire::EXPORTER_LABEL, Some(wire::EXPORTER_CONTEXT)).unwrap()
}

/// A credential of `cover` for this connection's `exporter`, on its wire.
pub fn credential_for(cover: &Cover, exporter: &[u8; 32]) -> String {
    let now = i64::try_from(pod_relay_serve::ssh::now_ms() / 1000).unwrap();
    wire::encode_wire(&cover.issue([7; 32], now, exporter, Some(ROLE)).unwrap())
}

/// A credential of the key of `seed` for `name`, from `from` to `until`.
pub fn signed(seed: [u8; 32], name: &str, from: i64, until: i64, exporter: &[u8; 32]) -> String {
    let key = wire::issuer_signing_key(&seed);
    wire::encode_wire(&Credential::issue(&key, name, name, from, until, [7; 32], Some(exporter)).unwrap())
}

/// One request on `tls`, which asks the close: the status, the head and
/// the body.
pub async fn ask_on<S>(mut tls: S, host: &str, method: &str, path: &str, extra: &str) -> (u16, String, String)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let end = if extra.contains("\r\n\r\n") { "" } else { "\r\n" };
    let request = format!("{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n{extra}{end}");
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(LIMIT, tls.read_to_end(&mut answer)).await;
    split(&answer)
}

/// An upgrade of `path` on `tls` with `token` and the credential `credential`:
/// the status and the head.
pub async fn upgrade_on(
    mut tls: TlsStream<TcpStream>,
    token: &str,
    credential: Option<&str>,
    path: &str,
) -> (u16, String) {
    let carried = credential.map(|c| format!("X-Cover-Credential: {c}\r\n")).unwrap_or_default();
    let request = format!(
        "GET {path} HTTP/1.1\r\nHost: {ROLE}\r\nX-Relay-Token: {token}\r\n{carried}Upgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\r\n\r\n") {
        match tokio::time::timeout(LIMIT, tls.read(&mut byte)).await {
            Ok(Ok(1)) => got.push(byte[0]),
            _ => break,
        }
    }
    let (status, head, _) = split(&got);
    (status, head)
}

/// The status, the head and the body of an answer.
pub fn split(answer: &[u8]) -> (u16, String, String) {
    let text = String::from_utf8_lossy(answer).into_owned();
    let (head, body) = text.split_once("\r\n\r\n").unwrap_or((text.as_str(), ""));
    let status = head.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
    (status, head.to_string(), body.to_string())
}

/// One request on the owner's socket: the status and the body.
pub async fn local(socket: &Path, method: &str, path: &str, body: &str) -> (u16, String) {
    let mut stream = UnixStream::connect(socket).await.expect("the owner's socket");
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: local\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(LIMIT, stream.read_to_end(&mut answer)).await;
    let (status, _, body) = split(&answer);
    (status, body)
}

/// The value of `name` in `head`, if it is there.
pub fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|line| {
        let (given, value) = line.split_once(':')?;
        given.eq_ignore_ascii_case(name).then(|| value.trim().to_string())
    })
}

/// A target on the loopback that greets with OpenSSH's line, for a tunnel.
pub async fn target() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(b"SSH-2.0-OpenSSH_9.6\r\n").await;
                let mut sink = [0u8; 1024];
                while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
            });
        }
    });
    port
}
