//! How often a node joins again on an idle link, for an hour of a paused
//! clock: a relay that answers its Pings keeps the one link, a relay that
//! answers none but says something keeps it too, and a relay that says nothing
//! costs a few links, each one with a longer wait, and one line.
#![cfg(feature = "pair")]

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::BoxFuture;
use pod_relay::reverse::wire::{Carrier, Door};
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, SessionId, Settings, Wire};
use pod_ws::Trust;
use pod_ws::client::ConnectError;
use pod_ws::frame::{self, Frame, Role};
use pod_ws::session::RelaySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::time::Instant;

const NAME: &str = "podssh-test-pair-0123456789abcdef0";
const HOUR: Duration = Duration::from_secs(3600);

/// A handler that no session reaches.
struct Nobody;

impl Handler for Nobody {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async { Err("no session in this test".to_string()) })
    }
}

/// What the relay of a test does with the Pings of a node.
#[derive(Clone, Copy)]
enum Pings {
    /// It answers each one.
    Answered,
    /// It answers none, and says nothing.
    Ignored,
    /// It answers none, and sends a Ping of its own each 25 s.
    Spoken,
    /// It answers none on its first two links, and each one after them.
    AnsweredLater,
}

/// The relay of a test, and when each link came.
struct Relay(Pings, Arc<Mutex<Vec<Instant>>>);

impl Door for Relay {
    fn open<'a>(&'a self, _: &'a str, _: Duration) -> BoxFuture<'a, Result<RelaySession<DuplexStream>, ConnectError>> {
        let (near, far) = tokio::io::duplex(64 * 1024);
        let links = {
            let mut links = self.1.lock().unwrap();
            links.push(Instant::now());
            links.len()
        };
        match self.0 {
            Pings::Answered => drop(tokio::spawn(answers(far))),
            Pings::AnsweredLater if links > 2 => drop(tokio::spawn(answers(far))),
            Pings::Ignored | Pings::AnsweredLater => drop(tokio::spawn(ignores(far, None))),
            Pings::Spoken => drop(tokio::spawn(ignores(far, Some(Duration::from_secs(25))))),
        }
        Box::pin(async { Ok(RelaySession::new(near, Vec::new(), None, Duration::from_secs(10))) })
    }

    fn label(&self) -> String {
        "a relay of the test".into()
    }
}

/// A relay's end that reads, and so answers each Ping.
async fn answers(far: DuplexStream) {
    let session = pod_ws::server::session(far, Vec::new(), None);
    while session.read_frame().await.is_ok() {}
}

/// A relay's end that drops what it reads, with a Ping of its own each
/// `every`, if one.
async fn ignores(mut far: DuplexStream, every: Option<Duration>) {
    let ping = frame::encode(&Frame { fin: true, opcode: frame::OPCODE_PING, payload: vec![1] }, Role::Server, [0; 4]);
    let mut speaks = tokio::time::interval(every.unwrap_or(HOUR * 24));
    speaks.tick().await;
    let mut sink = [0u8; 1024];
    loop {
        tokio::select! {
            read = far.read(&mut sink) => if !matches!(read, Ok(n) if n > 0) { return },
            _ = speaks.tick() => if far.write_all(&ping).await.is_err() { return },
        }
    }
}

/// The links of an idle node at a relay with `pings` for `long`, by the time
/// of each since the first, and the node's lines.
async fn idle(pings: Pings, long: Duration) -> (Vec<Duration>, Vec<String>) {
    let links: Arc<Mutex<Vec<Instant>>> = Arc::default();
    let lines = Mutex::new(Vec::<String>::new());
    let say = |line: String| lines.lock().unwrap().push(line);
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair: support::pair(NAME),
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: Duration::from_secs(10),
        settings: Settings::default(),
        repair: None,
        wire: Wire::Carrier(Carrier::of(Relay(pings, links.clone()))),
        say: Some(&say),
    };
    let exit = reverse::run(&mut config, Arc::new(Nobody), tokio::time::sleep(long)).await;
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    let links = links.lock().unwrap();
    let times = links.iter().map(|at| at.duration_since(links[0])).collect();
    (times, lines.lock().unwrap().clone())
}

/// The lines that say that the relay answers nothing.
fn told(lines: &[String]) -> usize {
    lines.iter().filter(|line| line.contains("answered no ping")).count()
}

#[tokio::test(start_paused = true)]
async fn a_relay_that_answers_no_ping_costs_an_idle_node_few_links() {
    let (links, lines) = idle(Pings::Ignored, HOUR).await;
    // 40 s, then 130 s, 490 s and 1930 s: the silence is found, and each wait
    // is longer.
    assert!((2..=6).contains(&links.len()), "{links:?}");
    assert!(links[1] <= Duration::from_secs(45), "the first silent link is found soon: {links:?}");
    let waits: Vec<Duration> = links.windows(2).map(|two| two[1] - two[0]).collect();
    assert!(waits.windows(2).all(|two| two[1] > two[0] * 2), "{waits:?}");
    assert_eq!(told(&lines), 1, "{lines:?}");
}

#[tokio::test(start_paused = true)]
async fn an_idle_link_stays_where_the_relay_answers_or_says_something() {
    for pings in [Pings::Answered, Pings::Spoken] {
        let (links, lines) = idle(pings, HOUR).await;
        assert_eq!((links.len(), lines.len()), (1, 1), "{links:?} {lines:?}");
    }
}

/// The first Pong ends the longer waits: the third link stays.
#[tokio::test(start_paused = true)]
async fn a_relay_that_answers_later_keeps_its_link() {
    let (links, lines) = idle(Pings::AnsweredLater, HOUR).await;
    assert_eq!((links.len(), told(&lines)), (3, 1), "{links:?} {lines:?}");
}
