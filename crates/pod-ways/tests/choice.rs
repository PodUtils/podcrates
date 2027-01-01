mod support;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Event, NoEvents};
use pod_session::pipe::{self, Pipe};
use pod_session::{Settings, record::kind};
use pod_ways::{Cause, Facts, Limits, Miss, Road, State, Ways};
use support::facts;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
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
    peers: Mutex<Vec<Pipe>>,
}

impl Fake {
    fn new(id: &str, cost: u32, rescue: bool, reply: Reply) -> Arc<Self> {
        Arc::new(Self {
            facts: Facts { sealed_only: id == "third party", ..facts(id, cost, rescue) },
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
            let (stream, mut peer) = pipe::pair(16);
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

#[tokio::test(start_paused = true)]
async fn caller_order_then_cost_and_immediate_next_after_refusal() {
    let first = Fake::new("first", 9, false, Reply::Silent);
    let second = Fake::new("second", 1, false, Reply::Refuse(Miss::Again(Cause::Away, "busy".into())));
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

/// A road that the caller doubts keeps its place and gives no head start,
/// until it greets.
#[tokio::test(start_paused = true)]
async fn a_doubted_road_does_not_hold_the_next_one() {
    let first = Fake::new("first", 1, false, Reply::Silent);
    let second = Fake::new("second", 2, false, good(800));
    let ways = Ways::new(vec![first.clone(), second.clone()], &[], Arc::new(NoEvents));
    ways.doubt("first");
    let start = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!((first.calls(), second.calls()), (vec![start], vec![start]));
    assert_eq!(start.elapsed(), Duration::from_millis(800));
    *first.reply.lock().unwrap() = good(100);
    drop(ways.link().await.unwrap());
    let third = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(third.elapsed(), Duration::from_millis(100));
    assert_eq!(second.calls().len(), 2, "a road that greeted has its head start again");
}

/// A road that hangs has 24 s after two timeouts. One that comes back
/// meanwhile takes the session a few seconds later.
#[tokio::test(start_paused = true)]
async fn a_road_that_comes_back_does_not_wait_for_one_that_hangs() {
    let hangs = Fake::new("hangs", 1, false, Reply::Silent);
    let down = Reply::Refuse(Miss::Again(Cause::Away, "down".into()));
    let (back, rescue) = (Fake::new("back", 2, false, down.clone()), Fake::new("rescue", 3, true, down));
    let ways = Ways::new(vec![hangs, back.clone(), rescue.clone()], &[], Arc::new(NoEvents));
    for bound in [6, 12] {
        let start = Instant::now();
        assert!(matches!(ways.link().await, Err(Miss::Again(..))));
        assert_eq!(start.elapsed(), Duration::from_secs(bound));
    }
    for road in [&back, &rescue] {
        let (start, before) = (Instant::now(), road.calls().len());
        let returns = async {
            sleep(Duration::from_secs(8)).await;
            *road.reply.lock().unwrap() = good(10);
        };
        let (link, ()) = tokio::join!(ways.link(), returns);
        assert_eq!(ways.health().iter().filter(|(_, h)| h.state == State::Up).count(), 1);
        assert!(link.is_ok() && start.elapsed() < Duration::from_secs(14), "{:?}", start.elapsed());
        assert!(road.calls().len() - before <= 3, "a dial each 5 s at most");
        *road.reply.lock().unwrap() = Reply::Refuse(Miss::Again(Cause::Away, "down".into()));
        drop(link);
    }
}

#[tokio::test(start_paused = true)]
async fn rescue_gate_on_initial_and_resume_calls() {
    let ordinary = Fake::new("ordinary", 1, false, Reply::Silent);
    let rescue = Fake::new("rescue", 1, true, good(30));
    let ways = Ways::new(vec![ordinary.clone(), rescue.clone()], &[], Arc::new(NoEvents));
    let first = Instant::now();
    drop(ways.link().await.unwrap());
    let second = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(rescue.calls(), [first + Duration::from_secs(5), second + Duration::from_secs(5)]);
    *ordinary.reply.lock().unwrap() = Reply::Byte(0xff, Duration::ZERO);
    let now = Instant::now();
    drop(ways.link().await.unwrap());
    assert_eq!(rescue.calls()[2], now);
}

#[tokio::test(start_paused = true)]
async fn a_refused_road_rests_and_is_asked_again() {
    let over = Fake::new("over", 0, false, Reply::Refuse(Miss::Over(Cause::Expired, "expired".into())));
    let live = Fake::new("live", 1, true, Reply::Refuse(Miss::Again(Cause::Away, "busy".into())));
    let ways = Ways::new(vec![over.clone(), live.clone()], &[], Arc::new(NoEvents));
    assert!(matches!(ways.link().await, Err(Miss::Again(..))));
    sleep(Duration::from_secs(59)).await;
    assert!(matches!(ways.link().await, Err(Miss::Again(..))));
    assert_eq!((over.calls().len(), live.calls().len()), (1, 2), "the refused road rests, the other does not");
    sleep(Duration::from_secs(1)).await;
    assert!(matches!(ways.link().await, Err(Miss::Again(..))));
    assert_eq!(over.calls().len(), 2, "a minute later it is asked again");
    sleep(Duration::from_secs(119)).await;
    assert!(ways.link().await.is_err());
    assert_eq!(over.calls().len(), 2, "the second rest is longer");
    ways.renew("over");
    assert!(ways.link().await.is_err());
    assert_eq!(over.calls().len(), 3, "a new pair ends the rest");
}

/// Each road refused, as behind a wrong clock. The last hope is a new try.
/// One cause speaks for all roads, whatever their order, and no cause
/// changes a retry.
#[tokio::test(start_paused = true)]
async fn a_failed_race_says_what_it_is_of() {
    let again = |cause| Reply::Refuse(Miss::Again(cause, "no".into()));
    let busy = |wait| Reply::Refuse(Miss::Busy(wait, "HTTP 429".into()));
    let rows = [
        (vec![again(Cause::Away), again(Cause::Away)], Cause::Away),
        (vec![again(Cause::Refused), again(Cause::Away)], Cause::Refused),
        (vec![again(Cause::Refused), again(Cause::Offline)], Cause::Offline),
        (vec![again(Cause::Proxy), again(Cause::Away)], Cause::Proxy),
        (vec![again(Cause::Clock), again(Cause::Proxy)], Cause::Clock),
        // A busy server can take the client in a minute, and a refusal of another
        // one does not change that.
        (vec![busy(None), again(Cause::Away)], Cause::Busy),
        (vec![busy(None), again(Cause::Refused)], Cause::Busy),
        (vec![busy(None), again(Cause::Offline)], Cause::Offline),
        // The link opens, and no node greets on it.
        (vec![again(Cause::Away), Reply::Silent], Cause::Offline),
        (vec![Reply::Refuse(Miss::Over(Cause::Stopped, "no".into())), again(Cause::Away)], Cause::Stopped),
        // The node left the other road for the stop.
        (vec![Reply::Refuse(Miss::Over(Cause::Stopped, "no".into())), again(Cause::Offline)], Cause::Stopped),
    ];
    for (replies, want) in rows {
        for turned in [false, true] {
            let mut replies = replies.clone();
            if turned {
                replies.reverse();
            }
            let roads: Vec<_> = replies.into_iter().map(|r| Fake::new("road", 1, false, r)).collect();
            let ways = Ways::new(roads.iter().map(|r| r.clone() as Arc<dyn Road>).collect(), &[], Arc::new(NoEvents));
            let missed = ways.link().await.err().expect("no road greets");
            assert_eq!(missed.cause(), want, "{missed:?}, turned: {turned}");
            assert!(!matches!(missed, Miss::Over(..)), "{missed:?}");
            let refused = roads.iter().zip(ways.health()).filter(|(_, (_, h))| h.asks_again.is_some()).count();
            assert_eq!(refused, usize::from(want == Cause::Stopped), "a refusal by a server is tried again");
        }
    }
    let over = Fake::new("road", 1, false, Reply::Refuse(Miss::Over(Cause::Expired, "no".into())));
    let ways = Ways::new(vec![over], &[], Arc::new(NoEvents));
    assert!(matches!(ways.link().await, Err(Miss::Over(Cause::Expired, _))));
}

/// A busy server is not asked before the time that it named, a minute at most, and
/// the caller hears that time. The other road takes the session meanwhile.
#[tokio::test(start_paused = true)]
async fn a_busy_road_is_left_alone_for_the_time_that_its_server_named() {
    for (named, held) in [(20, 20), (3600, 60)] {
        let wait = Duration::from_secs(named);
        let busy = Fake::new("busy", 1, false, Reply::Refuse(Miss::Busy(Some(wait), "HTTP 429".into())));
        let other = Fake::new("other", 2, false, Reply::Refuse(Miss::Again(Cause::Away, "down".into())));
        let ways = Ways::new(vec![busy.clone(), other.clone()], &[], Arc::new(NoEvents));
        let missed = ways.link().await.err().expect("no road greets");
        assert_eq!((missed.cause(), missed.retry_after()), (Cause::Busy, Some(wait)), "{missed:?}");
        ways.renew("busy");
        let _ = ways.test().await;
        let rows = ways.measure(Default::default()).await;
        assert_eq!(rows[0].failure.as_ref().unwrap().cause, Cause::Busy);
        assert_eq!(busy.calls().len(), 1, "a check must respect Retry-After");
        *other.reply.lock().unwrap() = good(0);
        *busy.reply.lock().unwrap() = good(0);
        sleep(Duration::from_secs(held - 1)).await;
        drop(ways.link().await.expect("the other road"));
        assert_eq!(busy.calls().len(), 1, "asked before its time");
        sleep(Duration::from_secs(1)).await;
        drop(ways.link().await.expect("a road"));
        assert_eq!(busy.calls().len(), 2, "the better road again at its time");
    }
}

#[tokio::test(start_paused = true)]
async fn when_each_road_refused_each_one_is_asked_soon() {
    let roads = [1, 2]
        .map(|n| Fake::new(&n.to_string(), n, false, Reply::Refuse(Miss::Over(Cause::Expired, "expired".into()))));
    let ways = Ways::new(roads.iter().map(|r| r.clone() as Arc<dyn Road>).collect(), &[], Arc::new(NoEvents));
    for _ in 0..6 {
        assert!(matches!(ways.link().await, Err(Miss::Over(..))));
        sleep(Duration::from_secs(30)).await;
    }
    assert_eq!(roads.each_ref().map(|r| r.calls().len()), [6, 6]);
    *roads[1].reply.lock().unwrap() = good(0);
    drop(ways.link().await.unwrap());
    assert!(ways.health()[1].1.failure.is_none());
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
        assert!(matches!(results[0].1, Err(Miss::Again(..))));
        assert!(results[1].1.is_ok());
        assert_eq!(at.elapsed(), Duration::from_secs(bound));
        let health = ways.health();
        assert_eq!(health[0].1.since, start + Duration::from_secs(6));
        assert_eq!(health[1].1.since, start + Duration::from_millis(50));
        assert_eq!(health[1].1.round_trip, Some(Duration::from_millis(50)));
        assert_eq!(health[1].1.last_good, Some(at + Duration::from_millis(50)));
    }
    *silent.reply.lock().unwrap() = good(0);
    drop(ways.link().await.unwrap());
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
    assert!(Ways::new(vec![], &[], Arc::new(NoEvents)).link().await.is_err());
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
async fn a_greeting_undoes_a_refusal() {
    let road = Fake::new("road", 1, false, good(300));
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    let refuse = async {
        sleep(Duration::from_millis(100)).await;
        *road.reply.lock().unwrap() = Reply::Refuse(Miss::Over(Cause::Expired, "expired".into()));
        ways.test().await
    };
    let (selection, probe) = tokio::join!(ways.link(), refuse);
    assert_eq!(probe[0].1, Err(Miss::Over(Cause::Expired, "expired".into())));
    assert!(selection.is_ok());
    let health = ways.health()[0].1.clone();
    assert_eq!((health.state, health.failure, health.asks_again), (State::Up, None, None));
}

#[tokio::test(start_paused = true)]
async fn the_first_byte_bound_includes_opening_the_link() {
    let road = Fake::new("slow", 1, false, good(6500));
    let ways = Ways::new(vec![road.clone()], &[], Arc::new(NoEvents));
    let start = Instant::now();
    assert!(matches!(ways.link().await, Err(Miss::Again(..))));
    assert_eq!(start.elapsed(), Duration::from_secs(6));
    drop(ways.link().await.unwrap());
    assert_eq!(start.elapsed(), Duration::from_millis(12500));
}

/// A session with no seal never goes over a road that needs one.
#[tokio::test(start_paused = true)]
async fn only_a_sealed_session_takes_a_road_that_needs_the_seal() {
    let roads = || [Fake::new("third party", 1, false, good(0)), Fake::new("own", 2, true, Reply::Silent)];
    let ways = |roads: &[Arc<Fake>]| {
        Ways::new(roads.iter().map(|r| r.clone() as Arc<dyn Road>).collect(), &[], Arc::new(NoEvents))
    };
    let plain = roads();
    assert!(ways(&plain).link().await.is_err());
    assert_eq!((plain[0].calls().len(), plain[1].calls().len()), (0, 1));
    assert!(matches!(ways(&plain[..1]).link().await, Err(Miss::Over(Cause::Config, why)) if why.contains("sealed")));
    let sealed = roads();
    drop(ways(&sealed).sealed().link().await.unwrap());
    assert_eq!(sealed[0].calls().len(), 1);
}

#[test]
fn the_limits_of_a_road_give_the_settings_of_its_link() {
    let given = Settings::default();
    let free = Limits::default().settings(given.on_the_pair());
    assert_eq!((free.window, free.move_bytes), (None, 0));
    let tight = Limits { link_bytes: Some(64 << 20), window: Some(1 << 19) };
    let link = tight.settings(given);
    assert_eq!((link.window, link.move_bytes), (Some(1 << 19), 48 << 20));
    let own = Settings { window: Some(1 << 18), ..given };
    assert_eq!(tight.settings(own).window, Some(1 << 18), "the user's smaller window stays");
    assert_eq!(tight.settings(Settings { window: Some(1 << 20), ..given }).window, Some(1 << 19));
}

#[tokio::test(start_paused = true)]
async fn a_spent_rescue_road_gives_the_session_another_link() {
    let mut rescue = Fake::new("rescue", 1, true, good(0));
    Arc::get_mut(&mut rescue).unwrap().facts.session_bytes = Some(3);
    let backup = Fake::new("backup", 2, true, good(0));
    let log = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    let ways = Ways::new(
        vec![rescue.clone(), backup.clone()],
        &[],
        Arc::new(move |e: Event| sink.lock().unwrap().push(e.kind)),
    );
    let mut link = ways.link().await.unwrap();
    let mut greeting = [0];
    link.read_exact(&mut greeting).await.unwrap();
    assert_eq!(link.write(&[1; 8]).await.unwrap(), 2);
    assert!(link.write_all(&[1]).await.is_err());
    let spent = ways.health()[0].1.clone();
    assert_eq!(spent.state, State::Down);
    assert_eq!(spent.failure, Some(Miss::Over(Cause::Config, "The road reached its byte limit.".into())));
    drop(ways.link().await.unwrap());
    assert_eq!(rescue.calls().len(), 1);
    assert_eq!(backup.calls().len(), 1);
    assert_eq!(log.lock().unwrap().iter().filter(|e| **e == "way.limit").count(), 1);
}

#[tokio::test(start_paused = true)]
async fn file_caps_each_greeting_and_all_links_together() {
    let mut road = Fake::new("one", 0, false, Reply::Silent);
    let known = [road.facts.clone()];
    let rules = pod_ways::file::Rules::parse(r#"{"limits":{"one":{"greeting_ms":200,"bytes":1024}}}"#, &known).unwrap();
    Arc::get_mut(&mut road).unwrap().facts = rules.facts(&known).remove(0);
    let ways = Ways::new(vec![road.clone()], rules.order(), Arc::new(NoEvents));
    let start = Instant::now();
    assert!(ways.link().await.is_err());
    assert_eq!(start.elapsed(), Duration::from_millis(200));
    *road.reply.lock().unwrap() = good(0);
    let mut first = ways.link().await.unwrap();
    let mut peer = road.peers.lock().unwrap().pop().unwrap();
    let mut bytes = [0; 1023];
    let (write, read) = tokio::join!(first.write_all(&[1; 1023]), peer.read_exact(&mut bytes));
    write.unwrap();
    read.unwrap();
    assert_eq!(bytes, [1; 1023]);
    let mut second = ways.link().await.unwrap();
    assert_eq!(second.read(&mut [0; 4]).await.unwrap(), 1);
    for _ in 0..2 {
        assert!(first.write(&[1]).await.is_err());
        assert!(second.read(&mut [0]).await.is_err());
    }
    ways.renew("one");
    assert!(matches!(ways.link().await, Err(Miss::Over(Cause::ByteLimit, _))));
    assert!(ways.test().await[0].1.is_err());
    assert_eq!(road.calls().len(), 3);
}
