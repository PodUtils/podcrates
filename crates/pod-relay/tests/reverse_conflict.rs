//! The wait after a `409` of the reverse road never passes the time that the
//! window has left (PodUtils/podssh#409): with a window of 3 s, the node ends
//! at 3 s, not after a whole backoff. Paused time, on a carrier's door that
//! answers `409`.
#![cfg(feature = "pair")]

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::BoxFuture;
use pod_relay::pair::{self, Pair};
use pod_relay::relay::Relay;
use pod_relay::reverse::wire::{Carrier, Door};
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, SessionId, Settings, Wire};
use pod_ws::Trust;
use pod_ws::client::ConnectError;
use pod_ws::session::RelaySession;
use tokio::io::DuplexStream;
use tokio::time::Instant;

const NAME: &str = "podssh-test-pair-0123456789abcdef0";
const WINDOW: Duration = Duration::from_secs(3);

/// A handler that no session reaches.
struct Nobody;

impl Handler for Nobody {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async { Err("no session in this test".to_string()) })
    }
}

/// A carrier's door that answers `409` at each open, counted.
struct Held(Arc<AtomicUsize>);

impl Door for Held {
    fn open<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, Result<RelaySession<DuplexStream>, ConnectError>> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Box::pin(async { Err(ConnectError::Refused { status: 409, body: "a node is connected".into() }) })
    }

    fn label(&self) -> String {
        "a held name".into()
    }
}

fn pair() -> Pair {
    let relay = Relay { host: "127.0.0.1".into(), port: 9 };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let token = |c: &str| format!("testonly{}", c.repeat(56));
    let body = serde_json::json!({
        "name": NAME, "node_token": token("n"), "connect_token": token("c"), "stop_token": token("s"),
        "expires": now + 72 * 3600 * 1000,
    });
    pair::parse(&relay, body.to_string().as_bytes(), now).expect("a test pair")
}

#[tokio::test(start_paused = true)]
async fn the_wait_after_a_409_ends_with_the_window() {
    let opens = Arc::new(AtomicUsize::new(0));
    let lines = Mutex::new(Vec::<String>::new());
    let say = |line: String| lines.lock().unwrap().push(line);
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair: pair(),
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: Duration::from_secs(10),
        settings: Settings { first_conflict: WINDOW, ..Settings::default() },
        repair: None,
        wire: Wire::Carrier(Carrier::of(Held(opens.clone()))),
        say: Some(&say),
    };
    let started = Instant::now();
    let exit = reverse::run(&mut config, Arc::new(Nobody), std::future::pending::<()>()).await;
    let took = started.elapsed();
    assert!(matches!(exit, Exit::NameInUse), "{exit:?}");
    assert!(took >= WINDOW, "the node tried again for its window: {took:?}");
    assert!(
        took < WINDOW + Duration::from_millis(100),
        "the node ended with its window, not a backoff later: {took:?}"
    );
    assert!(opens.load(Ordering::SeqCst) >= 3, "the node tried more than twice: {lines:?}");
}
