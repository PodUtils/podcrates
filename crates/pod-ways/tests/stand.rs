mod support;

use pod_core::{BoxFuture, Event, NoEvents};
use pod_session::pipe::{self, Pipe};
use pod_session::{Ask, OsEntropy, Settings, client, keep::Keeper};
use pod_ways::{Admit, Cause, Door, Facts, Miss, Open, Seen, Serving, Shared, Stand, State};
use std::future::pending;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, sleep, timeout};

struct Gate {
    facts: Facts,
    allow: Notify,
    end: Notify,
    listens: Mutex<Vec<Instant>>,
    refuse: AtomicBool,
    over: AtomicBool,
    stopped: AtomicBool,
    busy: AtomicBool,
    panics: AtomicUsize,
    seen: Mutex<Option<Seen>>,
}

fn gate(id: &str, provider: &str) -> Arc<Gate> {
    let mut facts = support::facts(id, 0, false);
    facts.provider = provider.into();
    Arc::new(Gate {
        facts,
        allow: Notify::new(),
        end: Notify::new(),
        listens: Mutex::default(),
        refuse: AtomicBool::new(false),
        over: AtomicBool::new(false),
        stopped: AtomicBool::new(false),
        busy: AtomicBool::new(false),
        panics: AtomicUsize::new(0),
        seen: Mutex::default(),
    })
}

fn shared(open: Open, budget: usize) -> Shared {
    let settings = Settings::default();
    Shared { keeper: Arc::new(Keeper::new(settings.resume_deadline)), settings, budget, open }
}

fn idle() -> Shared {
    shared(Arc::new(|_| Box::pin(pending())), 0)
}

impl Door for Gate {
    fn facts(&self) -> &Facts {
        &self.facts
    }
    fn listen(&self, _shared: Arc<Shared>, seen: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
        Box::pin(async move {
            self.listens.lock().unwrap().push(Instant::now());
            *self.seen.lock().unwrap() = Some(seen);
            if self.panics.load(Ordering::SeqCst) > 0 {
                self.panics.fetch_sub(1, Ordering::SeqCst);
                panic!("a fault of the door");
            }
            if self.refuse.load(Ordering::SeqCst) {
                return Err(Miss::Again(Cause::Away, "Registration failed.".into()));
            }
            if self.over.load(Ordering::SeqCst) {
                return Err(Miss::Over(Cause::Expired, "The pair ended.".into()));
            }
            if self.stopped.load(Ordering::SeqCst) {
                return Err(Miss::Over(Cause::Stopped, "The owner stopped the pair.".into()));
            }
            if self.busy.load(Ordering::SeqCst) {
                return Err(Miss::Busy(Some(Duration::from_secs(40)), "HTTP 429".into()));
            }
            self.allow.notified().await;
            let service = async {
                self.end.notified().await;
                Miss::Again(Cause::Away, "The service ended.".into())
            };
            Ok(Box::pin(service) as Serving<'_>)
        })
    }
}

#[tokio::test(start_paused = true)]
async fn one_ready_retries_and_provider_counts_follow_live_doors() {
    let [a, b, c, d] = [gate("one", "A"), gate("two", "A"), gate("three", "B"), gate("four", "C")];
    c.refuse.store(true, Ordering::SeqCst);
    let (tx, mut events) = mpsc::unbounded_channel();
    let sink = move |e: Event| {
        let _ = tx.send(e);
    };
    let stand = Stand::start(vec![a.clone(), b.clone(), c.clone(), d.clone()], idle(), Arc::new(sink));
    a.allow.notify_one();
    assert!(timeout(Duration::from_secs(1), stand.ready()).await.unwrap());
    assert_eq!(stand.providers(), 1);
    let refused = &stand.doors()[2];
    let failure = Some(Miss::Again(Cause::Away, "Registration failed.".into()));
    assert_eq!((refused.state, &refused.failure), (State::Down, &failure));
    sleep(Duration::from_secs(26)).await;
    assert_eq!(a.listens.lock().unwrap().len(), 1);
    assert_eq!(d.listens.lock().unwrap().len(), 2);
    c.refuse.store(false, Ordering::SeqCst);
    for door in [&b, &c, &d] {
        door.allow.notify_one();
    }
    // The longest wait of a door that was refused.
    sleep(Duration::from_secs(45)).await;
    assert_eq!(stand.providers(), 3);
    a.end.notify_one();
    sleep(Duration::from_millis(100)).await;
    assert_eq!(stand.providers(), 3);
    b.end.notify_one();
    sleep(Duration::from_millis(100)).await;
    assert_eq!(stand.providers(), 2);
    a.allow.notify_one();
    sleep(Duration::from_secs(4)).await;
    assert_eq!(stand.providers(), 3);
    // A service that connects again by itself says so.
    let seen = d.seen.lock().unwrap().clone().unwrap();
    seen.down(Cause::Refused, "the socket ended");
    assert_eq!((stand.providers(), stand.doors()[3].state), (2, State::Down));
    assert_eq!(stand.doors()[3].failure.as_ref().map(Miss::cause), Some(Cause::Refused));
    seen.up();
    assert_eq!(stand.providers(), 3);
    let mut counts = Vec::new();
    while let Ok(e) = events.try_recv() {
        if matches!(e.kind, "way.few" | "way.enough") {
            counts.push(format!("{} {}", e.kind, e.text.split_whitespace().next().unwrap()));
        }
    }
    assert_eq!(counts.last().unwrap(), "way.enough 3");
    assert!(counts.contains(&"way.few 2".to_string()), "{counts:?}");
    timeout(Duration::from_secs(1), stand.stop()).await.unwrap();
}

/// The nodes of a relay that is gone: each one tries less and less often,
/// and no two of them in step.
#[tokio::test(start_paused = true)]
async fn doors_of_a_dead_relay_come_back_spread_and_seldom() {
    let doors: Vec<_> = (0..40).map(|n| gate(&n.to_string(), "A")).collect();
    doors.iter().for_each(|door| door.refuse.store(true, Ordering::SeqCst));
    let stand = Stand::start(doors.iter().map(|d| d.clone() as Arc<dyn Door>).collect(), idle(), Arc::new(NoEvents));
    let start = Instant::now();
    sleep(Duration::from_secs(600)).await;
    let mut second = Vec::new();
    for door in &doors {
        let listens = door.listens.lock().unwrap();
        assert!((15..=45).contains(&listens.len()), "{} tries in 10 minutes", listens.len());
        assert!(listens.windows(2).all(|w| w[1] - w[0] <= Duration::from_secs(45)), "a try each 45 s at least");
        second.push(listens[5] - start);
    }
    second.sort();
    assert!(second[39] - second[0] > Duration::from_secs(5), "the sixth tries come in one wave");
    stand.stop().await;
}

/// A door whose pair ended is tried seldom, is shown so, and stands at once
/// with a new pair.
#[tokio::test(start_paused = true)]
async fn a_door_whose_pair_ended_rests_and_is_not_dropped() {
    let door = gate("one", "A");
    door.over.store(true, Ordering::SeqCst);
    let stand = Stand::start(vec![door.clone()], idle(), Arc::new(NoEvents));
    sleep(Duration::from_secs(29)).await;
    let count = || door.listens.lock().unwrap().len();
    assert_eq!(count(), 1);
    let shown = stand.doors().remove(0);
    assert_eq!((shown.state, shown.failure), (State::Down, Some(Miss::Over(Cause::Expired, "The pair ended.".into()))));
    assert!(shown.next_try.unwrap() > Instant::now());
    sleep(Duration::from_secs(24 * 3600)).await;
    assert!((60..=200).contains(&count()), "{} tries in a day", count());
    door.over.store(false, Ordering::SeqCst);
    door.allow.notify_one();
    stand.renew("one");
    assert!(timeout(Duration::from_secs(1), stand.ready()).await.expect("the door stands at once"));
    let shown = stand.doors().remove(0);
    assert_eq!((shown.state, shown.failure, shown.next_try), (State::Up, None, None));
}

/// The owner stops the pair of one door: each door closes, the ones that serve,
/// wait or register too, and none comes back, also not for a new pair.
#[tokio::test(start_paused = true)]
async fn a_stop_of_the_pair_of_one_door_closes_each_door() {
    let [relay, derp, iroh, waits] = [gate("relay", "A"), gate("derp", "B"), gate("iroh", "C"), gate("waits", "D")];
    waits.refuse.store(true, Ordering::SeqCst);
    let doors: Vec<Arc<dyn Door>> = vec![relay.clone(), derp.clone(), iroh.clone(), waits.clone()];
    let stand = Stand::start(doors, idle(), Arc::new(NoEvents));
    [&relay, &derp].iter().for_each(|door| door.allow.notify_one());
    sleep(Duration::from_secs(5)).await;
    assert_eq!(stand.providers(), 2);
    assert!(timeout(Duration::from_secs(60), stand.stopped()).await.is_err(), "no stop yet");
    relay.stopped.store(true, Ordering::SeqCst);
    relay.end.notify_one();
    timeout(Duration::from_secs(10), stand.stopped()).await.expect("each door closes");
    let listens = || [&relay, &derp, &iroh, &waits].map(|door| door.listens.lock().unwrap().len());
    let before = listens();
    for door in stand.doors() {
        assert!(matches!(door.failure, Some(Miss::Over(Cause::Stopped, _))), "{door:?}");
        assert_eq!((door.state, door.next_try), (State::Down, None), "{door:?}");
    }
    assert_eq!(stand.providers(), 0);
    stand.renew("relay");
    [&relay, &derp, &iroh, &waits].iter().for_each(|door| door.allow.notify_one());
    sleep(Duration::from_secs(24 * 3600)).await;
    assert_eq!(listens(), before, "a door came back");
    assert!(!stand.ready().await);
    stand.stop().await;
}

/// A door of a busy server waits the time that the server named.
#[tokio::test(start_paused = true)]
async fn a_door_of_a_busy_server_waits_as_asked() {
    let door = gate("one", "A");
    door.busy.store(true, Ordering::SeqCst);
    let stand = Stand::start(vec![door.clone()], idle(), Arc::new(NoEvents));
    sleep(Duration::from_secs(1)).await;
    stand.renew("one");
    sleep(Duration::from_secs(38)).await;
    assert_eq!(door.listens.lock().unwrap().len(), 1);
    assert_eq!(stand.doors()[0].failure.as_ref().map(Miss::cause), Some(Cause::Busy));
    sleep(Duration::from_secs(2)).await;
    assert_eq!(door.listens.lock().unwrap().len(), 2);
}

#[tokio::test(start_paused = true)]
async fn a_door_that_panics_is_tried_again() {
    let door = gate("one", "A");
    door.panics.store(2, Ordering::SeqCst);
    door.allow.notify_one();
    let stand = Stand::start(vec![door.clone()], idle(), Arc::new(NoEvents));
    assert!(timeout(Duration::from_secs(10), stand.ready()).await.expect("the door stands"));
    assert_eq!(door.listens.lock().unwrap().len(), 3);
    assert!(!Stand::start(vec![], idle(), Arc::new(NoEvents)).ready().await);
}

/// A client with no key holds no part of the budget, and a session that no
/// client resumes goes at its deadline, on each door.
#[tokio::test(start_paused = true)]
async fn a_session_counts_once_it_is_let_in_and_goes_at_its_deadline() {
    let each = Settings::default().replay_capacity;
    let (admits, mut opened) = mpsc::unbounded_channel::<(Admit, Pipe)>();
    let open: Open = Arc::new(move |admit| {
        let (app, target) = pipe::pair(1024);
        admits.send((admit, target)).ok().unwrap();
        Box::pin(async move { Ok(app) })
    });
    let shared = shared(open, each);
    let keeper = shared.keeper.clone();
    let taken: Arc<Mutex<Option<Arc<Shared>>>> = Arc::default();
    struct Keep(Facts, Arc<Mutex<Option<Arc<Shared>>>>);
    impl Door for Keep {
        fn facts(&self) -> &Facts {
            &self.0
        }
        fn listen(&self, shared: Arc<Shared>, _: Seen) -> BoxFuture<'_, Result<Serving<'_>, Miss>> {
            *self.1.lock().unwrap() = Some(shared);
            Box::pin(async { Ok(Box::pin(pending()) as Serving<'_>) })
        }
    }
    let door = Keep(support::facts("one", 0, false), taken.clone());
    let stand = Stand::start(vec![Arc::new(door)], shared, Arc::new(NoEvents));
    assert!(stand.ready().await);
    let shared = taken.lock().unwrap().clone().unwrap();
    let visit = async || {
        let (link, far) = pipe::pair(1 << 16);
        let served = shared.clone();
        let settings = Settings { features: &["replay.v1"], ..shared.settings };
        tokio::spawn(async move { served.serve(far, "a link".into(), settings).await });
        client::start(link, Ask::New, Settings::default(), &mut OsEntropy).await.unwrap()
    };
    let _stranger = visit().await;
    let (_, _target) = opened.recv().await.unwrap();
    assert_eq!(keeper.census(each).held, 0);
    let guest = visit().await;
    let named = &guest.established().unwrap().features;
    assert!(named.iter().any(|name| name == "heartbeat.v1"), "each door names the features of all: {named:?}");
    let (admit, _target) = opened.recv().await.unwrap();
    assert!(admit(), "the stranger holds the room of the guest");
    assert_eq!(keeper.census(each).held, each);
    drop((guest, _stranger));
    sleep(shared.settings.resume_deadline + Duration::from_secs(30)).await;
    assert_eq!(keeper.kept(), 0);
}
