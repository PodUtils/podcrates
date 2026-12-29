//! A real session through two DERP servers in memory. Time runs on Tokio's clock.
mod common;
use common::echo;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use pod_core::Event;
use pod_core::entropy::OsEntropy;
use pod_derp::dial::Dial;
use pod_derp::far::{self, Roam};
use pod_derp::standin::StandIn;
use pod_derp::{Dialer, Names, Node, Secret, Server, Ticket};
use pod_identity::PublicKey;
use pod_session::{Ask, Settings, client, keep::Keeper};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::mpsc;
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
}

impl Drop for Road {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl Road {
    async fn start(pinned: bool) -> Self {
        let (home, away) = (StandIn::new(0), StandIn::new(0));
        let server = Server::parse("first.test").unwrap();
        let other = Server::parse("away.test").unwrap();
        let (probe, dials) = mpsc::unbounded_channel();
        let dial: Dial = {
            let (home, away, first) = (home.clone(), away.clone(), server.clone());
            Arc::new(move |s| {
                let io = if *s == first {
                    let _ = probe.send(Instant::now());
                    home.connect()
                } else {
                    away.connect()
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
        let servers = if pinned { vec![server] } else { vec![server, other.clone()] };
        let roam = Roam {
            servers,
            moved: Arc::new(move |s| {
                let _ = changes.send(s.clone());
            }),
        };
        let settings = Settings { features: pod_derp::FEATURES, ..Settings::default() };
        let keeper = Arc::new(Keeper::new(settings.resume_deadline));
        let task = tokio::spawn(far::serve_roaming(node, roam, Some(first), settings, 64 << 20, echo, keeper));
        Self { home, away, dials, dial, ticket, other, moved, events, task }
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
    assert!((38 * SECOND..=41 * SECOND).contains(&at.elapsed()), "{:?}", at.elapsed());
    assert!(std::iter::from_fn(|| road.events.try_recv().ok()).any(|kind| kind == far::RETURNED));
    exchange(&mut session, 37).await;
    let mut second = road.session().await;
    exchange(&mut second, 95).await;
    drop((session, second));
    sleep(30 * SECOND).await;
    assert_eq!(road.away.connected(), 0);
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
    sleep(52 * SECOND).await;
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
        assert!(delay >= (max * SECOND) * 95 / 100 && delay <= max * SECOND + Duration::from_millis(2), "{delay:?}");
        last = probe;
    }
}
