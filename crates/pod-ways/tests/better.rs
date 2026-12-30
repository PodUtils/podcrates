//! Which road carries a session that runs, on a paused clock.

mod support;

use pod_core::{BoxFuture, BoxedIo, Event};
use pod_session::pipe::{self, Pipe};
use pod_session::{Ask, OsEntropy, Settings, client, keep::Keeper, resume::Note};
use pod_ways::{Cause, Door, Facts, Farewell, Limits, Miss, Road, Seen, Serving, Shared, Stand, Ways};
use std::future::pending;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt, copy_bidirectional};
use tokio::sync::{mpsc, watch};
use tokio::time::{Instant, sleep, timeout};

const PIPE: usize = 1 << 16;
const MIN: Duration = Duration::from_secs(60);

/// A road and its door, with a time to dial.
struct Way {
    facts: Facts,
    limits: Limits,
    ms: AtomicU64,
    up: watch::Sender<bool>,
    /// The road greets, and no later byte comes through.
    hollow: Mutex<bool>,
    dials: Mutex<Vec<Instant>>,
    settled: AtomicU64,
    shared: Arc<Mutex<Option<Arc<Shared>>>>,
}

impl Road for Way {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn limits(&self) -> Limits {
        self.limits
    }
    fn settle(&self) -> BoxFuture<'_, ()> {
        Box::pin(async {
            sleep(Duration::from_millis(500)).await;
            self.settled.fetch_add(1, Ordering::SeqCst);
        })
    }
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            self.dials.lock().unwrap().push(Instant::now());
            sleep(Duration::from_millis(self.ms.load(Ordering::SeqCst))).await;
            if !*self.up.borrow() {
                let over = self.facts.id == "refuses";
                return Err(if over {
                    Miss::Over(Cause::Expired, "over".into())
                } else {
                    Miss::Again(Cause::Away, "down".into())
                });
            }
            let shared = self.shared.lock().unwrap().clone().ok_or(Miss::Again(Cause::Away, "no door".into()))?;
            let (client, mut near) = pipe::pair(PIPE);
            let (mut bridge, far) = pipe::pair(PIPE);
            let (mut up, hollow) = (self.up.subscribe(), *self.hollow.lock().unwrap());
            tokio::spawn(async move {
                if hollow {
                    let mut head = vec![0; PIPE];
                    let n = bridge.read(&mut head).await.unwrap();
                    near.write_all(&head[..n]).await.unwrap();
                    let _ = timeout(Duration::from_secs(1), near.read(&mut head)).await;
                    return;
                }
                tokio::select! {
                    _ = copy_bidirectional(&mut near, &mut bridge) => {}
                    _ = up.wait_for(|up| !*up) => {}
                }
            });
            tokio::spawn(async move { shared.serve(far, String::new(), shared.settings).await });
            Ok(Box::new(client) as BoxedIo)
        })
    }
}

struct Only(Facts, Arc<Mutex<Option<Arc<Shared>>>>);

impl Door for Only {
    fn facts(&self) -> &Facts {
        &self.0
    }
    fn listen(&self, shared: Arc<Shared>, _: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        *self.1.lock().unwrap() = Some(shared);
        Box::pin(async { Ok(Box::pin(pending()) as Serving<'_>) })
    }
}

struct Run {
    ways: Vec<Arc<Way>>,
    app: Pipe,
    target: Pipe,
    notes: mpsc::UnboundedReceiver<Note>,
    set: Arc<Ways>,
    keeper: Arc<Keeper<Pipe>>,
    farewell: Farewell,
    session: tokio::task::JoinHandle<client::Outcome>,
    took: Arc<Mutex<Vec<String>>>,
    _stand: Stand,
}

/// A session over roads of (name, cost, rescue, time to dial in ms).
async fn run(roads: &[(&str, u32, bool, u64)], down: &[usize], limits: Limits) -> Run {
    let shared_cell: Arc<Mutex<Option<Arc<Shared>>>> = Arc::default();
    let ways: Vec<_> = roads
        .iter()
        .enumerate()
        .map(|(at, (id, cost, rescue, ms))| {
            Arc::new(Way {
                facts: Facts {
                    session_bytes: (*id == "limited").then_some(8192),
                    ..support::facts(id, *cost, *rescue)
                },
                limits,
                ms: AtomicU64::new(*ms),
                up: watch::channel(!down.contains(&at)).0,
                hollow: Mutex::new(false),
                dials: Mutex::default(),
                settled: AtomicU64::new(0),
                shared: shared_cell.clone(),
            })
        })
        .collect();
    let (targets, mut target) = mpsc::unbounded_channel();
    let settings = Settings::default();
    let shared = Shared {
        keeper: Arc::new(Keeper::new(settings.resume_deadline)),
        settings,
        budget: usize::MAX,
        open: Arc::new(move |admit| {
            let (app, target) = pipe::pair(PIPE);
            assert!(admit());
            targets.send(target).unwrap();
            Box::pin(async move { Ok(app) })
        }),
    };
    let keeper = shared.keeper.clone();
    let door = Only(support::facts("door", 0, false), shared_cell);
    let stand = Stand::start(vec![Arc::new(door)], shared, Arc::new(pod_core::NoEvents));
    assert!(stand.ready().await);
    let took = Arc::new(Mutex::new(Vec::new()));
    let sink = took.clone();
    let events = move |e: Event| {
        if e.kind == "way.took" {
            let id = e.text.trim_start_matches("Road ").split('.').next().unwrap().to_owned();
            sink.lock().unwrap().push(id);
        }
    };
    let set = Ways::new(ways.iter().map(|way| way.clone() as Arc<dyn Road>).collect(), &[], Arc::new(events));
    let set = Arc::new(set);
    let link = set.link().await.unwrap();
    let client = client::start(link, Ask::New, settings, &mut OsEntropy).await.unwrap();
    let (app, end) = pipe::pair(PIPE);
    let (tx, notes) = mpsc::unbounded_channel();
    let farewell = Farewell::of(&client).unwrap();
    let carrier = set.clone();
    let session = tokio::spawn(async move {
        let note = |note| {
            let _ = tx.send(note);
        };
        carrier.carry(client, end, note, &mut OsEntropy).await
    });
    let target = target.recv().await.unwrap();
    Run { ways, app, target, notes, set, keeper, farewell, session, took, _stand: stand }
}

impl Run {
    async fn echo(&mut self, n: u8) {
        self.app.write_u8(n).await.unwrap();
        assert_eq!(timeout(MIN, self.target.read_u8()).await.unwrap().unwrap(), n);
        self.target.write_u8(n).await.unwrap();
        assert_eq!(timeout(MIN, self.app.read_u8()).await.unwrap().unwrap(), n);
    }
    fn took(&self) -> Vec<String> {
        self.took.lock().unwrap().clone()
    }
    /// Load the road for `time`: 1 MiB a second to the application.
    async fn load(&mut self, time: Duration) {
        let until = Instant::now() + time;
        let (block, mut got) = (vec![7; 32 * 1024], vec![0; 32 * 1024]);
        while Instant::now() < until {
            self.target.write_all(&block).await.unwrap();
            self.app.read_exact(&mut got).await.unwrap();
            sleep(Duration::from_millis(31)).await;
        }
    }
}

/// The session leaves a rescue road for an ordinary one of any speed, also
/// under load, and does not go back to a faster rescue road.
#[tokio::test(start_paused = true)]
async fn a_session_returns_from_a_rescue_road_and_stays() {
    let mut run = run(&[("own", 1, false, 900), ("rescue", 0, true, 10)], &[0], Limits::default()).await;
    assert_eq!(run.took(), ["rescue"]);
    run.echo(1).await;
    run.ways[0].up.send_replace(true);
    run.load(3 * MIN).await;
    assert_eq!(run.took(), ["rescue", "own"]);
    run.echo(2).await;
    let dials = run.ways[1].dials.lock().unwrap().len();
    sleep(60 * MIN).await;
    run.echo(3).await;
    assert_eq!(run.took(), ["rescue", "own"]);
    assert_eq!(run.ways[1].dials.lock().unwrap().len(), dials, "a rescue road is not probed");
}

/// The road of a better rank must keep its head start of the race.
#[tokio::test(start_paused = true)]
async fn a_better_rank_that_is_far_slower_does_not_take_the_session() {
    let mut run = run(&[("slow", 1, false, 5000), ("quick", 2, false, 50)], &[], Limits::default()).await;
    assert_eq!(run.took(), ["quick"]);
    sleep(30 * MIN).await;
    assert_eq!(run.took(), ["quick"]);
    run.ways[0].ms.store(1500, Ordering::SeqCst);
    sleep(3 * MIN).await;
    assert_eq!(run.took(), ["quick", "slow"]);
    run.echo(1).await;
}

/// Between peers the faster one wins, not under load, and two roads whose
/// speeds turn do not swing each minute.
#[tokio::test(start_paused = true)]
async fn peers_change_for_speed_only_on_a_quiet_session_and_seldom() {
    let mut run = run(&[("a", 1, false, 100), ("b", 1, false, 40)], &[], Limits::default()).await;
    assert_eq!(run.took(), ["a"]);
    run.load(10 * MIN).await;
    assert_eq!(run.took(), ["a"], "a loaded session stays");
    sleep(3 * MIN).await;
    assert_eq!(run.took(), ["a", "b"]);
    run.echo(1).await;
    // From now on the road that carries the session is the slower one.
    for _ in 0..240 {
        let on = usize::from(run.took().last().unwrap() == "b");
        run.ways[on].ms.store(200, Ordering::SeqCst);
        run.ways[1 - on].ms.store(40, Ordering::SeqCst);
        sleep(MIN).await;
    }
    let moves = run.took().len();
    assert!((5..=16).contains(&moves), "{moves} moves in 4 hours");
    run.echo(2).await;
}

/// A road that greets and then carries nothing stays behind the good one.
#[tokio::test(start_paused = true)]
async fn a_road_that_only_greets_does_not_hold_the_session() {
    let mut run = run(&[("hollow", 1, false, 10), ("good", 9, true, 10)], &[], Limits::default()).await;
    run.echo(1).await;
    sleep(2 * MIN).await;
    *run.ways[0].hollow.lock().unwrap() = true;
    run.ways[0].up.send_replace(false);
    tokio::task::yield_now().await;
    run.ways[0].up.send_replace(true);
    let at = Instant::now();
    run.echo(2).await;
    assert!(at.elapsed() < Duration::from_secs(30), "{:?}", at.elapsed());
    assert_eq!(run.took().last().unwrap(), "good", "{:?}", run.took());
    sleep(4 * MIN).await;
    run.echo(3).await;
    assert_eq!(run.took().last().unwrap(), "good", "{:?}", run.took());
}

/// Its one road refuses for five minutes, as behind a filter. The session
/// goes on, and its end waits for the last bytes of its road.
#[tokio::test(start_paused = true)]
async fn a_refusal_of_the_last_road_does_not_end_the_session() {
    let mut run = run(&[("refuses", 1, false, 10)], &[], Limits::default()).await;
    run.echo(1).await;
    run.ways[0].up.send_replace(false);
    sleep(5 * MIN).await;
    assert!(run.ways[0].dials.lock().unwrap().len() <= 12, "a refused road is not hammered");
    run.ways[0].up.send_replace(true);
    run.echo(2).await;
    run.app.shutdown().await.unwrap();
    assert_eq!(run.target.read(&mut [0]).await.unwrap(), 0);
    run.target.shutdown().await.unwrap();
    assert!(matches!(run.session.await.unwrap(), client::Outcome::Layer(end) if !end.end.resumable()));
    assert_eq!(run.ways[0].settled.load(Ordering::SeqCst), 1);
}

/// The link of a road with a cap moves under the cap.
#[tokio::test(start_paused = true)]
async fn each_link_takes_the_limits_of_its_road() {
    let limits = Limits { link_bytes: Some(4 << 20), window: Some(1 << 18) };
    let mut run = run(&[("one", 1, false, 10)], &[], limits).await;
    let small = Settings { replay_capacity: 1, ..Settings::default() };
    assert_eq!(run.set.settings(small).replay_capacity, 1 << 18, "the buffer holds the window");
    run.load(Duration::from_secs(10)).await;
    let mut moved = Vec::new();
    while let Ok(note) = run.notes.try_recv() {
        match note {
            Note::Moved { bytes, .. } => moved.push(bytes),
            other => panic!("{other:?}"),
        }
    }
    assert!((2..=4).contains(&moved.len()), "{moved:?}");
    assert!(moved.iter().all(|bytes| *bytes >= 3 << 20 && *bytes < 4 << 20), "{moved:?}");
}

/// The program stops while the road of its session is dead, with an upload
/// that the target does not read. The last word goes over the other road, in
/// front of those bytes, and the node frees the place at once.
#[tokio::test(start_paused = true)]
async fn the_last_word_goes_over_the_first_road_that_answers() {
    let roads = [("dead", 1, false, 10), ("silent", 2, false, 60_000), ("other", 9, true, 300)];
    let mut run = run(&roads, &[], Limits::default()).await;
    // The node sent nothing yet, so it still keeps its bytes from 0 on.
    run.app.write_all(&vec![0; 4 * PIPE]).await.unwrap();
    sleep(Duration::from_secs(1)).await;
    run.ways[0].up.send_replace(false);
    run.session.abort();
    tokio::task::yield_now().await;
    assert_eq!(run.keeper.kept(), 1);
    let at = Instant::now();
    assert!(run.set.leave(&run.farewell, Duration::from_secs(5)).await);
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    assert_eq!(run.keeper.kept(), 0);
    let heard = timeout(Duration::from_secs(1), run.target.read_to_end(&mut Vec::new())).await;
    assert!(heard.expect("the target hears the end").is_ok());
    assert_eq!(run.ways[2].settled.load(Ordering::SeqCst), 1);
    assert!(run.set.leave(&run.farewell, Duration::from_secs(5)).await, "a session that is gone is ended");
    for way in &run.ways {
        way.up.send_replace(false);
    }
    let at = Instant::now();
    assert!(!run.set.leave(&run.farewell, Duration::from_secs(5)).await);
    assert_eq!(at.elapsed(), Duration::from_secs(5));
}

#[tokio::test(start_paused = true)]
async fn a_running_session_leaves_a_spent_rescue_road() {
    let mut run = run(&[("limited", 1, true, 1), ("other", 2, true, 1)], &[], Limits::default()).await;
    let block = vec![45; PIPE];
    run.app.write_all(&block).await.unwrap();
    let mut got = vec![0; PIPE];
    timeout(MIN, run.target.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(got, block);
    run.echo(7).await;
    assert_eq!(run.took(), ["limited", "other"]);
    assert_eq!(run.ways[0].dials.lock().unwrap().len(), 1);
}
