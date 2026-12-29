mod support;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Event, NoEvents};
use pod_session::{End, Ended, record::kind, resume::Next};
use pod_ways::{Facts, Miss, Road, State, Ways};
use support::facts;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::time::{Instant, sleep};

#[derive(Clone)]
enum Reply {
    Byte(u8, Duration),
    Refuse(Miss),
    Silent,
}

struct Fake {
    facts: Facts,
    reply: Mutex<Reply>,
    starts: Mutex<Vec<Instant>>,
    peers: Mutex<Vec<DuplexStream>>,
}

impl Fake {
    fn new(id: &str, cost: u32, rescue: bool, reply: Reply) -> Arc<Self> {
        Arc::new(Self {
            facts: facts(id, cost, rescue),
            reply: Mutex::new(reply),
            starts: Mutex::default(),
            peers: Mutex::default(),
        })
    }
    fn calls(&self) -> Vec<Instant> {
        self.starts.lock().unwrap().clone()
    }
}

impl Road for Fake {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            self.starts.lock().unwrap().push(Instant::now());
            let (stream, mut peer) = tokio::io::duplex(16);
            let reply = self.reply.lock().unwrap().clone();
            match reply {
                Reply::Byte(b, delay) => {
                    if !delay.is_zero() {
                        sleep(delay).await;
                    }
                    peer.write_all(&[b, 42]).await.unwrap();
                }
                Reply::Refuse(err) => return Err(err),
                Reply::Silent => {}
            }
            self.peers.lock().unwrap().push(peer);
            Ok(Box::new(stream) as BoxedIo)
        })
    }
}

fn good(ms: u64) -> Reply {
    Reply::Byte(kind::GREETING, Duration::from_millis(ms))
}
fn lost() -> Ended {
    Ended { end: End::Lost(None), received: 0, sent: 0 }
}

#[tokio::test(start_paused = true)]
async fn caller_order_then_cost_and_immediate_next_after_refusal() {
    let first = Fake::new("first", 9, false, Reply::Silent);
    let second = Fake::new("second", 1, false, Reply::Refuse(Miss::Again("busy".into())));
    let third = Fake::new("third", 2, false, good(10));
    let rescue = Fake::new("reserve", 0, true, good(0));
    let ways = Ways::new(
        vec![third.clone(), rescue.clone(), first.clone(), second.clone()],
        &["first".into()],
        Arc::new(NoEvents),
    );
    let start = Instant::now();
    let mut won = ways.link().await.unwrap();
    assert_eq!(first.calls(), [start]);
    assert_eq!(second.calls(), [start + Duration::from_secs(2)]);
    assert_eq!(third.calls(), second.calls());
    assert!(rescue.calls().is_empty());
    let mut bytes = [0; 2];
    won.read_exact(&mut bytes).await.unwrap();
    assert_eq!(bytes, [kind::GREETING, 42]);
    let mut loser = first.peers.lock().unwrap().pop().unwrap();
    assert_eq!(loser.read(&mut bytes).await.unwrap(), 0);
}

#[tokio::test(start_paused = true)]
async fn first_greeting_can_come_from_an_older_attempt() {
    let slow = Fake::new("slow", 1, false, good(2400));
    let later = Fake::new("later", 2, false, good(800));
    let ways = Ways::new(vec![later.clone(), slow.clone()], &[], Arc::new(NoEvents));
    let start = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(later.calls(), [start + Duration::from_secs(2)]);
    assert_eq!(start.elapsed(), Duration::from_millis(2400));
    assert_eq!(ways.health()[0].1.state, State::Up);
}

#[tokio::test(start_paused = true)]
async fn rescue_gate_on_initial_and_resume_calls() {
    let ordinary = Fake::new("ordinary", 1, false, Reply::Silent);
    let rescue = Fake::new("rescue", 1, true, good(30));
    let ways = Ways::new(vec![ordinary.clone(), rescue.clone()], &[], Arc::new(NoEvents));
    let first = Instant::now();
    drop(ways.link().await.unwrap());
    let second = Instant::now();
    assert!(matches!(ways.connect()(&lost()).await, Next::Link(_)));
    assert_eq!(rescue.calls(), [first + Duration::from_secs(5), second + Duration::from_secs(5)]);
    *ordinary.reply.lock().unwrap() = Reply::Byte(0xff, Duration::ZERO);
    let now = Instant::now();
    assert!(matches!(ways.connect()(&lost()).await, Next::Link(_)));
    assert_eq!(rescue.calls()[2], now);
}

#[tokio::test(start_paused = true)]
async fn permanent_refusal_retires_only_that_road() {
    let over = Fake::new("over", 0, false, Reply::Refuse(Miss::Over("expired".into())));
    let live = Fake::new("live", 1, true, Reply::Refuse(Miss::Again("busy".into())));
    let ways = Ways::new(vec![over.clone(), live.clone()], &[], Arc::new(NoEvents));
    assert!(matches!(ways.connect()(&lost()).await, Next::Retry(_)));
    *live.reply.lock().unwrap() = Reply::Refuse(Miss::Over("closed".into()));
    assert!(matches!(ways.connect()(&lost()).await, Next::Stop(_)));
    assert!(ways.test().await.iter().all(|(_, r)| matches!(r, Err(Miss::Over(_)))));
    assert_eq!(over.calls().len(), 1);
    assert_eq!(live.calls().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn probes_record_transitions_and_timeout_bounds() {
    let silent = Fake::new("silent", 1, false, Reply::Silent);
    let live = Fake::new("live", 1, true, good(50));
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let ways =
        Ways::new(vec![silent.clone(), live.clone()], &[], Arc::new(move |e: Event| sink.lock().unwrap().push(e)));
    let start = Instant::now();
    for bound in [6, 12, 24, 24] {
        let at = Instant::now();
        let results = ways.test().await;
        assert!(matches!(results[0].1, Err(Miss::Again(_))));
        assert!(results[1].1.is_ok());
        assert_eq!(at.elapsed(), Duration::from_secs(bound));
        let health = ways.health();
        assert_eq!(health[0].1.since, start + Duration::from_secs(6));
        assert_eq!(health[1].1.since, start + Duration::from_millis(50));
        assert_eq!(health[1].1.round_trip, Some(Duration::from_millis(50)));
        assert_eq!(health[1].1.last_good, Some(at + Duration::from_millis(50)));
    }
    *silent.reply.lock().unwrap() = good(0);
    let mut link = ways.link().await.unwrap();
    silent.peers.lock().unwrap().clear();
    let mut bytes = Vec::new();
    link.read_to_end(&mut bytes).await.unwrap();
    assert_eq!(ways.health()[0].1.state, State::Down);
    *silent.reply.lock().unwrap() = Reply::Silent;
    let at = Instant::now();
    let _ = ways.test().await;
    assert_eq!(at.elapsed(), Duration::from_secs(6));
    let events = log.lock().unwrap();
    assert_eq!(
        events.iter().map(|e| e.kind).collect::<Vec<_>>(),
        ["way.up", "way.down", "way.up", "way.took", "way.down"]
    );
}

#[tokio::test(start_paused = true)]
async fn ordinary_can_still_win_after_rescue_starts() {
    let ordinary = Fake::new("ordinary", 1, false, good(5400));
    let rescue = Fake::new("rescue", 1, true, good(800));
    let ways = Ways::new(vec![rescue.clone(), ordinary.clone()], &[], Arc::new(NoEvents));
    let now = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(rescue.calls(), [now + Duration::from_secs(5)]);
    assert_eq!(now.elapsed(), Duration::from_millis(5400));
    assert_eq!(ways.health()[0].1.state, State::Up);
    assert_eq!(ways.health()[1].1.state, State::Unknown);
}

#[tokio::test(start_paused = true)]
async fn rescue_alone_starts_at_once_and_staggers_its_own_roads() {
    let first = Fake::new("first", 9, true, Reply::Silent);
    let next = Fake::new("next", 1, true, good(0));
    let ways = Ways::new(vec![next.clone(), first.clone()], &["first".into()], Arc::new(NoEvents));
    let start = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(first.calls(), [start]);
    assert_eq!(next.calls(), [start + Duration::from_secs(2)]);
    assert!(matches!(Ways::new(vec![], &[], Arc::new(NoEvents)).connect()(&lost()).await, Next::Stop(_)));
}

#[tokio::test(start_paused = true)]
async fn cancelling_the_caller_releases_an_open_but_silent_link() {
    let road = Fake::new("silent", 1, false, Reply::Silent);
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    assert!(tokio::time::timeout(Duration::from_secs(1), ways.link()).await.is_err());
    let mut peer = road.peers.lock().unwrap().pop().unwrap();
    assert_eq!(peer.read(&mut [0]).await.unwrap(), 0);
    assert_eq!(ways.health()[0].1.state, State::Unknown);
}

#[tokio::test(start_paused = true)]
async fn a_late_greeting_cannot_undo_a_permanent_refusal() {
    let road = Fake::new("road", 1, false, good(300));
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    let refuse = async {
        sleep(Duration::from_millis(100)).await;
        *road.reply.lock().unwrap() = Reply::Refuse(Miss::Over("expired".into()));
        ways.test().await
    };
    let (selection, probe) = tokio::join!(ways.link(), refuse);
    assert!(matches!(selection, Err(Miss::Over(reason)) if reason.contains("expired")));
    assert_eq!(probe[0].1, Err(Miss::Over("expired".into())));
    assert_eq!(ways.health()[0].1.state, State::Down);
    assert!(ways.health()[0].1.last_good.is_none());
}

#[tokio::test(start_paused = true)]
async fn the_first_byte_bound_includes_opening_the_link() {
    let road = Fake::new("slow", 1, false, good(6500));
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    let start = Instant::now();
    assert!(matches!(ways.link().await, Err(Miss::Again(_))));
    assert_eq!(start.elapsed(), Duration::from_secs(6));
    drop(ways.link().await.unwrap());
    assert_eq!(start.elapsed(), Duration::from_millis(12500));
}
