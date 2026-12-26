//! The limits that the daemon says on the connection itself, with
//! `pod-relay`'s own clients and an empty cache: the `hello` to a node, the
//! `ready` to an operator, with a spare of the node too, and the `101` of the
//! forward road. Each number is the one of `/relays.json`.

mod relays_harness;

use std::sync::{Arc, Mutex};

use pod_relay::forward_layer::offer;
use pod_relay::pair::OperatorPart;
use pod_relay::reverse::several::{Place, Several};
use pod_relay::reverse::{self, ChannelHandler, Handler, NodeConfig, Opening, Said, SessionId, Wire};
use pod_relay_core::token::{self, Scope, Secret};
use pod_relay_serve::ssh;
use pod_relay_serve::ssh::reverse::Pairs;
use pod_relay_serve::ssh::reverse::queues::{QUEUE, Queues};
use pod_ws::Trust;
use relays_harness::reverse_harness::{Role, context, echo};
use relays_harness::{
    LIMIT, Lines, SHORT, assert_ended_well, layer, node, over, sessions, start, stream, until, until_line,
};
use tokio::sync::watch;

const NO_CAP: u64 = pod_relay::relay::JS_MAX_SAFE_INTEGER;

/// The secret of the forward road, which asks for a token.
fn secret() -> Secret {
    Secret::new(b"test-forward-secret-0123456789abcdef").unwrap()
}

/// A node's handler that keeps what its relay said.
struct Hears {
    inner: ChannelHandler,
    heard: Arc<Mutex<Vec<Said>>>,
}

impl Handler for Hears {
    type Stream = <ChannelHandler as Handler>::Stream;

    fn open(&self, id: SessionId) -> Opening<Self::Stream> {
        self.inner.open(id)
    }

    fn limits_said(&self, said: Said) {
        self.heard.lock().unwrap().push(said);
    }
}

/// The road with a queue of `queue` bytes and a cap of `cap` for each session.
async fn role(queue: usize, cap: u64) -> Role {
    let pairs = Pairs::in_memory().with_session_bytes(cap).with_queues(Queues::new(queue, None));
    let role = Role::shaped(|ssh| {
        ssh.limits.bytes = cap;
        ssh.forward = vec![secret()];
        // The target of the forward road is on the loopback.
        ssh.policy.private = true;
        ssh.pairs = Arc::new(pairs);
    });
    role.await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_hello_and_the_ready_say_what_the_page_of_the_relay_says() {
    for (queue, cap) in [(QUEUE, NO_CAP), (2 << 20, 32 << 20)] {
        let role = role(queue, cap).await;
        let want = Said { queue_bytes: Some(queue as u64), session_bytes: Some(cap) };
        let (_, body) = role.http("GET", "/relays.json", None).await;
        let page = offer::of(body.as_bytes(), &role.relay);
        assert_eq!((page.reverse_queue_bytes, page.max_reverse_session_bytes), (want.queue_bytes, want.session_bytes));

        let (pair, heard) = (role.pair(), Arc::<Mutex<Vec<Said>>>::default());
        let several: Several = over([Place::from(OperatorPart::of(&pair))]);
        assert_eq!(several.said(), [Said::default()], "no leg yet");
        let handler = Arc::new(Hears { inner: echo(Arc::default()), heard: heard.clone() });
        let (trust, ctx) = (Trust::Default, context());
        let mut config = NodeConfig {
            pair,
            label: None,
            trust: &trust,
            ctx: &ctx,
            timeout: LIMIT,
            settings: reverse::Settings::default(),
            repair: None,
            wire: Wire::PlainLoopback,
            say: None,
        };
        let tested = async {
            assert!(until(LIMIT, || !heard.lock().unwrap().is_empty()).await, "the node heard no limits");
        };
        let stopped = Box::pin(tested);
        Box::pin(reverse::run(&mut config, handler, stopped)).await;
        assert_eq!(*heard.lock().unwrap(), [want]);
    }
}

/// An operator with no word of the relay from its caller and an empty cache.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn an_operator_with_an_empty_cache_hears_the_limits_on_its_first_leg() {
    let role = role(4 << 20, 32 << 20).await;
    let want = Said { queue_bytes: Some(4 << 20), session_bytes: Some(32 << 20) };
    let pair = role.pair();
    let several = over([Place::from(OperatorPart::of(&pair))]);
    let (lines, (stop, stopped)) = (Lines::default(), watch::channel(false));
    let tested = async {
        until_line(&lines, "online").await;
        let carried = stream(start(&several, layer()).await, SHORT, async || {}).await;
        assert_ended_well(&carried);
        assert_eq!(several.said(), [want]);
        let _ = stop.send(true);
    };
    let node = node(pair, sessions(echo(Arc::default())), lines.clone(), stopped);
    tokio::time::timeout(4 * LIMIT, async { tokio::join!(tested, node) }).await.expect("in time");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_101_of_the_forward_road_says_the_cap_of_its_session() {
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a target");
    let port = target.local_addr().unwrap().port();
    for (cap, want) in [(u64::MAX, NO_CAP), (32 << 20, 32 << 20)] {
        let role = role(QUEUE, cap).await;
        for path in [format!("/connect/127.0.0.1/{port}"), format!("/connect/127.0.0.1/{port}?taken=frame")] {
            let head = upgrade(&role, &path).await;
            assert!(head.starts_with("HTTP/1.1 101"), "{head}");
            assert!(head.contains(&format!("X-Relay-Session-Bytes: {want}\r\n")), "{head}");
            assert_eq!(head.contains("X-Relay-Taken: "), path.contains("taken"), "{head}");
        }
    }
}

/// The head of the answer to a WebSocket upgrade of `path`.
async fn upgrade(role: &Role, path: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", role.relay.port)).await.expect("the relay");
    let token = token::mint(&secret(), Scope::Forward, ssh::now_ms(), 3_600_000).expect("a token");
    let ask = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {token}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
    );
    tcp.write_all(ask.as_bytes()).await.expect("the request");
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let byte = tokio::time::timeout(LIMIT, tcp.read_u8()).await.expect("in time").expect("the head");
        head.push(byte);
    }
    String::from_utf8(head).expect("text")
}
