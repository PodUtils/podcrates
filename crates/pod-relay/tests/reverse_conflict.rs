//! The wait after a `409` of the reverse road never passes the time that the
//! window has left (PodUtils/podssh#409): with a window of 3 s, the node ends
//! at 3 s, not after a whole backoff. Paused time, on a carrier's door that
//! answers `409`. A `429` that names its wait is waited for.
#![cfg(feature = "pair")]

mod support;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::BoxFuture;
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
        Box::pin(async { Err(ConnectError::Refused { status: 409, body: "a node is connected".into(), relay: false }) })
    }

    fn label(&self) -> String {
        "a held name".into()
    }
}

/// A door that answers `429` with a wait of 40 s once, and then ends; it
/// keeps when each open came.
struct Braked(Arc<Mutex<Vec<Instant>>>);

impl Door for Braked {
    fn open<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, Result<RelaySession<DuplexStream>, ConnectError>> {
        let mut opens = self.0.lock().unwrap();
        opens.push(Instant::now());
        let answer = match opens.len() {
            // As `pod-ws` gives the words of a `429` with `Retry-After: 40`.
            1 => {
                let body = "reverse: a node of this name was replaced a moment ago (Retry-After: 40 s)".into();
                ConnectError::Refused { status: 429, body, relay: true }
            }
            _ => ConnectError::Ended("the test is over".into()),
        };
        Box::pin(async { Err(answer) })
    }

    fn label(&self) -> String {
        "a braked relay".into()
    }
}

#[tokio::test(start_paused = true)]
async fn a_429_at_a_node_s_upgrade_is_waited_for() {
    let opens: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair: support::pair(NAME),
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: Duration::from_secs(10),
        settings: Settings { replace: true, ..Settings::default() },
        repair: None,
        wire: Wire::Carrier(Carrier::of(Braked(opens.clone()))),
        say: None,
    };
    let exit = reverse::run(&mut config, Arc::new(Nobody), std::future::pending::<()>()).await;
    assert!(matches!(exit, Exit::Unusable(_)), "{exit:?}");
    let opens = opens.lock().unwrap().clone();
    assert_eq!(opens.len(), 2, "{opens:?}");
    let waited = opens[1].duration_since(opens[0]);
    assert!(waited >= Duration::from_secs(40) && waited < Duration::from_secs(42), "{waited:?}");
}

#[tokio::test(start_paused = true)]
async fn the_wait_after_a_409_ends_with_the_window() {
    let opens = Arc::new(AtomicUsize::new(0));
    let lines = Mutex::new(Vec::<String>::new());
    let say = |line: String| lines.lock().unwrap().push(line);
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair: support::pair(NAME),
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
