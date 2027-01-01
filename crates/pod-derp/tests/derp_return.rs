//! A real session through two DERP servers in memory. Time runs on Tokio's clock.
mod common;
use common::echo;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pod_core::Event;
use pod_core::backoff::{RetryWake, with_retry_wake};
use pod_core::entropy::OsEntropy;
use pod_derp::dial::Dial;
use pod_derp::far::{self, Roam};
use pod_derp::standin::StandIn;
use pod_derp::{Dialer, Names, Node, Secret, Server, Ticket};
use pod_identity::PublicKey;
use pod_session::{Ask, Settings, client, keep::Keeper};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, sleep, timeout};

const SECOND: Duration = Duration::from_secs(1);

struct Road {
    home: Arc<StandIn>,
    away: Arc<StandIn>,
    dials: mpsc::UnboundedReceiver<Instant>,
    dial: Dial,
    ticket: Ticket,
    other: Server,
    moved: mpsc::UnboundedReceiver<Server>,
    events: mpsc::UnboundedReceiver<&'static str>,
    task: tokio::task::JoinHandle<()>,
    /// The other servers hang, in place of a refusal.
    hang: Arc<AtomicBool>,
    /// Ends the pause of the node between two tries.
    back: Arc<Notify>,
}

impl Drop for Road {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Road {
    async fn start(pinned: bool) -> Self {
        let mut fleet = pod_derp::servers::fleet_with(true);
        fleet[0] = Server::parse("first.test").unwrap();
        Self::between(fleet, 0, 9, pinned).await
    }

    /// A node at the server `from` of `fleet`, where `to` alone takes it after.
    async fn between(fleet: Vec<Server>, from: usize, to: usize, pinned: bool) -> Self {
        let (home, away) = (StandIn::new(0), StandIn::new(0));
        let (server, other) = (fleet[from].clone(), fleet[to].clone());
        let (probe, dials) = mpsc::unbounded_channel();
        let hang = Arc::new(AtomicBool::new(false));
        let dial: Dial = {
            let (dest, hang) = (other.clone(), hang.clone());
            let (home, away, first) = (home.clone(), away.clone(), server.clone());
            Arc::new(move |s| {
                let io = if *s == first {
                    let _ = probe.send(Instant::now());
                    home.connect()
                } else if *s == dest {
                    away.connect()
                } else if hang.load(Ordering::SeqCst) {
                    return Box::pin(std::future::pending());
                } else {
                    return Box::pin(async {
                        Err(pod_core::Failure::new(pod_core::Stage::Connect, pod_core::Class::Unavailable, "offline"))
                    });
                };
                Box::pin(async move { Ok(io) })
            })
        };
        let (tx, events) = mpsc::unbounded_channel();
        let node = Node {
            secret: Arc::new(Secret::random(&mut OsEntropy).unwrap()),
            server: server.clone(),
            dial: dial.clone(),
            names: Names::default(),
            events: Arc::new(move |e: Event| {
                let _ = tx.send(e.kind);
            }),
        };
        let first = far::connect(&node).await.unwrap();
        let ticket = Ticket { node: PublicKey([0; 32]), derp: first.key(), server: server.clone() };
        let (changes, moved) = mpsc::unbounded_channel();
        let servers = if pinned { vec![server.clone()] } else { fleet };
        let roam = Roam::reporting(servers, server.clone(), move |event| {
            assert_eq!(event.home, event.server == server);
            let _ = changes.send(event.server);
        });
        let settings = Settings { features: pod_derp::FEATURES, ..Settings::default() };
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let back = Arc::new(Notify::new());
        let wake: RetryWake = {
            let back = back.clone();
            Arc::new(move |usual| {
                let back = back.clone();
                Box::pin(async move {
                    let _ = timeout(usual, back.notified()).await;
                })
            })
        };
        let serving = far::serve_roaming(node, roam, Some(first), settings, 64 << 20, echo, keeper);
        let task = tokio::spawn(with_retry_wake(wake, serving));
        Self { home, away, dials, dial, ticket, other, moved, events, task, hang, back }
    }

    fn down(&self) {
        self.home.refuses.store(true, Ordering::SeqCst);
        self.home.cut(&self.ticket.derp.0);
    }

    async fn leave(&mut self) {
        self.down();
        let at = timeout(20 * SECOND, self.moved.recv()).await.unwrap().unwrap();
        assert_eq!(at, self.other);
    }

    async fn session(&self) -> DuplexStream {
        let dialer = Dialer::with_servers(
            &self.ticket,
            vec![self.other.clone()],
            self.dial.clone(),
            Arc::new(|_: Event| {}),
            Names::default(),
        )
        .unwrap();
        let link = dialer.link().await.unwrap();
        let client = client::start(
            link,
            Ask::New,
            Settings { features: pod_derp::FEATURES, ..Settings::default() },
            &mut OsEntropy,
        )
        .await
        .unwrap();
        let (user, app) = tokio::io::duplex(8192);
        tokio::spawn(async move {
            client.run(app).await;
            dialer.close().await;
        });
        user
    }
}

async fn exchange(app: &mut DuplexStream, byte: u8) {
    let out: Vec<u8> = (0..4096).map(|i| byte.wrapping_add(i as u8)).collect();
    let mut back = vec![0; out.len()];
    timeout(3 * SECOND, async {
        app.write_all(&out).await.unwrap();
        app.read_exact(&mut back).await.unwrap();
    })
    .await
    .unwrap();
    assert_eq!(back, out);
}

#[tokio::test(start_paused = true)]
async fn a_return_keeps_the_session_and_accepts_another_on_the_old_connection() {
    let mut road = Road::start(false).await;
    road.leave().await;
    road.home.refuses.store(false, Ordering::SeqCst);
    let at = Instant::now();
    let mut session = road.session().await;
    exchange(&mut session, 11).await;
    let first = timeout(41 * SECOND, road.moved.recv()).await.unwrap().unwrap();
    assert_eq!(first, road.ticket.server);
    assert!((25 * SECOND..=41 * SECOND).contains(&at.elapsed()), "{:?}", at.elapsed());
    assert!(std::iter::from_fn(|| road.events.try_recv().ok()).any(|kind| kind == far::RETURNED));
    exchange(&mut session, 37).await;
    let mut second = road.session().await;
    exchange(&mut second, 95).await;
    // Both links must survive the end of probation.
    assert!(timeout(31 * SECOND, road.moved.recv()).await.is_err());
    exchange(&mut session, 41).await;
    exchange(&mut second, 97).await;
    drop((session, second));
    timeout(30 * SECOND, async {
        while road.away.connected() != 0 {
            sleep(SECOND / 10).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test(start_paused = true)]
async fn ten_home_outages_limit_the_number_of_returns() {
    let mut road = Road::start(false).await;
    road.leave().await;
    for _ in 0..2 {
        road.home.refuses.store(false, Ordering::SeqCst);
        assert_eq!(timeout(41 * SECOND, road.moved.recv()).await.unwrap().unwrap(), road.ticket.server);
        road.leave().await;
    }
    road.home.refuses.store(false, Ordering::SeqCst);
    sleep(29 * SECOND).await;
    assert_eq!(road.home.connected(), 0, "two short returns extend the pause before the next login");
    // Eight more outages, each after 15 seconds up. Three failed reconnects fit in the down time.
    for _ in 0..8 {
        road.home.refuses.store(false, Ordering::SeqCst);
        sleep(15 * SECOND).await;
        road.down();
        sleep(18 * SECOND).await;
    }
    let returns = 2 + std::iter::from_fn(|| road.moved.try_recv().ok()).filter(|s| *s == road.ticket.server).count();
    assert!(returns <= 4, "{returns} returns");
}

#[tokio::test(start_paused = true)]
async fn a_pinned_node_reconnects_without_a_move() {
    let mut road = Road::start(true).await;
    road.down();
    sleep(80 * SECOND).await;
    road.home.refuses.store(false, Ordering::SeqCst);
    sleep(50 * SECOND).await;
    assert_eq!(road.home.connected(), 1);
    assert_eq!(road.away.logins.load(Ordering::SeqCst), 0);
    assert!(road.moved.try_recv().is_err());
}

#[tokio::test(start_paused = true)]
async fn a_failed_probe_grows_the_pause_up_to_five_minutes() {
    let mut road = Road::start(false).await;
    road.leave().await;
    while road.dials.try_recv().is_ok() {}
    let mut last = Instant::now();
    for max in [30, 60, 120, 240, 300, 300] {
        let probe = timeout((max + 1) * SECOND, road.dials.recv()).await.unwrap().unwrap();
        let delay = probe - last;
        assert!(delay >= (max * SECOND) / 2 && delay <= max * SECOND + Duration::from_millis(2), "{delay:?}");
        last = probe;
    }
}

#[tokio::test(start_paused = true)]
async fn stranded_node_tries_home_before_due() {
    let mut r = Road::start(false).await;
    r.leave().await;
    r.home.refuses.store(false, Ordering::SeqCst);
    r.away.refuses.store(true, Ordering::SeqCst);
    r.away.cut(&r.ticket.derp.0);
    assert_eq!(timeout(24 * SECOND, r.moved.recv()).await.unwrap(), Some(r.ticket.server.clone()));
}

/// The list has 96 other servers, and each one hangs.
#[tokio::test(start_paused = true)]
async fn a_stranded_node_tries_home_between_servers_that_hang() {
    for left in [true, false] {
        let mut r = Road::start(false).await;
        if left {
            r.leave().await;
        }
        r.hang.store(true, Ordering::SeqCst);
        r.away.refuses.store(true, Ordering::SeqCst);
        if left {
            r.away.cut(&r.ticket.derp.0);
        } else {
            r.down();
        }
        // The three tries of the server that it had take 11 s at most.
        sleep(12 * SECOND).await;
        r.home.refuses.store(false, Ordering::SeqCst);
        let at = Instant::now();
        while r.home.connected() == 0 {
            assert!(at.elapsed() < 45 * SECOND, "left: {left}");
            sleep(SECOND / 10).await;
        }
        eprintln!("left {left}: home {:?} after it came back", at.elapsed());
        sleep(SECOND).await;
        assert_eq!(r.moved.try_recv().ok(), left.then(|| r.ticket.server.clone()), "a move is said, a stay is not");
    }
}

#[tokio::test(start_paused = true)]
async fn losing_the_alternate_keeps_the_trial_login() {
    let mut r = Road::start(false).await;
    r.leave().await;
    while r.dials.try_recv().is_ok() {}
    r.home.refuses.store(false, Ordering::SeqCst);
    r.dials.recv().await.unwrap();
    sleep(SECOND).await;
    r.away.cut(&r.ticket.derp.0);
    assert_eq!(timeout(2 * SECOND, r.moved.recv()).await.unwrap(), Some(r.ticket.server.clone()));
    assert_eq!(r.home.logins.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn no_return_without_a_fresh_pong() {
    let mut r = Road::start(false).await;
    r.leave().await;
    r.home.refuses.store(false, Ordering::SeqCst);
    while r.dials.try_recv().is_ok() {}
    r.dials.recv().await.unwrap();
    sleep(SECOND).await;
    r.home.mute_pong.store(true, Ordering::SeqCst);
    assert!(timeout(15 * SECOND, r.moved.recv()).await.is_err());
    assert_eq!(r.away.connected(), 1);
}

#[tokio::test(start_paused = true)]
async fn a_slow_pong_is_still_a_home() {
    let mut r = Road::start(false).await;
    r.leave().await;
    r.home.pong_delay_ms.store(8000, Ordering::SeqCst);
    r.home.refuses.store(false, Ordering::SeqCst);
    // The first pause, the trial and the pong.
    assert_eq!(timeout(49 * SECOND, r.moved.recv()).await.unwrap(), Some(r.ticket.server.clone()));
}

#[tokio::test(start_paused = true)]
async fn old_ticket_finds_tenth_during_both_outages() {
    for seconds in [80, 240] {
        let mut r = Road::start(false).await;
        let start = Instant::now();
        r.leave().await;
        let mut fleet = pod_derp::servers::fleet_with(true);
        fleet[0] = r.ticket.server.clone();
        fleet[9] = r.other.clone();
        let (away, home, other, first) = (r.away.clone(), r.home.clone(), r.other.clone(), r.ticket.server.clone());
        away.ack_delay_ms.store(1600, Ordering::SeqCst);
        let dial: Dial = Arc::new(move |s| {
            let relay = if *s == other {
                away.clone()
            } else if *s == first {
                home.clone()
            } else {
                StandIn::new(0)
            };
            relay.dial()(s)
        });
        let d = Dialer::with_servers(&r.ticket, fleet, dial, Arc::new(|_: Event| {}), Names::default()).unwrap();
        tokio::time::sleep_until(start + (seconds - 15) * SECOND).await;
        let at = Instant::now();
        let _link = d.link_within(15 * SECOND).await.unwrap();
        assert_eq!(d.server().await, Some(r.other.clone()));
        assert!((Duration::from_millis(1600)..15 * SECOND).contains(&at.elapsed()));
        eprintln!("outage {seconds} s, link {:?}", at.elapsed());
        tokio::time::sleep_until(start + seconds * SECOND).await;
        while r.dials.try_recv().is_ok() {}
        r.home.refuses.store(false, Ordering::SeqCst);
        let probe = timeout(301 * SECOND, r.dials.recv()).await.unwrap().unwrap();
        assert_eq!(timeout(11 * SECOND, r.moved.recv()).await.unwrap(), Some(r.ticket.server.clone()));
        assert!(probe.elapsed() >= 10 * SECOND);
    }
}

/// A node moves in the order of the list, so a home of the main fleet sends
/// it to tailcat's first server: its client looks there first.
#[tokio::test(start_paused = true)]
async fn one_search_with_an_old_ticket_of_the_main_fleet_finds_the_node_at_tailcat() {
    let fleet = pod_derp::servers::fleet_with(true);
    let mut r = Road::between(fleet.clone(), 20, 0, false).await;
    r.leave().await;
    let (away, tailcat) = (r.away.clone(), fleet[0].clone());
    let dial: Dial = Arc::new(move |s| if *s == tailcat { away.clone() } else { StandIn::new(0) }.dial()(s));
    let d = Dialer::new(&r.ticket, &fleet, dial, Arc::new(|_: Event| {}), Names::default()).unwrap();
    let _link = d.link_within(2 * SECOND).await.unwrap();
    assert_eq!(d.server().await, Some(fleet[0].clone()));
}

#[tokio::test(start_paused = true)]
async fn one_mib_in_flight_across_promotion() {
    let mut r = Road::start(false).await;
    r.leave().await;
    let session = r.session().await;
    while r.dials.try_recv().is_ok() {}
    r.home.refuses.store(false, Ordering::SeqCst);
    r.dials.recv().await.unwrap();
    let (mut read, mut write) = tokio::io::split(session);
    let bytes: Vec<_> = (0u32..1 << 18).flat_map(u32::to_be_bytes).collect();
    let mut back = vec![0; bytes.len()];
    let send = async {
        for chunk in bytes.chunks(8192) {
            write.write_all(chunk).await.unwrap();
            sleep(Duration::from_millis(100)).await;
        }
        write.write_all(b"end").await.unwrap();
    };
    let receive = async {
        read.read_exact(&mut back).await.unwrap();
        let mut end = [0; 3];
        read.read_exact(&mut end).await.unwrap();
        assert_eq!(&end, b"end");
    };
    let at = Instant::now();
    timeout(25 * SECOND, async {
        tokio::join!(send, receive, async {
            assert_eq!(r.moved.recv().await, Some(r.ticket.server.clone()));
            assert!((10 * SECOND..11 * SECOND).contains(&at.elapsed()));
        });
    })
    .await
    .unwrap();
    assert!(back == bytes);
}

/// The network of the host is back in the middle of a long pause: the program ends
/// the pause, and the node is at its server at once.
#[tokio::test(start_paused = true)]
async fn a_pause_that_the_program_ends_brings_the_node_back_at_once() {
    let mut road = Road::start(true).await;
    road.down();
    sleep(200 * SECOND).await;
    while road.dials.try_recv().is_ok() {}
    // This try fails too: the pause after it is 15 s or more.
    road.dials.recv().await.unwrap();
    sleep(SECOND).await;
    road.home.refuses.store(false, Ordering::SeqCst);
    assert!(timeout(5 * SECOND, road.dials.recv()).await.is_err(), "no try in the pause");
    road.back.notify_waiters();
    timeout(SECOND, road.dials.recv()).await.expect("a try at once").unwrap();
    exchange_at_home(&road).await;
}

/// A session over the first server.
async fn exchange_at_home(road: &Road) {
    let servers = vec![road.ticket.server.clone()];
    let dialer =
        Dialer::with_servers(&road.ticket, servers, road.dial.clone(), Arc::new(|_: Event| {}), Names::default());
    let link = timeout(5 * SECOND, dialer.unwrap().link()).await.expect("in time");
    assert!(link.is_ok(), "the node is at its server");
}

#[tokio::test(start_paused = true)]
async fn trial_data() {
    let mut r = Road::start(false).await;
    r.leave().await;
    while r.dials.try_recv().is_ok() {}
    r.home.mute_pong.store(true, Ordering::SeqCst);
    r.home.refuses.store(false, Ordering::SeqCst);
    r.dials.recv().await.unwrap();
    let mut away = r.session().await;
    exchange(&mut away, 3).await;
    r.other = r.ticket.server.clone();
    let mut home = r.session().await;
    exchange(&mut home, 4).await;
    // The trial waits ten seconds, then ten more for its own pong.
    assert!(timeout(21 * SECOND, r.moved.recv()).await.is_err());
    exchange(&mut away, 5).await;
    exchange(&mut home, 6).await;
    let setup = pod_derp::conn::Setup {
        secret: Arc::new(Secret::random(&mut OsEntropy).unwrap()),
        serves: false,
        events: Arc::new(|_: Event| {}),
        names: Names::default(),
    };
    let peer = pod_derp::Conn::start(r.ticket.server.clone(), r.home.connect(), setup).await.unwrap();
    let link = peer.open_link(r.ticket.derp, &mut OsEntropy).unwrap();
    assert!(timeout(SECOND, link.opened()).await.unwrap().is_err());
    let logins = r.home.logins.load(Ordering::SeqCst);
    r.home.mute_pong.store(false, Ordering::SeqCst);
    assert_eq!(timeout(72 * SECOND, r.moved.recv()).await.unwrap(), Some(r.ticket.server.clone()));
    assert_eq!(r.home.logins.load(Ordering::SeqCst), logins);
    exchange(&mut home, 7).await;
    let link = peer.open_link(r.ticket.derp, &mut OsEntropy).unwrap();
    timeout(SECOND, link.opened()).await.unwrap().unwrap();
    peer.close();
}

#[tokio::test(start_paused = true)]
async fn a_short_return_uses_the_idle_alternate_at_once() {
    let mut road = Road::start(false).await;
    road.leave().await;
    road.home.refuses.store(false, Ordering::SeqCst);
    assert_eq!(timeout(42 * SECOND, road.moved.recv()).await.unwrap(), Some(road.ticket.server.clone()));
    let logins = road.away.logins.load(Ordering::SeqCst);
    assert!(timeout(29 * SECOND, road.moved.recv()).await.is_err());
    assert_eq!(road.away.connected(), 1);
    road.down();
    assert_eq!(timeout(SECOND, road.moved.recv()).await.unwrap(), Some(road.other.clone()));
    assert_eq!(road.away.logins.load(Ordering::SeqCst), logins);
    exchange(&mut road.session().await, 8).await;
}

#[tokio::test(start_paused = true)]
async fn an_idle_alternate_leaves_after_thirty_seconds() {
    let mut road = Road::start(false).await;
    road.leave().await;
    road.home.refuses.store(false, Ordering::SeqCst);
    assert_eq!(timeout(42 * SECOND, road.moved.recv()).await.unwrap(), Some(road.ticket.server.clone()));
    assert!(timeout(29 * SECOND, road.moved.recv()).await.is_err());
    assert_eq!(road.away.connected(), 1);
    assert!(timeout(2 * SECOND, road.moved.recv()).await.is_err());
    assert_eq!(road.away.connected(), 0);
}
