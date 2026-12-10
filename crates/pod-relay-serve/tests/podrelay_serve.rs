//! `podrelay serve` as a process, with the flags of podssh's role that a
//! deployment and a harness give (T-3370): `--https 127.0.0.1:0` with
//! `--port-file`, the limits of a session that `/relays.json` publishes,
//! and `--pairs`, whose pair outlives a restart of the process. SIGHUP
//! reads `--cert` and `--key` again and never ends the daemon (T-4570).

#![cfg(unix)]

use std::io::{BufRead, BufReader};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

const LIMIT: Duration = Duration::from_secs(20);
const NAME: &str = "mw-1.ssh.test";

/// A new private directory of the test.
fn dir() -> PathBuf {
    let mut random = [0u8; 8];
    pod_core::entropy::Entropy::fill(&mut pod_core::entropy::OsEntropy, &mut random).unwrap();
    let dir = std::env::temp_dir().join(format!("podrelay-serve-{:016x}", u64::from_le_bytes(random)));
    pod_core::files::private_dir(&dir).unwrap();
    dir
}

fn private(path: &Path, body: &[u8]) {
    std::fs::write(path, body).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// The files of a daemon of [`NAME`]: the chain, the key and a made-up
/// secret of the forward road. The chain in PEM, for the client.
fn files(dir: &Path) -> String {
    private(&dir.join("forward-secret"), format!("{}\n", "f".repeat(40)).as_bytes());
    pair(dir)
}

/// A new chain and key of [`NAME`] in place of the files of before. The
/// chain in PEM.
fn pair(dir: &Path) -> String {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
    let cert = rcgen::CertificateParams::new(vec![NAME.to_string()]).unwrap().self_signed(&key).unwrap();
    std::fs::write(dir.join("chain.pem"), cert.pem()).unwrap();
    private(&dir.join("key.pem"), key.serialize_pem().as_bytes());
    cert.pem()
}

fn der(chain: &str) -> CertificateDer<'static> {
    rustls::pki_types::pem::PemObject::from_pem_slice(chain.as_bytes()).unwrap()
}

/// The daemon, and each line of its error output.
struct Daemon {
    child: Child,
    lines: Arc<Mutex<Vec<String>>>,
    port: u16,
}

impl Daemon {
    fn start(dir: &Path) -> Daemon {
        let port_file = dir.join("port");
        let _ = std::fs::remove_file(&port_file);
        let at = |name: &str| dir.join(name).display().to_string();
        let mut command = Command::new(env!("CARGO_BIN_EXE_podrelay"));
        command.args(["serve", "--name", NAME, "--https", "127.0.0.1:0", "--http", "off", "--stun", "off"]);
        command.args(["--qad", "off", "--no-cover", "--idle", "5", "--max-session-mib", "unlimited"]);
        command.args(["--cert", &at("chain.pem"), "--key", &at("key.pem")]);
        command.args(["--forward-secret", &at("forward-secret"), "--pairs", &at("pairs.json")]);
        command.args(["--port-file", &at("port")]);
        // No proxy of the host: the test reaches nothing through one.
        for name in ["https_proxy", "HTTPS_PROXY", "all_proxy", "ALL_PROXY", "no_proxy", "NO_PROXY"] {
            command.env_remove(name);
        }
        let mut child = command.stdout(Stdio::null()).stderr(Stdio::piped()).spawn().expect("podrelay");
        let lines: Arc<Mutex<Vec<String>>> = Arc::default();
        let (said, stderr) = (lines.clone(), child.stderr.take().unwrap());
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                said.lock().unwrap().push(line);
            }
        });
        let started = Instant::now();
        let port = loop {
            if let Some(port) = std::fs::read_to_string(&port_file).ok().and_then(|t| t.trim().parse().ok()) {
                break port;
            }
            let ended = child.try_wait().unwrap();
            if ended.is_some() || started.elapsed() > LIMIT {
                let _ = child.kill();
                panic!("podrelay did not listen ({ended:?}): {:?}", lines.lock().unwrap());
            }
            std::thread::sleep(Duration::from_millis(20));
        };
        Daemon { child, lines, port }
    }

    /// Wait until a line of the daemon holds `words`; it panics at the
    /// limit with each line.
    fn said(&self, words: &str) {
        let started = Instant::now();
        while !self.lines.lock().unwrap().iter().any(|l| l.contains(words)) {
            assert!(started.elapsed() < LIMIT, "no line holds {words:?}: {:?}", self.lines.lock().unwrap());
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A TLS connection to [`NAME`] that trusts each chain of `chains`.
    async fn connect(&self, chains: &[&str]) -> TlsStream<TcpStream> {
        let mut roots = rustls::RootCertStore::empty();
        for chain in chains {
            roots.add(der(chain)).unwrap();
        }
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        let tcp = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let connector = tokio_rustls::TlsConnector::from(Arc::new(config));
        let name = ServerName::try_from(NAME.to_string()).unwrap();
        tokio::time::timeout(LIMIT, connector.connect(name, tcp)).await.unwrap().expect("TLS")
    }

    /// The whole answer of `request` over TLS to [`NAME`].
    async fn ask(&self, chain: &str, request: &str) -> String {
        answer(self.connect(&[chain]).await, request).await
    }

    /// The leaf that a new handshake gets, where the client trusts each
    /// chain of `chains`.
    async fn leaf(&self, chains: &[&str]) -> CertificateDer<'static> {
        let tls = self.connect(chains).await;
        tls.get_ref().1.peer_certificates().and_then(|c| c.first()).expect("a leaf").clone().into_owned()
    }

    /// Send SIGHUP to the daemon.
    fn hangup(&self) {
        let pid = self.child.id().to_string();
        assert!(Command::new("kill").args(["-HUP", &pid]).status().unwrap().success());
    }

    /// Whether the process still runs.
    fn runs(&mut self) -> bool {
        self.child.try_wait().unwrap().is_none()
    }
}

/// The whole answer of `request` on `tls`.
async fn answer(mut tls: TlsStream<TcpStream>, request: &str) -> String {
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(LIMIT, tls.read_to_end(&mut out)).await.unwrap();
    String::from_utf8_lossy(&out).into_owned()
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_flags_of_podssh_s_role_give_the_port_the_limits_and_pairs_that_outlive_a_restart() {
    let dir = dir();
    let chain = files(&dir);
    let first = Daemon::start(&dir);
    first.said("pairs.json (0 now)");
    // The line of the start names the bound port, not the 0 of the flag.
    first.said(&format!("serving {NAME} on 127.0.0.1:{}", first.port));
    first.said("the limits of a session --idle 5, --max-session-mib unlimited");
    let close = format!("Host: {NAME}\r\nConnection: close\r\n");
    let doc = first.ask(&chain, &format!("GET /relays.json HTTP/1.1\r\n{close}\r\n")).await;
    assert!(doc.starts_with("HTTP/1.1 200"), "{doc}");
    for field in ["\"idle_timeout_ms\":5000", "\"max_session_bytes\":18446744073709551615"] {
        assert!(doc.replace(' ', "").contains(field), "{field}: {doc}");
    }
    let made = first.ask(&chain, &format!("POST /v1/pair HTTP/1.1\r\n{close}Content-Length: 2\r\n\r\n{{}}")).await;
    assert!(made.starts_with("HTTP/1.1 200"), "{made}");
    let body = made.split("\r\n\r\n").nth(1).unwrap_or_default();
    let pair: serde_json::Value = serde_json::from_str(body).expect("a JSON pair");
    let name = pair["name"].as_str().expect("the name of the pair").to_string();
    drop(first);
    let kept = std::fs::read_to_string(dir.join("pairs.json")).unwrap();
    assert!(kept.contains(&name), "{kept}");
    let mode = std::fs::metadata(dir.join("pairs.json")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let again = Daemon::start(&dir);
    again.said("pairs.json (1 now)");
    drop(again);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A new pair in the files and a SIGHUP: a new handshake gets the new leaf,
/// and a connection of the old pair, opened before the read, still works.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_sighup_gives_the_new_certificate_to_new_handshakes_and_keeps_open_connections() {
    let dir = dir();
    let first = files(&dir);
    let mut daemon = Daemon::start(&dir);
    assert_eq!(daemon.leaf(&[&first]).await, der(&first));
    let open = daemon.connect(&[&first]).await;
    let second = pair(&dir);
    daemon.hangup();
    daemon.said("SIGHUP: read");
    assert_eq!(daemon.leaf(&[&first, &second]).await, der(&second));
    let health = answer(open, &format!("GET /health HTTP/1.1\r\nHost: {NAME}\r\nConnection: close\r\n\r\n")).await;
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");
    assert!(daemon.runs());
    drop(daemon);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A chain that does not load keeps the pair of before, one line says so,
/// and no SIGHUP ends the daemon, with no --quota and no --usage.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_pair_at_sighup_keeps_the_old_one_and_no_sighup_ends_the_daemon() {
    let dir = dir();
    let first = files(&dir);
    let mut daemon = Daemon::start(&dir);
    std::fs::write(dir.join("chain.pem"), "not a certificate").unwrap();
    for _ in 0..3 {
        daemon.hangup();
    }
    daemon.said("stays");
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert!(daemon.runs(), "SIGHUP ended the daemon: {:?}", daemon.lines.lock().unwrap());
    assert_eq!(daemon.leaf(&[&first]).await, der(&first));
    drop(daemon);
    let _ = std::fs::remove_dir_all(&dir);
}
