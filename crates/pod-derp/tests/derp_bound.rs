//! The attempt of `Dialer::link` across its servers, through stand-in DERP
//! servers in memory: a bound for the whole attempt that a silent fleet
//! cannot pass, an event for each server that the attempt missed, and a
//! `NOT_HERE` of the ticket's own server that starts the other attempts.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::entropy::OsEntropy;
use pod_core::{Class, Event, Failure, Stage};
use pod_derp::client::MISSED;
use pod_derp::conn::Setup;
use pod_derp::dial::{Dial, Dialing};
use pod_derp::link::OPEN_LIMIT;
use pod_derp::standin::StandIn;
use pod_derp::{Conn, Dialer, Names, Secret, Server, Ticket};
use pod_identity::PublicKey;
use tokio::time::Instant;

/// What the events of a dialer said.
type Heard = Arc<Mutex<Vec<Event>>>;

fn server(name: &str) -> Server {
    Server::new(name, 443).unwrap()
}

/// A dial that reaches the stand-in of the host's name; a host with none is
/// refused.
fn routed(table: &[(&str, &Arc<StandIn>)]) -> Dial {
    let table: HashMap<String, Arc<StandIn>> = table.iter().map(|(host, s)| (host.to_string(), (*s).clone())).collect();
    Arc::new(move |server: &Server| -> Dialing {
        let io = match table.get(&server.host) {
            Some(stand_in) => Ok(stand_in.connect()),
            None => Err(Failure::new(Stage::Connect, Class::Unavailable, format!("{server}: connection refused"))),
        };
        Box::pin(async move { io })
    })
}

/// A dialer of a node that no connection holds, with its servers `hosts`
/// (the first is the ticket's) and the events that it says.
fn dialer(hosts: &[&str], dial: Dial, node: pod_derp::Key) -> (Dialer, Heard) {
    let heard = Heard::default();
    let sink = heard.clone();
    let events = Arc::new(move |event: Event| sink.lock().unwrap().push(event));
    let list: Vec<Server> = hosts.iter().map(|h| server(h)).collect();
    let ticket = Ticket { node: PublicKey([0; 32]), derp: node, server: list[0].clone() };
    (Dialer::with_servers(&ticket, list, dial, events, Names::default()).unwrap(), heard)
}

fn missed(heard: &Heard) -> Vec<String> {
    heard.lock().unwrap().iter().filter(|e| e.kind == MISSED).map(|e| e.text.clone()).collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_ends_the_attempt_across_three_silent_servers() {
    let silent = StandIn::new(0);
    let dial = routed(&[("a.test", &silent), ("b.test", &silent), ("c.test", &silent)]);
    let (dialer, heard) = dialer(&["a.test", "b.test", "c.test"], dial, pod_derp::Key([0x42; 32]));
    let bound = Duration::from_secs(2);
    let started = Instant::now();
    let err = dialer.link_within(bound).await.unwrap_err();
    let took = started.elapsed();
    assert!(took >= bound && took < bound + Duration::from_millis(900), "{took:?}");
    assert_eq!((err.stage, err.class), (Stage::Relay, Class::Timeout), "{err}");
    assert!(
        err.text().contains("a.test") && err.text().contains("did not answer") && err.text().contains("2 s"),
        "{err}"
    );
    assert!(
        err.text().contains("asked 3") && err.text().contains("b.test") && err.text().contains("3 servers ("),
        "{err}"
    );
    let said = missed(&heard);
    assert_eq!(said.len(), 3, "the servers that the bound cut: {said:?}");
    assert!(said[0].contains("a.test") && said[0].contains("bound"), "{said:?}");
    // The attempt that ran out is dropped: its link ends, and a new attempt works as the first did.
    let again = Instant::now();
    assert!(dialer.link_within(Duration::from_millis(500)).await.is_err());
    assert!(again.elapsed() < Duration::from_secs(2));
    dialer.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bound_of_the_dialer_holds_for_link() {
    let silent = StandIn::new(0);
    let dial = routed(&[("a.test", &silent), ("b.test", &silent)]);
    let (dialer, _) = dialer(&["a.test", "b.test"], dial, pod_derp::Key([0x42; 32]));
    let dialer = dialer.with_bound(Duration::from_secs(1));
    let started = Instant::now();
    let err = dialer.link().await.unwrap_err();
    assert!(started.elapsed() < Duration::from_secs(2), "{:?}", started.elapsed());
    assert_eq!(err.class, Class::Timeout, "{err}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_server_that_the_attempt_missed_is_an_event_with_its_reason() {
    // a: refused; b: NOT_HERE, and not the home, so the attempt goes on; c: the node.
    let (b, c) = (StandIn::new(0), StandIn::new(0));
    b.not_here.store(true, Ordering::SeqCst);
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let io = c.connect();
    let setup =
        Setup { secret: secret.clone(), serves: true, events: Arc::new(|_: Event| {}), names: Names::default() };
    let node = Conn::start(server("c.test"), io, setup).await.unwrap();
    let dial = routed(&[("b.test", &b), ("c.test", &c)]);
    let (dialer, heard) = dialer(&["home.test", "b.test", "c.test"], dial, node.key());
    let (link, served) = tokio::join!(dialer.link(), node.accept());
    link.expect("the node answers at c.test");
    served.expect("the node gets the link");
    let said = missed(&heard);
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[0].contains("home.test") && said[0].contains("refused"), "{said:?}");
    assert!(said[1].contains("b.test") && said[1].contains("NOT_HERE"), "{said:?}");
    dialer.close().await;
    node.close();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_server_that_is_silent_for_its_limit_is_an_event_with_the_limit() {
    let silent = StandIn::new(0);
    let dial = routed(&[("a.test", &silent)]);
    let (dialer, heard) = dialer(&["a.test"], dial, pod_derp::Key([0x42; 32]));
    let err = dialer.link().await.unwrap_err();
    assert_eq!(err.class, Class::Unavailable, "{err}");
    let said = missed(&heard);
    let limit = format!("did not answer in {} s", OPEN_LIMIT.as_secs());
    assert!(said.len() == 1 && said[0].contains("a.test") && said[0].contains(&limit), "{said:?}");
}

#[tokio::test(start_paused = true)]
async fn not_here_and_silence_name_each_server() {
    let (home, rest) = (StandIn::new(0), StandIn::new(0));
    home.not_here.store(true, Ordering::SeqCst);
    let dial = routed(&[("home.test", &home), ("b.test", &rest)]);
    let (dialer, _) = dialer(&["home.test", "b.test"], dial, pod_derp::Key([0x42; 32]));
    let err = dialer.link().await.unwrap_err();
    assert_eq!(err.class, Class::Unavailable);
    assert!(
        err.text().contains("asked 2")
            && err.text().contains("home.test: NOT_HERE")
            && err.text().contains("b.test: did not answer"),
        "{err}"
    );
    rest.not_here.store(true, Ordering::SeqCst);
    assert_eq!(dialer.link().await.unwrap_err().class, Class::NotFound);
}

#[tokio::test(start_paused = true)]
async fn an_old_ticket_finds_the_ninth_and_thirtieth_servers() {
    for n in [9, 30] {
        let names: Vec<_> = (1..=n).map(|i| format!("s{i}.test")).collect();
        let hosts: Vec<_> = names.iter().map(String::as_str).collect();
        let fleet: Vec<_> = hosts.iter().map(|_| StandIn::new(0)).collect();
        let setup = Setup {
            secret: Arc::new(Secret::random(&mut OsEntropy).unwrap()),
            serves: true,
            events: Arc::new(|_: Event| {}),
            names: Names::default(),
        };
        let node = Conn::start(server(hosts[n - 1]), fleet[n - 1].connect(), setup).await.unwrap();
        // The ninth answers after an explicit miss at home. The thirtieth follows silence.
        fleet[0].not_here.store(n == 9, Ordering::SeqCst);
        let starts = Arc::new(Mutex::new(Vec::new()));
        let dial: Dial = {
            let (starts, fleet, names) = (starts.clone(), fleet.clone(), names.clone());
            Arc::new(move |server| {
                let index = names.iter().position(|name| *name == server.host).unwrap();
                starts.lock().unwrap().push((index, Instant::now()));
                let relay = fleet[index].clone();
                Box::pin(async move {
                    tokio::time::sleep(Duration::from_millis(300)).await;
                    Ok(relay.connect())
                })
            })
        };

        let (dialer, _) = dialer(&hosts, dial, node.key());
        let start = Instant::now();
        let dialer = dialer.with_max_servers(n);
        let link = dialer.link_within(Duration::from_secs(15)).await.unwrap();
        let elapsed = start.elapsed();
        eprintln!("server {n} answered after {elapsed:?}");
        let starts = starts.lock().unwrap().clone();
        assert_eq!(starts.iter().map(|(i, _)| *i).collect::<Vec<_>>(), (0..n).collect::<Vec<_>>());
        let second = starts[1].1 - start;
        if n == 9 {
            assert!(second < Duration::from_millis(400));
        } else {
            assert!((Duration::from_millis(300)..Duration::from_millis(310)).contains(&second));
        }
        assert!(elapsed < Duration::from_secs(15));
        tokio::time::sleep(Duration::from_millis(5)).await;
        assert!(fleet[..n - 1].iter().all(|s| s.connected() == 0));
        assert_eq!(fleet[n - 1].connected(), 2);
        drop(link);
    }
}

#[tokio::test(start_paused = true)]
async fn four_pending_dials_fill_the_search() {
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = calls.clone();
    let dial: Dial = Arc::new(move |_| {
        count.fetch_add(1, Ordering::SeqCst);
        Box::pin(std::future::pending())
    });
    let (dialer, _) = dialer(&["a.test", "b.test", "c.test", "d.test", "e.test"], dial, pod_derp::Key([0x42; 32]));
    let err = dialer.link_within(Duration::from_secs(3)).await.unwrap_err();
    assert_eq!(err.class, Class::Timeout);
    assert_eq!(calls.load(Ordering::SeqCst), 4);
    assert!(err.text().contains("asked 4") && !err.text().contains("e.test"), "{err}");
}

const SECOND: Duration = Duration::from_secs(1);
async fn serving(s: &Arc<StandIn>, secret: Arc<Secret>) -> Conn {
    let setup = Setup { secret, serves: true, events: Arc::new(|_: Event| {}), names: Names::default() };
    Conn::start(StandIn::server(), s.connect(), setup).await.unwrap()
}

#[tokio::test(start_paused = true)]
async fn slow_home_gets_the_full_open() {
    let home = StandIn::new(0);
    let node = serving(&home, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    home.ack_delay_ms.store(1600, Ordering::SeqCst);
    let (d, _) = dialer(&["a.test", "b.test", "c.test", "d.test", "e.test"], routed(&[("a.test", &home)]), node.key());
    let _link = d.link_within(15 * SECOND).await.unwrap();
    assert_eq!(home.logins.load(Ordering::SeqCst), 2);
}

#[tokio::test(start_paused = true)]
async fn last_winner_precedes_the_ticket_after_disconnect() {
    let away = StandIn::new(0);
    let node = serving(&away, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    let calls = Arc::new(Mutex::new(Vec::new()));
    let log = calls.clone();
    let dial = routed(&[("b.test", &away)]);
    let (d, _) = dialer(
        &["a.test", "b.test"],
        Arc::new(move |s| {
            log.lock().unwrap().push(s.clone());
            dial(s)
        }),
        node.key(),
    );
    drop(d.link().await.unwrap());
    away.cut(&d.key().0);
    tokio::time::sleep(SECOND).await;
    assert!(d.server().await.is_none());
    calls.lock().unwrap().clear();
    let _link = d.link().await.unwrap();
    assert_eq!(calls.lock().unwrap()[0], server("b.test"));
}

#[tokio::test(start_paused = true)]
async fn interrupted_search_advances_the_tail() {
    let calls = Arc::new(Mutex::new(Vec::new()));
    let log = calls.clone();
    let dial: Dial = Arc::new(move |s| {
        log.lock().unwrap().push(s.clone());
        Box::pin(std::future::pending())
    });
    let (d, _) = dialer(&["a.test", "b.test", "c.test", "d.test", "e.test", "f.test"], dial, pod_derp::Key([0; 32]));
    for _ in 0..2 {
        d.link_within(3 * SECOND).await.unwrap_err();
    }
    let calls = calls.lock().unwrap();
    assert_eq!(calls[4], server("a.test"));
    assert_eq!(calls[5], server("e.test"));
}

#[tokio::test(start_paused = true)]
async fn hung_dials_make_room_in_four_seconds() {
    let away = StandIn::new(0);
    let node = serving(&away, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    let dial: Dial =
        Arc::new(move |s| if s.host == "f.test" { away.dial()(s) } else { Box::pin(std::future::pending()) });
    let (d, _) = dialer(&["a.test", "b.test", "c.test", "d.test", "e.test", "f.test"], dial, node.key());
    d.link_within(7 * SECOND).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_cancel_and_a_miss_preserve_other_links() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let home = StandIn::new(0);
    let node = serving(&home, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    let (d, _) = dialer(&["a.test", "b.test"], routed(&[("a.test", &home)]), node.key());
    let mut link = d.link().await.unwrap();
    let mut peer = node.accept().await.unwrap();
    home.ack_delay_ms.store(9000, Ordering::SeqCst);
    assert!(tokio::time::timeout(SECOND, d.link()).await.is_err());
    assert_eq!(d.server().await, Some(server("a.test")));
    d.link().await.unwrap_err();
    assert_eq!(d.server().await, Some(server("a.test")));
    home.ack_delay_ms.store(0, Ordering::SeqCst);
    link.write_u8(73).await.unwrap();
    assert_eq!(peer.read_u8().await.unwrap(), 73);
}

#[tokio::test(start_paused = true)]
async fn two_answers_reset_the_loser() {
    let (a, b) = (StandIn::new(0), StandIn::new(0));
    let secret = Arc::new(Secret::random(&mut OsEntropy).unwrap());
    let first = serving(&a, secret.clone()).await;
    let second = serving(&b, secret).await;
    a.ack_delay_ms.store(1600, Ordering::SeqCst);
    let (d, _) = dialer(&["a.test", "b.test"], routed(&[("a.test", &a), ("b.test", &b)]), first.key());
    let _link = d.link().await.unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(a.forwarded.load(Ordering::SeqCst) >= 2);
    assert_eq!(second.links(), 1);
    assert_eq!(first.links(), 0);
    assert_eq!(a.connected(), 1);
}

#[tokio::test(start_paused = true)]
async fn deadline_closes_all_new_connections() {
    let a = StandIn::new(0);
    let node = serving(&a, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    a.ack_delay_ms.store(5000, Ordering::SeqCst);
    let b = StandIn::new(0);
    let (d, _) = dialer(&["a.test", "b.test"], routed(&[("a.test", &a), ("b.test", &b)]), node.key());
    d.link_within(2 * SECOND).await.unwrap_err();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!((a.connected(), b.connected(), node.links()), (1, 0, 0));
}

#[tokio::test(start_paused = true)]
async fn hint_can_arrive_during_home_or_never() {
    let (home, away) = (StandIn::new(0), StandIn::new(0));
    let node = serving(&away, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    away.ack_delay_ms.store(1600, Ordering::SeqCst);
    let dial = routed(&[("a.test", &home), ("hint.test", &away)]);
    let (d, _) = dialer(&["a.test"], dial.clone(), node.key());
    let d = d.with_hint(|| async {
        tokio::time::sleep(Duration::from_millis(50)).await;
        Some(server("hint.test"))
    });
    let _link = d.link_within(2 * SECOND).await.unwrap();
    assert_eq!(d.server().await, Some(server("hint.test")));
    home.not_here.store(true, Ordering::SeqCst);
    let (other, _) = dialer(&["a.test"], dial, node.key());
    assert_eq!(other.with_hint(std::future::pending).link_within(SECOND).await.unwrap_err().class, Class::NotFound);
}

#[tokio::test(start_paused = true)]
async fn budget_repeats_tailcat_and_rotates_the_rest() {
    let servers = pod_derp::servers::fleet_with(true);
    let ticket = Ticket { server: servers[0].clone(), node: PublicKey([0; 32]), derp: pod_derp::Key([0; 32]) };
    let log = Arc::new(Mutex::new(Vec::new()));
    let calls = log.clone();
    let dial: Dial = Arc::new(move |s| {
        calls.lock().unwrap().push(s.clone());
        Box::pin(async { Err(Failure::new(Stage::Connect, Class::Unavailable, "failed")) })
    });
    let d =
        Dialer::new(&ticket, &servers, dial, Arc::new(|_: Event| {}), Names::default()).unwrap().with_max_servers(6);
    for i in 0..2 {
        let error = d.link().await.unwrap_err();
        assert!(error.text().contains("6 servers (") && error.text().len() < 180);
        let batch = std::mem::take(&mut *log.lock().unwrap());
        assert_eq!(batch[..4], servers[..4]);
        assert_eq!(batch[4..], servers[4 + i * 2..6 + i * 2]);
    }
}

#[tokio::test(start_paused = true)]
async fn a_slow_handshake_extends_the_first_open() {
    let away = StandIn::new(0);
    let node = serving(&away, Arc::new(Secret::random(&mut OsEntropy).unwrap())).await;
    away.ack_delay_ms.store(1600, Ordering::SeqCst);
    let dial = routed(&[("b.test", &away)]);
    let (d, _) = dialer(
        &["a.test", "b.test"],
        Arc::new(move |s| {
            let io = dial(s);
            Box::pin(async move {
                tokio::time::sleep(Duration::from_millis(600)).await;
                io.await
            })
        }),
        node.key(),
    );
    let _link = d.link_within(3 * SECOND).await.unwrap();
    assert_eq!(node.links(), 1);
}
