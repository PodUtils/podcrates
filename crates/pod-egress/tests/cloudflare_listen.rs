//! The local listener of the Access client against the stand-in of the
//! edge and the origin of a TCP application behind Cloudflare Access
//! (`pod_egress::standin::access`), over plain TCP on the loopback: each
//! local connection is its own session with the service token of the
//! files; a refusal of Access ends the listener with exit code 77; a file
//! that cannot be used is exit code 78; a far end that does not answer
//! closes one connection and the listener goes on.
#![cfg(all(feature = "cloudflare", feature = "plain-ws", feature = "standin"))]

use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::Class;
use pod_egress::AtEnd;
use pod_egress::cloudflare::{self, Access, Tunnel};
use pod_egress::standin::{self, BANNER, access};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const TIMEOUT: Duration = Duration::from_secs(5);
const AGENT: &str = "podssh/0.0.0-test";
/// The loopback road takes a host of the loopback alone.
const HOST: &str = "127.0.0.1";
const ID: &str = "made-up-client-id.access";
const SECRET: &str = "made-up-client-secret-of-this-test";

fn policy(login: bool) -> access::Policy {
    let (client_id, client_secret) = (ID.to_string(), SECRET.to_string());
    match login {
        true => access::Policy::LoginPage { client_id, client_secret },
        false => access::Policy::ServiceToken { client_id, client_secret },
    }
}

/// A new private directory for the files of one test.
fn dir() -> PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-egress-access-").expect("a directory")
}

/// The file `name` in `dir` with `body`, private to the user.
fn file(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    assert!(pod_core::files::create_private(&path, body.as_bytes()).expect("a file"), "{name} is there");
    path
}

/// The service token of two files, each with a line end, as an editor
/// writes it.
fn token(dir: &Path, secret: &str) -> Access {
    let id = file(dir, "id", &format!("{ID}\n"));
    let secret = file(dir, "secret", &format!("  {secret}\r\n"));
    Access::service_token_files(&id, &secret).expect("the service token")
}

/// A listener on the loopback that serves `tunnel`, and its port.
async fn listen(tunnel: Tunnel) -> (u16, tokio::task::JoinHandle<pod_core::Failure>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("an address").port();
    (port, tokio::spawn(cloudflare::serve(listener, tunnel)))
}

/// Each of two local connections at the same time reaches the target on
/// its own session, both ways, with the service token of the files in
/// each upgrade.
#[tokio::test]
async fn each_local_connection_is_a_session_with_the_service_token_of_the_files() {
    pod_testkit::need_loopback!();
    let target = standin::echo().await.expect("a target");
    let edge = access::start(policy(false), target.port).await.expect("an edge");
    let dir = dir();
    let tunnel = Tunnel::loopback(HOST, edge.port, token(&dir, SECRET), AGENT, AtEnd::Now).expect("a tunnel");
    let (port, served) = listen(tunnel).await;

    let mut clients = Vec::new();
    for i in 0..2u8 {
        clients.push(tokio::spawn(async move {
            let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.expect("a local connection");
            let mut banner = vec![0u8; BANNER.len()];
            tokio::time::timeout(TIMEOUT, tcp.read_exact(&mut banner)).await.expect("in time").expect("a banner");
            assert_eq!(banner, BANNER);
            let data: Vec<u8> = (0..100_000u32).map(|n| (n % 251) as u8 ^ i).collect();
            tcp.write_all(&data).await.expect("a send");
            let mut back = vec![0u8; data.len()];
            tokio::time::timeout(TIMEOUT, tcp.read_exact(&mut back)).await.expect("in time").expect("the echo");
            assert!(back == data, "other bytes came back");
        }));
    }
    for client in clients {
        client.await.expect("a client");
    }
    let seen = edge.seen.lock().unwrap();
    assert_eq!(seen.requests.len(), 2, "{:?}", seen.requests);
    assert!(seen.requests.iter().all(|r| r.admitted && r.host == HOST && r.path == "/"), "{:?}", seen.requests);
    assert!(!served.is_finished(), "the listener ended");
    served.abort();
    let _ = std::fs::remove_dir_all(dir);
}

/// A service token that the policy does not allow ends the listener with
/// exit code 77, by a 403 or by a redirect to the login page; the local
/// connection closes, and the words hold no credential.
#[tokio::test]
async fn a_refusal_of_access_ends_the_listener_with_exit_code_77() {
    pod_testkit::need_loopback!();
    let target = standin::echo().await.expect("a target");
    for login in [false, true] {
        let edge = access::start(policy(login), target.port).await.expect("an edge");
        let dir = dir();
        let tunnel = Tunnel::loopback(HOST, edge.port, token(&dir, "not-the-secret"), AGENT, AtEnd::Now).unwrap();
        let (port, served) = listen(tunnel).await;
        let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.expect("a local connection");
        let mut rest = Vec::new();
        let read = tokio::time::timeout(TIMEOUT, tcp.read_to_end(&mut rest)).await.expect("the close in time");
        assert!(read.is_err() || rest.is_empty(), "bytes came: {rest:?}");
        let failure = tokio::time::timeout(TIMEOUT, served).await.expect("the end in time").expect("the listener");
        assert_eq!((failure.class, failure.class.exit_code()), (Class::Refused, 77), "{}", failure.chain());
        let words = failure.chain();
        assert!(words.contains("Cloudflare Access") && !words.contains("not-the-secret") && !words.contains(ID));
        assert!(!words.contains("kid="), "{words}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// A far end that does not answer closes the one local connection; the
/// listener takes the next.
#[tokio::test]
async fn a_far_end_that_does_not_answer_closes_one_connection_only() {
    pod_testkit::need_loopback!();
    let closed = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let dead = closed.local_addr().expect("an address").port();
    drop(closed);
    let mut tunnel = Tunnel::loopback(HOST, dead, Access::default(), AGENT, AtEnd::Now).expect("a tunnel");
    tunnel.timeout = Duration::from_secs(2);
    let (port, served) = listen(tunnel).await;
    for _ in 0..2 {
        let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.expect("a local connection");
        let mut rest = Vec::new();
        let read = tokio::time::timeout(TIMEOUT, tcp.read_to_end(&mut rest)).await.expect("the close in time");
        assert!(read.is_err() || rest.is_empty());
    }
    assert!(!served.is_finished(), "the listener ended on a failure that can pass");
    served.abort();
}

/// A file of the service token that cannot be used is exit code 78, and the
/// words name the file, never its contents.
#[test]
fn a_service_token_file_that_cannot_be_used_is_exit_code_78() {
    let dir = dir();
    let id = file(&dir, "id", ID);
    let missing = dir.join("missing");
    let f = Access::service_token_files(&id, &missing).expect_err("no file");
    assert_eq!((f.class, f.class.exit_code()), (Class::Config, 78));
    assert!(f.text().contains("client secret") && f.text().contains("missing"), "{}", f.text());

    let empty = file(&dir, "empty", " \n");
    assert_eq!(Access::service_token_files(&id, &empty).expect_err("empty").class.exit_code(), 78);
    let two = file(&dir, "two", "made-up-one\nmade-up-two\n");
    let f = Access::service_token_files(&id, &two).expect_err("two values");
    assert_eq!(f.class.exit_code(), 78);
    assert!(!f.text().contains("made-up-one"), "{}", f.text());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let open = file(&dir, "open", SECRET);
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
        let f = Access::service_token_files(&id, &open).expect_err("a file open to others");
        assert_eq!(f.class.exit_code(), 78);
        assert!(!f.text().contains(SECRET), "{}", f.text());
    }
    let _ = std::fs::remove_dir_all(dir);
}
