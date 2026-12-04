//! The hybrid group X25519MLKEM768 of the pure provider (feature `pure`) in
//! a handshake: with itself, with a server and a client of ring that do not
//! know it, through a HelloRetryRequest, and with Go's crypto/tls (Go 1.24
//! or later) where this host has it. The size of the first hello is
//! measured. Each server is rustls's or Go's, on loopback; the
//! configuration of each client is the crate's own.
#![cfg(feature = "pure")]

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_tls::TlsRoots;
use pod_tls::crypto::hybrid::{CLIENT_SHARE_LEN, X25519MLKEM768};
use pod_tls::crypto::hybrid_first;
use pod_tls::groups::Kept;
use rustls::crypto::CryptoProvider;
use rustls::{HandshakeKind, NamedGroup, RootCertStore};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

#[allow(dead_code)]
mod cert {
    include!("common/cert_for_test.rs");

    pub mod pem {
        include!("common/cert_pem.rs");
    }
}

#[path = "common/scratch.rs"]
mod scratch;

#[path = "common/go_tls.rs"]
mod go_tls;

const NAME: &str = "hybrid.pod-tls.test";
const LIMIT: Duration = Duration::from_secs(10);

/// What a side saw at the end of its handshake.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    group: Option<NamedGroup>,
    kind: Option<HandshakeKind>,
}

fn seen(state: &rustls::CommonState) -> Seen {
    Seen { group: state.negotiated_key_exchange_group().map(|g| g.name()), kind: state.handshake_kind() }
}

/// A server on `provider` for one connection, with a byte after its
/// handshake: what it saw.
async fn server(provider: CryptoProvider) -> (SocketAddr, RootCertStore, JoinHandle<Option<Seen>>) {
    let (acceptor, roots) = cert::server::server_on(NAME, provider).expect("a server");
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("an address");
    let task = tokio::spawn(async move {
        let (stream, _) = listener.accept().await.ok()?;
        let mut tls = acceptor.accept(stream).await.ok()?;
        let seen = seen(tls.get_ref().1);
        let _ = tls.write_all(b"x").await;
        let _ = tls.flush().await;
        let mut rest = Vec::new();
        let _ = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), tls.read_to_end(&mut rest)).await;
        Some(seen)
    });
    (addr, roots, task)
}

/// One connection of the crate's configuration on `provider`: what the
/// client saw, and then what the server saw.
async fn connect(provider: CryptoProvider, server_side: CryptoProvider) -> (Seen, Option<Seen>) {
    connect_with(provider, server_side, Arc::new(Kept::new())).await
}

/// [`connect`] with the groups `kept`.
async fn connect_with(provider: CryptoProvider, server_side: CryptoProvider, kept: Arc<Kept>) -> (Seen, Option<Seen>) {
    let (addr, roots, served) = server(server_side).await;
    let roots = TlsRoots { count: roots.len(), roots, source: "the test's root".into() };
    let config = pod_tls::client_config(&roots, Arc::new(provider), kept).expect("a configuration");
    let tcp = TcpStream::connect(addr).await.expect("connect");
    let name = rustls_pki_types::ServerName::try_from(NAME.to_string()).expect("a name");
    let connector = tokio_rustls::TlsConnector::from(config);
    let mut tls = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), connector.connect(name, tcp))
        .await
        .expect("in time")
        .expect("TLS");
    let mut byte = [0u8; 1];
    tls.read_exact(&mut byte).await.expect("the byte");
    let client = seen(tls.get_ref().1);
    let _ = tls.shutdown().await;
    let server = tokio::time::timeout(pod_testkit::host::scaled(LIMIT), served).await.expect("in time").expect("join");
    (client, server)
}

fn pure() -> CryptoProvider {
    pod_tls::crypto::provider()
}

fn ring() -> CryptoProvider {
    rustls::crypto::ring::default_provider()
}

fn full(group: NamedGroup) -> Seen {
    Seen { group: Some(group), kind: Some(HandshakeKind::Full) }
}

#[tokio::test]
async fn a_pure_client_and_a_pure_server_take_the_hybrid_group() {
    pod_testkit::need_loopback!();
    let (client, server) = connect(pure(), pure()).await;
    assert_eq!(client, full(NamedGroup::X25519MLKEM768));
    assert_eq!(server, Some(full(NamedGroup::X25519MLKEM768)));
}

/// The X25519 share of the same hello: no retry.
#[tokio::test]
async fn a_server_that_does_not_know_the_hybrid_group_takes_x25519_with_no_retry() {
    pod_testkit::need_loopback!();
    let (client, server) = connect(pure(), ring()).await;
    assert_eq!(client, full(NamedGroup::X25519));
    assert_eq!(server, Some(full(NamedGroup::X25519)));
}

#[tokio::test]
async fn a_client_that_does_not_know_the_hybrid_group_gets_x25519_from_a_hybrid_server() {
    pod_testkit::need_loopback!();
    let (client, server) = connect(ring(), pure()).await;
    assert_eq!(client, full(NamedGroup::X25519));
    assert_eq!(server, Some(full(NamedGroup::X25519)));
}

/// A server that takes the hybrid group alone answers a first share of
/// X25519 with a HelloRetryRequest, and the second hello holds a new hybrid
/// share.
#[tokio::test]
async fn a_hybrid_server_asks_for_the_hybrid_group_by_a_retry() {
    pod_testkit::need_loopback!();
    let mut client = pure();
    client.kx_groups = vec![pod_tls::crypto::kx::X25519, X25519MLKEM768];
    let mut server_side = pure();
    server_side.kx_groups = vec![X25519MLKEM768];
    let (client, server) = connect(client, server_side).await;
    let retried =
        Seen { group: Some(NamedGroup::X25519MLKEM768), kind: Some(HandshakeKind::FullWithHelloRetryRequest) };
    assert_eq!(client, retried);
    assert_eq!(server, Some(retried));
}

/// A provider of ring through `hybrid_first` takes the hybrid group with
/// the pure provider, as a client and as a server; the groups of the
/// context name the connection "hybrid".
#[tokio::test]
async fn hybrid_first_gives_a_ring_provider_the_hybrid_group() {
    pod_testkit::need_loopback!();
    let kept = Arc::new(Kept::new());
    let (client, server) = connect_with(hybrid_first(ring()), pure(), kept.clone()).await;
    assert_eq!(client, full(NamedGroup::X25519MLKEM768));
    assert_eq!(server, Some(full(NamedGroup::X25519MLKEM768)));
    let taken = kept.taken(NAME).expect("the group of this run");
    assert_eq!(taken.to_string(), "X25519MLKEM768 (hybrid)");
    let (client, server) = connect(pure(), hybrid_first(ring())).await;
    assert_eq!(client, full(NamedGroup::X25519MLKEM768));
    assert_eq!(server, Some(full(NamedGroup::X25519MLKEM768)));
}

/// The first hello of the pure provider holds the hybrid share (1216
/// bytes) and the X25519 share (32 bytes): about 1.5 KB in all (1458 bytes
/// with no ALPN), one TCP segment of an MTU of 1500 bytes.
#[test]
fn the_first_hello_holds_the_hybrid_share_and_the_x25519_share() {
    let roots = pod_tls::roots_from_compiled_set();
    let config = pod_tls::client_config(&roots, Arc::new(pure()), Arc::new(Kept::new())).expect("a configuration");
    let name = rustls_pki_types::ServerName::try_from("example.com".to_string()).expect("a name");
    let mut client = rustls::ClientConnection::new(config, name).expect("a client");
    let mut hello = Vec::new();
    while client.wants_write() {
        client.write_tls(&mut hello).expect("the hello");
    }
    let share = |group: NamedGroup, len: usize| {
        let mut entry = u16::from(group).to_be_bytes().to_vec();
        entry.extend_from_slice(&u16::try_from(len).expect("a length").to_be_bytes());
        hello.windows(entry.len()).filter(|w| *w == entry.as_slice()).count()
    };
    assert_eq!(share(NamedGroup::X25519MLKEM768, CLIENT_SHARE_LEN), 1, "one hybrid share");
    assert_eq!(share(NamedGroup::X25519, 32), 1, "one X25519 share");
    eprintln!("the first hello is {} bytes", hello.len());
    assert!((1300..3000).contains(&hello.len()), "{} bytes", hello.len());
}

/// Go's crypto/tls as the server, with the hybrid group alone: it takes
/// the hybrid share of the first hello.
#[tokio::test]
async fn go_takes_the_hybrid_group_of_the_pure_client() {
    pod_testkit::need_loopback!();
    let Some(go) = go_tls::peer() else { return };
    let files = cert::pem::pem_files(NAME).expect("the files");
    let server = go.server(&files.leaf, &files.key).expect("a Go server");
    let roots = TlsRoots { count: files.roots.len(), roots: files.roots, source: "the test's root".into() };
    let config = pod_tls::client_config(&roots, Arc::new(pure()), Arc::new(Kept::new())).expect("a configuration");
    let tcp = TcpStream::connect(server.addr).await.expect("connect");
    let name = rustls_pki_types::ServerName::try_from(NAME.to_string()).expect("a name");
    let mut tls = tokio::time::timeout(LIMIT, tokio_rustls::TlsConnector::from(config).connect(name, tcp))
        .await
        .expect("in time")
        .expect("TLS with Go");
    tls.write_all(b"ping\n").await.expect("a line");
    let mut answer = [0u8; 5];
    tls.read_exact(&mut answer).await.expect("the answer");
    assert_eq!(&answer, b"PING\n");
    assert_eq!(seen(tls.get_ref().1), full(NamedGroup::X25519MLKEM768));
}

/// Go's crypto/tls as the client, with the hybrid group alone: the pure
/// server takes its share.
#[tokio::test]
async fn the_pure_server_takes_the_hybrid_group_of_go() {
    pod_testkit::need_loopback!();
    let Some(go) = go_tls::peer() else { return };
    let (addr, _, served) = server(pure()).await;
    // The same anchor as the one of the server: each is made from the name.
    let ca = cert::pem::pem_files(NAME).expect("the files").anchor;
    let said = tokio::task::spawn_blocking(move || go.client(addr, NAME, &ca)).await.expect("join");
    said.expect("TLS with Go");
    let server = tokio::time::timeout(LIMIT, served).await.expect("in time").expect("join");
    assert_eq!(server, Some(full(NamedGroup::X25519MLKEM768)));
}
