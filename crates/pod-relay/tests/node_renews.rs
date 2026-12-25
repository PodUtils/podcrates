//! A node whose relay renews no pair (`404` at `/v1/renew/NAME`): it says so
//! once, with the end of its pair, and serves on. Plain `ws://` against a
//! relay of the test on the loopback.
#![cfg(all(feature = "pair", feature = "plain-ws"))]

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::pair::{self, Pair};
use pod_relay::relay::Relay;
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, SessionId, Settings, Wire};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, mpsc};

const LIMIT: Duration = Duration::from_secs(20);
const NAME: &str = "p-0123456789abcdef0123456789abcdef";
const LIFE_MS: i64 = 72 * 3600 * 1000;

/// A handler that no session reaches.
struct Nobody;

impl Handler for Nobody {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async { Err("no session in this test".to_string()) })
    }
}

/// One connection of the relay: a node's upgrade gets `101` and then silence,
/// a renewal `404`. `posts` hears the head of each renewal.
async fn serve(mut tcp: TcpStream, posts: mpsc::UnboundedSender<String>) {
    let Ok((head, _)) = pod_proxy::http::request::read_request(&mut tcp, Vec::new()).await else { return };
    if head.method == "POST" {
        let _ = posts.send(format!("{} {}", head.target, head.header("x-relay-token").unwrap_or_default()));
        let answer = "HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nnot found";
        let _ = tcp.write_all(answer.as_bytes()).await;
    } else {
        let key = pod_ws::server::check_upgrade(&head).expect("a node's upgrade");
        let _ = tcp.write_all(&pod_ws::server::switching(&key)).await;
    }
    let mut rest = [0u8; 1024];
    while matches!(tcp.read(&mut rest).await, Ok(n) if n > 0) {}
}

/// A pair on `relay` with 20 s left: past the half of its life, so its node
/// asks for a renewal within 2 s.
fn old_pair(relay: &Relay) -> Pair {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let token = |c: &str| format!("testonly{}", c.repeat(56));
    let expires = now + 20_000;
    let body = serde_json::json!({
        "name": NAME, "node_token": token("n"), "connect_token": token("c"), "stop_token": token("s"),
        "expires": expires,
    });
    pair::parse(relay, body.to_string().as_bytes(), expires - LIFE_MS).expect("a test pair")
}

#[tokio::test]
async fn a_relay_that_answers_404_is_said_once_and_the_node_serves_on() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay = Relay { host: "127.0.0.1".into(), port: listener.local_addr().unwrap().port() };
    let (tell, mut posts) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(serve(tcp, tell.clone()));
        }
    });
    let (lines, said, stop) = (Mutex::new(Vec::<String>::new()), Notify::new(), Arc::new(Notify::new()));
    let say = |line: String| {
        let renewal = line.contains("renews no pair");
        lines.lock().unwrap().push(line);
        if renewal {
            said.notify_one();
        }
    };
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair: old_pair(&relay),
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: Settings::default(),
        repair: None,
        wire: Wire::PlainLoopback,
        say: Some(&say),
    };
    let stopped = stop.clone();
    let node = reverse::run(&mut config, Arc::new(Nobody), async move { stopped.notified().await });
    let test = async {
        said.notified().await;
        stop.notify_one();
    };
    let (exit, ()) = tokio::time::timeout(LIMIT, async { tokio::join!(node, test) }).await.expect("in time");
    assert!(matches!(exit, Exit::Stopped), "the node served until its stop: {exit:?}");
    let lines = lines.lock().unwrap().clone();
    assert!(lines[0].starts_with("online"), "{lines:?}");
    let told: Vec<&String> = lines.iter().filter(|line| line.contains("renews no pair")).collect();
    assert!(told.len() == 1 && told[0].contains("it ends at "), "{lines:?}");
    let asked = posts.recv().await.expect("a renewal");
    assert_eq!(asked, format!("/v1/renew/{NAME} testonly{}", "s".repeat(56)), "the stop token, which each relay takes");
}
