//! What a search of `Dialer::link` costs over lines with a round trip, on
//! Tokio's clock: its logins at each server and its time. A server that does
//! not hold the node is silent, as Tailscale's are.

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::line;
use pod_core::entropy::OsEntropy;
use pod_core::{Class, Event, Failure, Stage};
use pod_derp::client::DEFAULT_MAX_SERVERS;
use pod_derp::conn::Setup;
use pod_derp::dial::Dial;
use pod_derp::standin::StandIn;
use pod_derp::{Conn, Dialer, Key, Names, Secret, Server, Ticket};
use pod_identity::PublicKey;
use tokio::time::{Instant, sleep};

const SECOND: Duration = Duration::from_secs(1);
const BOUND: Duration = Duration::from_secs(15);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The default list with a stand-in for each server, a line of one round
/// trip to them all, and a client whose ticket names the first.
struct World {
    servers: Vec<Server>,
    fleet: Vec<Arc<StandIn>>,
    trip: Arc<Mutex<Duration>>,
    /// Cuts the lines that are there, not the ones made after.
    lost: Arc<Mutex<Arc<AtomicBool>>>,
    secret: Arc<Secret>,
    dialer: Dialer,
}

impl World {
    /// `before`: the round trips of a dial before the upgrade, two for TCP
    /// and TLS, three through a CONNECT proxy.
    fn new(trip: Duration, before: u32) -> World {
        let servers = pod_derp::servers::fleet_with(true);
        let fleet: Vec<_> = servers.iter().map(|_| StandIn::new(0)).collect();
        let trip = Arc::new(Mutex::new(trip));
        let lost: Arc<Mutex<Arc<AtomicBool>>> = Arc::default();
        let dial: Dial = {
            let (servers, fleet, trip, lost) = (servers.clone(), fleet.clone(), trip.clone(), lost.clone());
            Arc::new(move |server| {
                let relay = fleet[servers.iter().position(|s| s == server).unwrap()].clone();
                let (trip, lost) = (*trip.lock().unwrap(), lost.lock().unwrap().clone());
                Box::pin(async move {
                    sleep(trip * before).await;
                    Ok(line(relay.connect(), trip, lost))
                })
            })
        };
        let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
        let ticket = Ticket { node: PublicKey([0; 32]), derp: secret.public(), server: servers[0].clone() };
        let dialer = Dialer::new(&ticket, &servers, dial, Arc::new(|_: Event| {}), Names::default()).unwrap();
        World { servers, fleet, trip, lost, secret, dialer: dialer.with_bound(BOUND) }
    }

    /// The node at the server of `place`, from 1 on, on a round trip of 50 ms.
    async fn node(&self, place: usize) -> Conn {
        let setup = Setup {
            secret: self.secret.clone(),
            serves: true,
            events: Arc::new(|_: Event| {}),
            names: Names::default(),
        };
        let io = line(self.fleet[place - 1].connect(), ms(50), Arc::default());
        let node = Conn::start(self.servers[place - 1].clone(), io, setup).await.unwrap();
        self.fleet[place - 1].logins.store(0, Ordering::SeqCst);
        node
    }

    fn logins(&self) -> Vec<usize> {
        self.fleet.iter().map(|s| s.logins.load(Ordering::SeqCst)).collect()
    }

    fn total(&self) -> usize {
        self.logins().iter().sum()
    }

    /// Each connection of now dies, and nobody hears of it.
    fn cut_in_silence(&self) {
        std::mem::take(&mut *self.lost.lock().unwrap()).store(true, Ordering::SeqCst);
    }
}

#[tokio::test(start_paused = true)]
async fn a_client_of_a_node_that_is_off_logs_in_once_at_each_server_of_every_search() {
    let world = World::new(ms(50), 2);
    let start = Instant::now();
    let mut searches = 0;
    // As the resumable layer calls it.
    while start.elapsed() < 600 * SECOND {
        world.dialer.link().await.map(drop).unwrap_err();
        searches += 1;
        sleep(pod_core::backoff::backoff(searches)).await;
    }
    let logins = world.logins();
    let (fixed, rest) = logins.split_at(5);
    let most = *rest.iter().max().unwrap();
    eprintln!("{searches} searches in 10 minutes: {fixed:?}, then at most {most}, {} in all", world.total());
    assert_eq!(fixed, [1; 5]);
    assert!(most <= 3 && searches >= 10, "{logins:?}");
    sleep(121 * SECOND).await;
    assert_eq!(world.fleet.iter().map(|s| s.connected()).sum::<usize>(), 0, "nobody looks for the node");
}

#[tokio::test(start_paused = true)]
async fn a_node_at_home_costs_one_login() {
    for (trip, before) in [(50, 2), (400, 2), (400, 3), (1500, 2)] {
        let world = World::new(ms(trip), before);
        let _node = world.node(1).await;
        let start = Instant::now();
        let _link = world.dialer.link().await.unwrap();
        eprintln!("round trip {trip} ms, {before} before: at home in {:?}, {} logins", start.elapsed(), world.total());
        if trip <= 400 {
            assert_eq!(world.total(), 1);
        }
        assert_eq!(world.dialer.server().await, Some(world.servers[0].clone()));
    }
}

#[tokio::test(start_paused = true)]
async fn a_moved_node_is_found_in_the_bound_at_each_place_of_the_default() {
    for (trip, before) in [(50, 2), (400, 2), (1500, 2), (1500, 3)] {
        for place in [2, 5, 10, DEFAULT_MAX_SERVERS] {
            let world = World::new(ms(trip), before);
            let _node = world.node(place).await;
            let start = Instant::now();
            let link = world.dialer.link().await;
            let took = start.elapsed();
            eprintln!("round trip {trip} ms, {before} before, place {place}: {took:?}, {} logins", world.total());
            link.unwrap_or_else(|why| panic!("round trip {trip} ms, {before} before, place {place}: {why}"));
        }
    }
}

/// A server past the reach of one search, which only its memory gives.
#[tokio::test(start_paused = true)]
async fn the_last_known_server_is_reached_on_a_slow_line() {
    let world = World::new(ms(50), 2);
    let (place, server) = (60, world.servers[59].clone());
    let node = world.node(place).await;
    let there = server.clone();
    let World { fleet, trip, dialer, .. } = world;
    let dialer = dialer.with_hint({
        let first = AtomicBool::new(true);
        move || std::future::ready(first.swap(false, Ordering::SeqCst).then(|| there.clone()))
    });
    drop(dialer.link().await.unwrap());
    fleet[place - 1].cut(&dialer.key().0);
    sleep(SECOND).await;
    assert_eq!(dialer.server().await, None);
    *trip.lock().unwrap() = ms(1500);
    let start = Instant::now();
    let _link = dialer.link().await.unwrap();
    eprintln!("round trip 1500 ms: the last-known server in {:?}", start.elapsed());
    assert_eq!(dialer.server().await, Some(server));
    drop(node);
}

/// A kept connection that died in silence is not a server without the node.
#[tokio::test(start_paused = true)]
async fn a_kept_connection_that_died_is_replaced_in_the_same_search() {
    let world = World::new(ms(400), 2);
    world.dialer.link().await.map(drop).unwrap_err();
    assert_eq!(world.fleet[0].connected(), 1, "the login at home stays");
    world.cut_in_silence();
    let _node = world.node(1).await;
    let start = Instant::now();
    let _link = world.dialer.link().await.unwrap();
    eprintln!("a dead login at home: found in {:?}", start.elapsed());
    assert!(start.elapsed() < 5 * SECOND, "{:?}", start.elapsed());
    assert_eq!(world.dialer.server().await, Some(world.servers[0].clone()));
}

/// The caller reads what to repair: the proxy, the clock or the DNS.
#[tokio::test(start_paused = true)]
async fn each_cause_is_in_the_line_once() {
    let causes = ["the proxy refused CONNECT: 403", "the certificate expired", "the name does not resolve"];
    let dial: Dial = Arc::new(move |server| {
        let at = usize::from(server.host.as_bytes()[1] - b'0');
        // From the seventh on each has its own cause. The name of the server is in the words.
        let text = match at {
            0..6 => format!("{server}: {} ({})", causes[at % 3], server.authority()),
            _ => format!("{server}: cause {at}"),
        };
        Box::pin(async move { Err(Failure::new(Stage::Connect, Class::NotFound, text)) })
    });
    for (count, more) in [(6, 0), (7, 0), (9, 2)] {
        let servers: Vec<_> = (0..count).map(|n| Server::new(&format!("s{n}.test"), 443).unwrap()).collect();
        let ticket = Ticket { node: PublicKey([0; 32]), derp: Key([0x42; 32]), server: servers[0].clone() };
        let dialer =
            Dialer::with_servers(&ticket, servers, dial.clone(), Arc::new(|_: Event| {}), Names::default()).unwrap();
        let why = dialer.link().await.map(drop).unwrap_err();
        eprintln!("{why}");
        assert_eq!(why.class, Class::Unavailable, "a name that is not found is no node that is not there");
        for cause in causes {
            assert_eq!(why.text().matches(cause).count(), 1, "{cause}: {why}");
        }
        assert!(why.text().contains("2 servers (s0.test, s3.test): the proxy refused CONNECT"), "{why}");
        assert!(!why.text().contains("offline"), "no server was there to ask: {why}");
        assert_eq!(why.text().contains(&format!("{more} more for other reasons")), more > 0, "{why}");
    }
}
