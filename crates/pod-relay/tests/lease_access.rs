//! A lease in the place of the token, and the service token of Cloudflare
//! Access from files, on the forward opener (T-111; cfb's asks A-S-14 and
//! A-C-04). The stand-in relay on the loopback checks each lease before the
//! upgrade with `pod_relay::lease::Leases`, as a relay role does, and its
//! gate asks for the two headers of Access.
#![cfg(feature = "plain-ws")]

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_identity::Identity;
use pod_relay::access::{self, Given, Names};
use pod_relay::lease::{self, Leases};
use pod_relay::open::{OpenError, open_on_loopback};
use pod_relay::relay::{forward_path, select_relays};
use pod_relay::token::TokenError;
use pod_relay::{Context, Request, Settings};
use pod_ws::ConnectError;
use pod_ws::headers::Zeroizing;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod support;

const ID: &str = "made-up-id.access";
const SECRET: &str = "made-up-secret-of-the-lease-test";
const LIMIT: Duration = Duration::from_secs(20);

fn issuer() -> Identity {
    Identity::from_seed(&[0x24; 32])
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs()
}

/// What the stand-in saw of each request: its headers, names in lowercase.
type Heads = Arc<Mutex<Vec<Vec<(String, String)>>>>;

fn answer(status: u16, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// The relay on `listener`: its gate asks for the service token, then the
/// relay takes a lease of its issuer once, or refuses.
async fn relay(listener: tokio::net::TcpListener, heads: Heads, leases: Arc<Leases>) {
    while let Ok((mut tcp, _)) = listener.accept().await {
        let (heads, leases) = (heads.clone(), leases.clone());
        tokio::spawn(async move {
            let Ok((head, _)) = pod_proxy::http::request::read_request(&mut tcp, Vec::new()).await else { return };
            heads.lock().unwrap().push(head.headers.clone());
            let get = |name: &str| head.header(name).unwrap_or_default().to_string();
            let reply = if get("cf-access-client-secret") != SECRET {
                answer(302, "Found: https://team.cloudflareaccess.com/cdn-cgi/access/login/127.0.0.1")
            } else {
                let audience = "127.0.0.1";
                let take = |key: &pod_identity::PublicKey| *key == issuer().public();
                match leases.verify(&get("x-relay-lease"), audience, &head.target, take, now()) {
                    Ok(_) => pod_ws::server::switching(&get("sec-websocket-key")),
                    Err(refused) => answer(403, &format!("forward: {}", refused.name())),
                }
            };
            if tcp.write_all(&reply).await.is_ok() {
                let mut rest = [0u8; 64];
                while matches!(tcp.read(&mut rest).await, Ok(n) if n > 0) {}
            }
        });
    }
}

/// The context of a run with `lease` and the service token for `named`.
fn context(lease: &str, named: &str) -> Context {
    let names = Names::podssh();
    let id = Given { value: Some(Zeroizing::new(ID.into())), file: None };
    let secret = Given { value: Some(Zeroizing::new(SECRET.into())), file: None };
    let token = access::service_token(&names, &id, &secret, &[named.to_string()]).unwrap().unwrap();
    let way = support::way().with_headers(token.headers());
    let settings = Settings { lease: Some(lease.into()), ..Settings::default() };
    Context::new(way, pod_relay::cache::Cache::none()).with_settings(settings)
}

async fn open(ctx: &Context, port: u16, path: &str) -> Result<(), pod_relay::Failure> {
    let relays = select_relays(Some(&format!("http://127.0.0.1:{port}")), None, &[]).unwrap();
    let trust = pod_ws::Trust::Default;
    let mode = pod_relay::failover::Mode::default();
    let request = Request { ctx, relays: &relays, path, trust: &trust, target: "127.0.0.1", rounds: 1, failover: mode };
    tokio::time::timeout(LIMIT, open_on_loopback(&request, &mut |_| {})).await.expect("in time").map(|_| ())
}

/// A lease opens one session in the place of a token, with the headers of
/// Access; the same lease again is refused as spent, and its line says what
/// a lease is.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lease_opens_one_session_with_the_headers_of_access() {
    pod_testkit::need_loopback!();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let heads: Heads = Arc::default();
    tokio::spawn(relay(listener, heads.clone(), Arc::default()));
    let path = forward_path("127.0.0.1", 22).unwrap();
    let text = lease::mint(&issuer(), "127.0.0.1", &path, now(), 60, [7; 16]).unwrap();
    let ctx = context(&text, "127.0.0.1");
    open(&ctx, port, &path).await.expect("a session");
    let head = heads.lock().unwrap().last().cloned().unwrap();
    let names: Vec<&str> = head.iter().map(|(n, _)| n.as_str()).collect();
    assert!(!names.contains(&"x-relay-token"), "{names:?}");
    let at = names.iter().position(|n| *n == "x-relay-lease").expect("the lease");
    assert_eq!(names[at..at + 3], ["x-relay-lease", "cf-access-client-id", "cf-access-client-secret"]);
    let failure = open(&ctx, port, &path).await.unwrap_err();
    let OpenError::Connect { error, .. } = failure.last() else { panic!("{failure:?}") };
    assert_eq!(error, &ConnectError::Refused { status: 403, body: "forward: spent".into(), relay: false });
    let said = failure.lines("the target").join("; ");
    assert!(said.contains("a lease goes once"), "{said}");
    assert!(!said.contains(text.strip_prefix(lease::PREFIX).unwrap()), "{said}");
}

/// A lease for another relay host is not sent: no request leaves.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_lease_for_another_host_is_not_sent() {
    pod_testkit::need_loopback!();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let heads: Heads = Arc::default();
    tokio::spawn(relay(listener, heads.clone(), Arc::default()));
    let path = forward_path("127.0.0.1", 22).unwrap();
    let text = lease::mint(&issuer(), "relay.example", &path, now(), 60, [8; 16]).unwrap();
    let failure = open(&context(&text, "127.0.0.1"), port, &path).await.unwrap_err();
    assert!(matches!(failure.last(), OpenError::Token(TokenError::LeaseElsewhere { .. })), "{failure:?}");
    assert_eq!(pod_core::Failure::from(&failure).class, pod_core::Class::Usage);
    assert!(heads.lock().unwrap().is_empty(), "no request");
    let failure = open(&context("lease1.not-a-lease", "127.0.0.1"), port, &path).await.unwrap_err();
    assert!(matches!(failure.last(), OpenError::Token(TokenError::BadLease { .. })), "{failure:?}");
}

/// A host that the user did not name gets no header of Access, and the
/// gate's answer gives the class `Refused` with the names of the variables.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_host_not_named_gets_no_header_and_the_gate_names_the_variables() {
    pod_testkit::need_loopback!();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let heads: Heads = Arc::default();
    tokio::spawn(relay(listener, heads.clone(), Arc::default()));
    let path = forward_path("127.0.0.1", 22).unwrap();
    let text = lease::mint(&issuer(), "127.0.0.1", &path, now(), 60, [9; 16]).unwrap();
    let failure = open(&context(&text, "other.test"), port, &path).await.unwrap_err();
    let head = heads.lock().unwrap().last().cloned().unwrap();
    assert!(head.iter().all(|(n, _)| !n.starts_with("cf-access-")), "{head:?}");
    let OpenError::Connect { error, .. } = failure.last() else { panic!("{failure:?}") };
    let said = access::refusal(&Names::podssh(), None, "127.0.0.1", error).expect("the gate's");
    assert_eq!(said.class, pod_core::Class::Refused);
    assert!(said.text().contains("PODSSH_CF_ACCESS_CLIENT_SECRET_FILE"), "{said}");
}
