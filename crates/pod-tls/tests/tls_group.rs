//! The group that a TLS server took, kept across runs: a server that takes
//! P-256 alone answers the first offer of each provider, X25519, with a
//! HelloRetryRequest; a later run, with a configuration of its own whose
//! groups come from the file that the first run kept, offers P-256 at once,
//! and the server's side says that no retry came. The server is rustls's
//! own; each run's configuration is new, so no ticket resumes it. Each test
//! runs on each provider of the tests. A server that takes P-384 alone gets
//! the same: a HelloRetryRequest, then P-384 at once.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_tls::TlsRoots;
use pod_tls::groups::{GroupFile, HEADER, Kept};
use rustls::crypto::CryptoProvider;
use rustls::crypto::ring::kx_group::{SECP256R1, SECP384R1};
use rustls::{ClientConfig, HandshakeKind, RootCertStore};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

#[allow(dead_code)]
mod cert {
    include!("common/cert_for_test.rs");
}

#[allow(dead_code)]
mod tls {
    include!("common/tls_for_test.rs");
}

const NAME: &str = "group.pod-tls.test";
const LIMIT: Duration = Duration::from_secs(10);

/// A file of the test's memory, as the cache keeps one between runs.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<Option<String>>>);

impl GroupFile for Memory {
    fn load(&self) -> Option<String> {
        self.0.lock().unwrap().clone()
    }

    fn store(&self, text: &[u8]) {
        *self.0.lock().unwrap() = Some(String::from_utf8_lossy(text).into_owned());
    }
}

/// One run: groups of its own over `file`, and a configuration made for it.
fn run(file: &Memory, roots: &RootCertStore, provider: &Arc<CryptoProvider>) -> (Arc<ClientConfig>, Arc<Kept>) {
    let kept = Arc::new(Kept::new());
    assert!(kept.keep_in(Box::new(file.clone())));
    let roots = TlsRoots { roots: roots.clone(), source: "the test's root".into(), count: roots.len() };
    let config = pod_tls::client_config(&roots, provider.clone(), kept.clone()).expect("a configuration");
    (config, kept)
}

/// A server for [`NAME`] that takes P-256 alone, for `count` connections in
/// turn, each with a byte after its handshake: how each handshake went.
async fn server(count: usize) -> (SocketAddr, RootCertStore, JoinHandle<Vec<Option<HandshakeKind>>>) {
    server_of(count, SECP256R1).await
}

/// [`server`] that takes `group` alone.
async fn server_of(
    count: usize,
    group: &'static dyn rustls::crypto::SupportedKxGroup,
) -> (SocketAddr, RootCertStore, JoinHandle<Vec<Option<HandshakeKind>>>) {
    let (acceptor, roots) = cert::server::server_for_groups(NAME, Some(vec![group])).expect("a server");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("an address");
    let task = tokio::spawn(async move {
        let mut kinds = Vec::new();
        for _ in 0..count {
            let Ok((stream, _)) = listener.accept().await else { break };
            let Ok(mut tls) = acceptor.accept(stream).await else {
                kinds.push(None);
                continue;
            };
            kinds.push(tls.get_ref().1.handshake_kind());
            let _ = tls.write_all(b"x").await;
            let _ = tls.flush().await;
            let mut rest = Vec::new();
            let _ = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), tls.read_to_end(&mut rest)).await;
        }
        kinds
    });
    (addr, roots, task)
}

/// One connection with `config`: the handshake, the server's byte, the end.
async fn connect(addr: SocketAddr, config: Arc<ClientConfig>) {
    let tcp = TcpStream::connect(addr).await.expect("connect");
    let name = rustls_pki_types::ServerName::try_from(NAME.to_string()).expect("a name");
    let connector = tokio_rustls::TlsConnector::from(config);
    let mut tls = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), connector.connect(name, tcp))
        .await
        .expect("in time")
        .expect("TLS");
    let mut byte = [0u8; 1];
    tokio::time::timeout(pod_testkit::host::scaled(LIMIT), tls.read_exact(&mut byte))
        .await
        .expect("the byte in time")
        .expect("the byte");
    let _ = tls.shutdown().await;
}

async fn kinds(served: JoinHandle<Vec<Option<HandshakeKind>>>) -> Vec<Option<HandshakeKind>> {
    tokio::time::timeout(pod_testkit::host::scaled(LIMIT), served)
        .await
        .expect("the server in time")
        .expect("the server")
}

#[tokio::test]
async fn a_later_run_offers_the_group_that_the_server_took() {
    pod_testkit::need_loopback!();
    for (each, provider) in tls::providers() {
        let (addr, roots, served) = server(2).await;
        let file = Memory::default();
        connect(addr, run(&file, &roots, &provider).0).await;
        let kept = file.load().expect("the group is kept");
        assert!(kept.contains(&format!("{NAME} 23 ")), "{each}: {kept}");
        connect(addr, run(&file, &roots, &provider).0).await;
        assert_eq!(
            kinds(served).await,
            vec![Some(HandshakeKind::FullWithHelloRetryRequest), Some(HandshakeKind::Full)],
            "{each}: a later run that does not read the group offers X25519 again, and the server asks for P-256 again"
        );
    }
}

/// A server that takes P-384 alone (the magic-wormhole servers of Least
/// Authority): the first offer, X25519, gets a HelloRetryRequest, the retry
/// with P-384 completes, and a later run offers P-384 at once.
#[tokio::test]
async fn a_server_that_takes_p384_alone_completes_after_a_retry() {
    pod_testkit::need_loopback!();
    for (each, provider) in tls::providers() {
        let (addr, roots, served) = server_of(2, SECP384R1).await;
        let file = Memory::default();
        connect(addr, run(&file, &roots, &provider).0).await;
        let kept = file.load().expect("the group is kept");
        assert!(kept.contains(&format!("{NAME} 24 ")), "{each}: {kept}");
        connect(addr, run(&file, &roots, &provider).0).await;
        assert_eq!(
            kinds(served).await,
            vec![Some(HandshakeKind::FullWithHelloRetryRequest), Some(HandshakeKind::Full)],
            "{each}"
        );
    }
}

/// The control: runs with no file between them retry each time.
#[tokio::test]
async fn runs_with_no_file_between_them_retry_each_time() {
    pod_testkit::need_loopback!();
    for (each, provider) in tls::providers() {
        let (addr, roots, served) = server(2).await;
        connect(addr, run(&Memory::default(), &roots, &provider).0).await;
        connect(addr, run(&Memory::default(), &roots, &provider).0).await;
        assert_eq!(
            kinds(served).await,
            vec![Some(HandshakeKind::FullWithHelloRetryRequest), Some(HandshakeKind::FullWithHelloRetryRequest)],
            "{each}"
        );
    }
}

/// A file that does not read is set aside, said once, and made again: the
/// run connects as with no file.
#[tokio::test]
async fn a_file_that_does_not_read_is_set_aside() {
    pod_testkit::need_loopback!();
    for (each, provider) in tls::providers() {
        let (addr, roots, served) = server(1).await;
        let file = Memory(Arc::new(Mutex::new(Some(format!("{HEADER}\nno fields\n")))));
        let (config, kept) = run(&file, &roots, &provider);
        connect(addr, config).await;
        assert_eq!(kinds(served).await, vec![Some(HandshakeKind::FullWithHelloRetryRequest)], "{each}");
        let note = kept.take_note().expect("the note of -v");
        assert!(note.contains("set aside") && note.contains("line 2"), "{each}: {note}");
        let made = file.load().expect("the file");
        assert!(made.starts_with(&format!("{HEADER}\n")) && made.contains(NAME), "{each}: {made}");
    }
}

/// A kept X25519 hint, which a server that did not know the hybrid group
/// gave, does not put X25519 before the hybrid group: a server that now
/// takes the hybrid group alone takes the first hello with no retry. Each
/// provider with the hybrid group first: the pure one, and ring through
/// `hybrid_first`.
#[cfg(feature = "hybrid")]
#[tokio::test]
async fn the_kept_groups_give_a_hybrid_first_share_after_an_x25519_hint() {
    pod_testkit::need_loopback!();
    let mut each = vec![(
        "ring with hybrid_first",
        Arc::new(pod_tls::crypto::hybrid_first(rustls::crypto::ring::default_provider())),
    )];
    #[cfg(feature = "pure")]
    each.push(("pure", Arc::new(pod_tls::crypto::provider())));
    for (each, provider) in each {
        let (addr, roots, served) = server_of(1, pod_tls::crypto::hybrid::X25519MLKEM768).await;
        let x25519 = u16::from(rustls::NamedGroup::X25519);
        let file = Memory(Arc::new(Mutex::new(Some(format!("{HEADER}\n{NAME} {x25519} {}\n", now_ms())))));
        connect(addr, run(&file, &roots, &provider).0).await;
        assert_eq!(kinds(served).await, vec![Some(HandshakeKind::Full)], "{each}: the X25519 hint went first");
    }
}

#[cfg(feature = "hybrid")]
fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("after 1970").as_millis()
}
