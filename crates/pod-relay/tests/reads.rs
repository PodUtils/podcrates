//! The reads of a relay's `/relays.json` that no caller asked for
//! ([`pod_relay::settings::Reads`], T-4575), counted at a relay of TLS on the
//! loopback: for a named list and for the default one, with a token from the
//! cache and with a new one, on each road, after the close of a byte cap, and
//! for a relay member of a net.

mod cert {
    #![allow(dead_code)]
    include!("../../pod-tls/tests/common/cert_for_test.rs");
}

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_identity::{Identity, KeyName};
use pod_proxy::http::request::read_request;
use pod_relay::cache::Cache;
use pod_relay::failover::Mode;
use pod_relay::pool::members::Member;
use pod_relay::relay::{Relay, RelayList, default_relay_host, forward_path};
use pod_relay::settings::Reads;
use pod_relay::split_http::{OpenedStream, open_stream};
use pod_relay::{Context, Request, Settings, health};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::TlsAcceptor;

const NAMED: &str = "relay.reads.test";
const LIMIT: Duration = Duration::from_secs(20);
const READ: &str = "GET /relays.json";

/// How a case uses the relay.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    WebSocket,
    Split,
    /// The relay closes the session with `1009 session byte cap`.
    Capped,
    /// The settings name the relay as a member of a net too.
    Member,
}

/// A case: its use, the default list or a named one, a token from the cache
/// or a new one, and the reads for `Always`, `AfterMint` and `Never`.
type Case = (Use, bool, bool, [usize; 3]);

const CASES: [Case; 9] = [
    (Use::WebSocket, false, false, [1, 0, 0]),
    (Use::WebSocket, false, true, [0, 0, 0]),
    (Use::WebSocket, true, false, [1, 1, 0]),
    (Use::WebSocket, true, true, [1, 0, 0]),
    (Use::Split, false, true, [1, 0, 0]),
    (Use::Split, true, false, [1, 0, 0]),
    (Use::Capped, false, true, [1, 0, 0]),
    (Use::Capped, true, false, [2, 1, 0]),
    (Use::Member, true, true, [2, 1, 0]),
];

/// The first line of each request that the relay got, with no query and no id.
type Seen = Arc<Mutex<Vec<String>>>;

fn now_ms() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis()
}

/// A relay of `name` on the loopback: its port and the root of its
/// certificate.
async fn relay(name: &str, capped: bool, seen: Seen, dir: &std::path::Path) -> (u16, PathBuf) {
    let (acceptor, _) = cert::server_for(name).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let root = dir.join("root.pem");
    let der = cert::encoding::self_signed_inner(&cert::encoding::anchor_name(name), true).der;
    std::fs::write(&root, cert::encoding::pem(&der)).unwrap();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(serve(tcp, acceptor.clone(), capped, seen.clone()));
        }
    });
    (port, root)
}

async fn serve(tcp: TcpStream, acceptor: TlsAcceptor, capped: bool, seen: Seen) {
    let Ok(mut tls) = acceptor.accept(tcp).await else { return };
    let mut rest = Vec::new();
    while let Ok((head, mut body)) = read_request(&mut tls, std::mem::take(&mut rest)).await {
        let length = head.header("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
        let more = usize::saturating_sub(length, body.len());
        if (&mut tls).take(more as u64).read_to_end(&mut body).await.is_err() {
            return;
        }
        let path = head.target.split('?').next().unwrap_or_default();
        let shown = if path.starts_with("/s/") { "/s/" } else { path };
        seen.lock().unwrap().push(format!("{} {shown}", head.method));
        let (status, answer) = match (head.method.as_str(), shown) {
            ("POST", "/v1/mint") => {
                let token = format!("testonly{}", "ab".repeat(24));
                (200, format!(r#"{{"token":"{token}","expires":{}}}"#, now_ms() + 72 * 3_600_000))
            }
            ("GET", "/relays.json") => (200, r#"{"pool":[{"host":"mw-1.ssh.relay.ajam.dev"}]}"#.to_string()),
            ("POST" | "DELETE", "/s/") => (200, String::new()),
            // The long poll of a session: nothing comes.
            ("GET", "/s/") => return drop(tls.read(&mut [0u8; 1]).await),
            ("GET", path) if path.starts_with("/connect/") => {
                let key = head.header("sec-websocket-key").expect("a key");
                tls.write_all(&pod_ws::server::switching(key)).await.unwrap();
                let session = pod_ws::server::session(tls, Vec::new(), None);
                if capped {
                    session.send_close(1009, "session byte cap").await.unwrap();
                }
                while session.read_frame().await.is_ok() {}
                return;
            }
            _ => (404, String::new()),
        };
        let head = format!("HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\n\r\n{answer}", answer.len());
        if tls.write_all(head.as_bytes()).await.is_err() || shown != "/s/" {
            let _ = tls.shutdown().await;
            return;
        }
    }
}

/// A context that finds the relay on the loopback, with a cache in `dir`.
fn context(host: &str, dir: &std::path::Path, settings: Settings) -> Context {
    let pins = vec![(host.to_string(), "127.0.0.1".parse().unwrap())];
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(pins));
    let direct = pod_proxy::Settings::new("pod-relay", pod_proxy::ProxyChoice::Direct);
    let dialer = Arc::new(pod_proxy::Dialer::new(direct, resolve));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let words = pod_tls::Settings::new(pod_tls::Words::new("pod-relay"));
    let way = pod_ws::Way::new(Arc::new(pod_tls::Context::new(provider, words)), dialer, "pod-relay/test");
    Context::new(way, Cache::in_dirs(vec![dir.to_path_buf()])).with_settings(settings)
}

async fn open(ctx: &Context, relay: &Relay, explicit: bool, trust: &Trust) -> OpenedStream {
    let relays = RelayList { hosts: vec![relay.clone()], explicit };
    let path = forward_path("target.example", 22).unwrap();
    let target = "target.example:22";
    let req = Request { ctx, relays: &relays, path: &path, trust, target, rounds: 1, failover: Mode::default() };
    let opened = tokio::time::timeout(LIMIT, open_stream(&req, &mut |_| {})).await.expect("in time");
    opened.unwrap_or_else(|failure| panic!("{:?}", failure.lines("the target")))
}

/// The requests that a relay gets in the case of `used`, with `reads`.
async fn requests(used: Use, default: bool, cached: bool, reads: Reads, expected: usize) -> Vec<String> {
    let dir = std::env::temp_dir()
        .join(format!("pod-relay-reads-{used:?}-{default}-{cached}-{reads:?}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    pod_relay::cache::private_dir(&dir).unwrap();
    let host = if default { default_relay_host() } else { NAMED };
    let seen = Seen::default();
    let (port, root) = relay(host, used == Use::Capped, seen.clone(), &dir).await;
    let (at, trust) = (Relay { host: host.into(), port }, Trust::File(root));
    if cached {
        // A run before this one, which leaves its token and nothing else.
        let before = context(host, &dir, Settings { reads: Reads::Never, ..Settings::default() });
        drop(open(&before, &at, !default, &trust).await);
        assert_eq!(std::mem::take(&mut *seen.lock().unwrap()).len(), 2, "a mint and a session");
    }
    let key = Identity::from_seed(&[7; 32]).public().fingerprint();
    let key = KeyName::parse(&key).expect("a fingerprint");
    let member = Member { name: "m".into(), net: "n".into(), key, host: at.clone() };
    let members = if used == Use::Member { vec![member] } else { Vec::new() };
    let settings = Settings { reads, members, prefer_split: used == Use::Split, ..Settings::default() };
    let ctx = context(host, &dir, settings);
    let mut opened = open(&ctx, &at, !default, &trust).await;
    if used == Use::Capped {
        // The stream ends after the client acted on the close.
        let _ = tokio::time::timeout(LIMIT, opened.io.read_to_end(&mut Vec::new())).await.expect("the end");
    }
    let count = || seen.lock().unwrap().iter().filter(|line| *line == READ).count();
    let read = async {
        while count() < expected {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    let _ = tokio::time::timeout(LIMIT, read).await;
    // A read that began before this request gets to the relay before it: the
    // two take the same steps, and this thread runs both.
    let _ = health::fetch(&ctx, &at, &trust, LIMIT).await;
    let seen = std::mem::take(&mut *seen.lock().unwrap());
    assert_eq!(seen.last().map(String::as_str), Some("GET /health"), "{seen:?}");
    let _ = std::fs::remove_dir_all(&dir);
    seen
}

#[tokio::test]
async fn each_setting_reads_as_often_as_it_says() {
    pod_testkit::need_loopback!();
    assert_eq!(Settings::default().reads, Reads::Always);
    for (used, default, cached, expected) in CASES {
        for (reads, expected) in [Reads::Always, Reads::AfterMint, Reads::Never].into_iter().zip(expected) {
            let of = format!("{used:?}, default list {default}, token of the cache {cached}, {reads:?}");
            let seen = requests(used, default, cached, reads, expected).await;
            assert_eq!(seen.iter().filter(|line| *line == READ).count(), expected, "{of}: {seen:?}");
            // Nothing but the mint, the session and the request of this test.
            let mut others: Vec<&str> = seen.iter().map(String::as_str).filter(|line| *line != READ).collect();
            others.retain(|line| *line != "GET /s/");
            let session = if used == Use::Split { "POST /s/" } else { "GET /connect/target.example/22" };
            let mint = if cached { None } else { Some("POST /v1/mint") };
            let want: Vec<&str> = mint.into_iter().chain([session, "GET /health"]).collect();
            assert_eq!(others, want, "{of}");
        }
    }
}
