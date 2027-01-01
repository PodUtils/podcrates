//! What a relay and a DERP server say to a road and a door of `pod-ways`: a
//! refusal that passes, a pair that ended and a new one, a renewal that fails,
//! a home that went away, and a session with no seal.

mod ways_harness;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::NoEvents;
use pod_derp::dial::{Dial, Dialing};
use pod_derp::far::{Node, Roam};
use pod_derp::standin::StandIn;
use pod_derp::{Names, Secret, Server};
use pod_relay::pair::OperatorPart;
use pod_relay_serve::ssh::now_ms;
use pod_session::{Settings, client};
use pod_ways::derp::{self, DerpDoor};
use pod_ways::{Cause, Miss, Stand, State, Ways};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use ways_harness::relays_harness::reverse_harness::{Role, next_text};
use ways_harness::relays_harness::until;
use ways_harness::{LIMIT, NodeEnd, Paths, echo, node_identity, plain, roads, shared, tcp};

const LIFE_MS: u64 = 72 * 3600 * 1000;

/// Both roads with a DERP server in memory.
fn paths(derp: &Arc<StandIn>) -> Paths {
    plain(derp.dial())
}

fn failure(node: &NodeEnd) -> Option<Miss> {
    node.stand.doors()[0].failure.clone()
}

/// A `403` says nothing of the next link: the road is asked again at once and
/// works once the relay knows the pair. A Close that ends the pair is over.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_403_never_retires_a_road_and_an_ended_pair_rests() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let (unknown, pair) = (Role::start().await.pair(), role.pair());
    let mut stranger = OperatorPart::of(&unknown);
    stranger.relay = role.relay.clone();
    let node = NodeEnd::start(role.pair(), paths(&derp), echo);
    assert!(until(LIMIT, || node.up("relay")).await);

    let set = roads(stranger, &paths(&derp), Arc::new(NoEvents));
    let refused = set[0].link().await.err().expect("a refusal");
    assert!(matches!(&refused, Miss::Again(Cause::Refused, why) if why.contains("403")), "{refused:?}");
    let ways = Ways::new(vec![set[0].clone()], &[], Arc::new(NoEvents)).sealed();
    let row = ways.measure(Default::default()).await.remove(0);
    let failure = row.failure.expect("the relay refused");
    assert_eq!(failure.cause, Cause::Refused);
    assert!(failure.words.contains("403") && row.connected.is_none());
    for _ in 0..3 {
        assert!(matches!(ways.link().await, Err(Miss::Again(..))));
        assert_eq!(ways.health()[0].1.asks_again, None, "no rest after an HTTP status");
    }

    // A node that takes no session: the pair ends while the leg waits.
    let silent = role.socket(&format!("/v1/node/{}", pair.name), pair.node_token()).await.expect("a node's socket");
    assert_eq!(next_text(&silent).await["type"], "hello");
    let part = OperatorPart::of(&pair);
    let road = roads(part, &paths(&derp), Arc::new(NoEvents)).remove(0);
    let ends = async {
        role.until_said("reverse open").await;
        assert!(role.ssh.pairs.end(&pair.name, 1001, "operator stopped reverse relay").is_some());
    };
    let (over, ()) = tokio::join!(road.link(), ends);
    assert!(matches!(over, Err(Miss::Over(Cause::Stopped, _))), "{:?}", over.err());
    node.stand.stop().await;
}

/// What a program ends on: a node that is not there by either server, servers
/// that are down, and a pair that the relay does not know.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_connection_says_whether_the_node_or_the_way_is_away() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let part = || OperatorPart::of(&role.pair());
    let set = roads(part(), &paths(&derp), Arc::new(NoEvents));
    for road in &set {
        let missed = road.link().await.err().expect("no node");
        assert!(matches!(missed, Miss::Again(Cause::Offline, _)), "{missed:?}");
    }
    let closed = TcpListener::bind("127.0.0.1:0").await.expect("a port").local_addr().expect("its address").port();
    let mut away = part();
    away.relay.port = closed;
    let set = roads(away, &plain(tcp(format!("127.0.0.1:{closed}"))), Arc::new(NoEvents));
    let ways = Ways::new(set, &[], Arc::new(NoEvents)).sealed();
    let missed = ways.link().await.err().expect("no server");
    assert!(matches!(missed, Miss::Again(Cause::Away, _)), "{missed:?}");
}

/// Two hosts run one pair, and each one says that an older socket is its own.
/// The one that came last keeps the name: the other one says so, rests, does
/// not take it back when it is tried again, and stands once the name is free.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_hosts_with_one_pair_do_not_throw_each_other_out() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let pair = role.pair();
    let copy = pair.with_expiry(pair.expires_ms);
    let mut paths = paths(&derp);
    paths.node.settings.replace = true;
    let first = NodeEnd::start(pair, paths.clone(), echo);
    assert!(until(LIMIT, || first.up("relay")).await);
    let second = NodeEnd::start(copy, paths, echo);
    assert!(until(LIMIT, || second.up("relay")).await);
    let taken = || matches!(failure(&first), Some(Miss::Over(_, why)) if why.contains("took the name"));
    assert!(until(LIMIT, taken).await, "{:?}", first.stand.doors());
    let id = first.stand.doors()[0].facts.id.clone();
    for _ in 0..3 {
        // The rest of a minute ends at once.
        let before = first.stand.doors()[0].next_try;
        first.stand.renew(&id);
        assert!(
            until(LIMIT, || first.stand.doors()[0].next_try != before && taken()).await,
            "{:?}",
            first.stand.doors()
        );
        let rest = first.stand.doors()[0].next_try.expect("a next try") - tokio::time::Instant::now();
        assert!(rest > Duration::from_secs(20), "it rests: {rest:?}");
    }
    assert!(second.up("relay"), "{:?}", second.stand.doors());
    assert_eq!(second.stand.doors()[0].failure, None);
    assert_eq!(role.lines("reverse node replaced").len(), 1, "{:?}", role.events.lock().unwrap());
    second.stand.stop().await;
    let free = async {
        while !first.up("relay") {
            first.stand.renew(&id);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    };
    tokio::time::timeout(LIMIT, free).await.expect("the first host stands again");
    first.stand.stop().await;
}

/// The relay ends the pair of a door: the door rests with the reason, the
/// other one serves on, and a new pair stands at once.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pair_that_ended_closes_its_door_only_and_a_new_one_opens_it() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let (old, new) = (role.pair(), role.pair());
    let (name, part) = (old.name.clone(), OperatorPart::of(&new));
    let node = NodeEnd::start(old, paths(&derp), echo);
    assert!(until(LIMIT, || node.stand.providers() == 2).await);
    assert!(role.ssh.pairs.end(&name, 1001, "pair expired").is_some());
    assert!(
        until(LIMIT, || matches!(failure(&node), Some(Miss::Over(Cause::Expired, _)))).await,
        "{:?}",
        node.stand.doors()
    );
    let rest = node.stand.doors()[0].next_try.expect("a next try") - tokio::time::Instant::now();
    assert!(rest > Duration::from_secs(20), "{rest:?}");
    assert!(node.up("derp"), "the other door serves");
    node.relay.renew(new).expect("a pair of the same relay");
    node.stand.renew(&node.stand.doors()[0].facts.id);
    assert!(until(Duration::from_secs(5), || node.up("relay")).await, "{:?}", node.stand.doors());
    let road = roads(part, &paths(&derp), Arc::new(NoEvents)).remove(0);
    let link = road.link().await.expect("the door takes the links of its new pair");
    assert!(client::greeted(link).await.expect("a greeting").layer());
    assert!(node.relay.renew(Role::start().await.pair()).is_err(), "a pair of another relay");
    node.stand.stop().await;
}

/// The front of a relay that answers no renewal while `broken`.
async fn front(to: u16, broken: Arc<AtomicBool>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().expect("its address").port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let broken = broken.clone();
            tokio::spawn(async move {
                let mut head = vec![0; 4096];
                let n = tcp.read(&mut head).await.unwrap_or(0);
                if head.starts_with(b"POST /v1/renew/") && broken.load(Ordering::SeqCst) {
                    let _ = tcp.write_all(b"HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\n\r\n").await;
                    return;
                }
                let mut relay = TcpStream::connect(("127.0.0.1", to)).await.expect("the relay");
                relay.write_all(&head[..n]).await.expect("the head goes");
                let _ = tokio::io::copy_bidirectional(&mut tcp, &mut relay).await;
            });
        }
    });
    port
}

/// A renewal that fails is an event and a mark in the health of a door that is
/// up; the renewal that goes well takes the mark away, and the pair lives on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_renewal_that_fails_is_seen_and_the_door_tries_it_again() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let broken = Arc::new(AtomicBool::new(true));
    let mut pair = role.pair_made_at(now_ms() - LIFE_MS + 40_000);
    pair.relay.port = front(role.relay.port, broken.clone()).await;
    let ends = pair.expires_ms;
    let node = NodeEnd::start(pair, paths(&derp), echo);
    let mark = || node.stand.doors()[0].renewal.clone();
    // The door sets its mark before the sink records the event.
    assert!(until(LIMIT, || node.said.count("way.unrenewed") > 0).await, "no event: {:?}", node.stand.doors());
    assert!(mark().is_some_and(|why| why.starts_with("the pair is not renewed (")), "{:?}", mark());
    assert!(node.up("relay"), "the door serves until its pair ends");
    assert_eq!((node.said.count("way.unrenewed"), node.relay.ends_ms()), (1, ends));
    broken.store(false, Ordering::SeqCst);
    assert!(until(LIMIT, || node.said.count("way.renewed") > 0).await, "{:?}", mark());
    assert!(mark().is_none(), "{:?}", mark());
    assert_eq!(node.said.count("way.renewed"), 1);
    assert!(node.relay.ends_ms() > ends + LIFE_MS as i64 / 2, "the pair has its new end");
    node.stand.stop().await;
}

/// A node whose home takes no connection goes to the next server of its list,
/// says so, and is at home again with its next connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_derp_door_can_register_while_its_home_is_away() {
    let (home, other, down) = (StandIn::new(0), StandIn::new(0), Arc::new(AtomicBool::new(true)));
    let at = |name: &str| Server::new(name, 443).expect("a server");
    let dial: Dial = {
        let (home, other, down) = (home.clone(), other.clone(), down.clone());
        Arc::new(move |server: &Server| -> Dialing {
            let io = if server.host == "b.test" { other.connect() } else { home.connect() };
            let gone = server.host == "a.test" && down.load(Ordering::SeqCst);
            Box::pin(async move { if gone { std::future::pending().await } else { Ok(io) } })
        })
    };
    let moves: Arc<Mutex<Vec<Server>>> = Arc::default();
    let seen = moves.clone();
    let roam = Roam {
        servers: vec![at("a.test"), at("b.test")],
        moved: Arc::new(move |server: &Server| seen.lock().unwrap().push(server.clone())),
    };
    let secret = Arc::new(Secret::of_node(&node_identity()));
    let key = secret.public();
    let node = Node { secret, server: at("a.test"), dial, events: Arc::new(NoEvents), names: Names::default() };
    let door = DerpDoor::new(derp::facts(&at("a.test")), node, roam);
    let stand = Stand::start(vec![Arc::new(door)], shared(Arc::default(), echo), Arc::new(NoEvents));
    assert!(until(Duration::from_secs(60), || stand.providers() == 1).await, "{:?}", stand.doors());
    assert_eq!(*moves.lock().unwrap(), [at("b.test")]);
    down.store(false, Ordering::SeqCst);
    other.cut(&key.0);
    assert!(until(LIMIT, || moves.lock().unwrap().len() == 2).await, "{:?}", moves.lock().unwrap());
    assert_eq!(moves.lock().unwrap()[1], at("a.test"));
    assert!(until(LIMIT, || stand.doors()[0].state == State::Up).await);
    stand.stop().await;
}

/// The same stream carries numbered lines while the home leaves, returns and leaves again.
#[tokio::test(start_paused = true)]
async fn a_door_of_derp_goes_to_the_next_server_and_comes_home() {
    let (home, other) = (StandIn::new(0), StandIn::new(0));
    let first = Server::parse("first.test").unwrap();
    let second = Server::parse("second.test").unwrap();
    let silent = Arc::new(AtomicBool::new(false));
    let (trial, mut trials) = tokio::sync::mpsc::unbounded_channel();
    let dial: Dial = {
        let silent = silent.clone();
        let (home, other, first) = (home.clone(), other.clone(), first.clone());
        Arc::new(move |server| {
            if *server == first && silent.load(Ordering::SeqCst) {
                let (io, held) = tokio::io::duplex(8192);
                trial.send(held).unwrap();
                return Box::pin(async move { Ok(Box::new(io) as pod_derp::dial::BoxIo) }) as Dialing;
            }
            let pipe = if *server == first { home.connect() } else { other.connect() };
            Box::pin(async move { Ok(pipe) })
        })
    };
    let (tx, mut moved) = tokio::sync::mpsc::unbounded_channel();
    let roam = Roam {
        servers: vec![first.clone(), second.clone()],
        moved: Arc::new(move |s| {
            tx.send(s.clone()).unwrap();
        }),
    };
    let secret = Arc::new(Secret::of_node(&node_identity()));
    let key = secret.public();
    let node =
        Node { secret, server: first.clone(), dial: dial.clone(), events: Arc::new(NoEvents), names: Names::default() };
    let door = DerpDoor::new(derp::facts(&first), node, roam);
    let mut plain = shared(Arc::default(), echo);
    plain.open = Arc::new(|admit| {
        assert!(admit());
        let (target, app) = pod_session::pipe::pair(8192);
        tokio::spawn(echo(target));
        Box::pin(async move { Ok(app) })
    });
    let stand = Stand::start(vec![Arc::new(door)], plain, Arc::new(NoEvents));
    assert!(stand.ready().await);
    home.refuses.store(true, Ordering::SeqCst);
    home.cut(&key.0);
    assert_eq!(tokio::time::timeout(Duration::from_secs(60), moved.recv()).await.unwrap(), Some(second.clone()));
    let ticket = pod_derp::Ticket { node: node_identity().public(), derp: key, server: second.clone() };
    let dialer =
        pod_derp::Dialer::with_servers(&ticket, vec![second.clone()], dial, Arc::new(NoEvents), Names::default())
            .unwrap();
    let client = client::start(
        dialer.link().await.unwrap(),
        pod_session::Ask::New,
        Settings::default(),
        &mut pod_session::OsEntropy,
    )
    .await
    .unwrap();
    let (mut app, driver) = tokio::io::duplex(8192);
    let session = tokio::spawn(async move { Box::pin(client.run(driver)).await });
    let (passed, mut progress) = tokio::sync::watch::channel(0);
    let lines = tokio::spawn(async move {
        for number in 0u64.. {
            let line = format!("{number}\n");
            let mut back = vec![0; line.len()];
            tokio::time::timeout(Duration::from_secs(2), async {
                app.write_all(line.as_bytes()).await.unwrap();
                app.read_exact(&mut back).await.unwrap();
            })
            .await
            .unwrap();
            assert_eq!(back, line.as_bytes());
            passed.send_replace(number + 1);
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    });
    home.mute_pong.store(true, Ordering::SeqCst);
    home.refuses.store(false, Ordering::SeqCst);
    assert!(tokio::time::timeout(Duration::from_secs(55), moved.recv()).await.is_err());
    assert!(home.logins.load(Ordering::SeqCst) >= 2, "the home accepted a trial");
    home.mute_pong.store(false, Ordering::SeqCst);
    assert_eq!(tokio::time::timeout(Duration::from_secs(100), moved.recv()).await.unwrap(), Some(first));
    home.refuses.store(true, Ordering::SeqCst);
    home.cut(&key.0);
    assert_eq!(tokio::time::timeout(Duration::from_secs(65), moved.recv()).await.unwrap(), Some(second));
    progress.borrow_and_update();
    tokio::time::timeout(Duration::from_secs(3), progress.changed()).await.unwrap().unwrap();
    assert!(!session.is_finished());
    silent.store(true, Ordering::SeqCst);
    let mut stalled = tokio::time::timeout(Duration::from_secs(40), trials.recv()).await.unwrap().unwrap();
    let since = tokio::time::Instant::now();
    let mut bytes = Vec::new();
    tokio::time::timeout(Duration::from_secs(12), stalled.read_to_end(&mut bytes)).await.unwrap().unwrap();
    assert!(trials.try_recv().is_err());
    let mut last = tokio::time::timeout(Duration::from_secs(65), trials.recv()).await.unwrap().unwrap();
    assert!(since.elapsed() >= Duration::from_secs(40));
    stand.stop().await;
    tokio::time::timeout(Duration::from_secs(1), last.read_to_end(&mut bytes)).await.unwrap().unwrap();
    tokio::time::advance(Duration::from_secs(600)).await;
    assert!(trials.try_recv().is_err());
    lines.abort();
    session.abort();
}

/// The server of either road reads what the layer carries: a session with no
/// seal takes neither. And the limits of the relay's road are the relay's own.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_with_no_seal_takes_neither_road() {
    let (role, derp) = (Role::start().await, StandIn::new(0));
    let pair = role.pair();
    let part = OperatorPart::of(&pair);
    let node = NodeEnd::start(pair, paths(&derp), echo);
    assert!(until(LIMIT, || node.stand.providers() == 2).await);
    let set = roads(part, &paths(&derp), Arc::new(NoEvents));
    let open = Ways::new(set.clone(), &[], Arc::new(NoEvents));
    assert!(matches!(open.link().await, Err(Miss::Over(_, why)) if why.contains("sealed")));
    let sealed = Ways::new(set.clone(), &[], Arc::new(NoEvents)).sealed();
    let before = set[0].limits();
    assert_eq!(before.settings(Settings::default()).move_bytes, 48 << 20, "a cap that nobody knows");
    drop(sealed.link().await.expect("a road"));
    let now = set[0].limits();
    assert!(now.window > before.window, "the queue that the relay named: {before:?}, {now:?}");
    assert_eq!(set[1].limits().window, None);
    tokio::time::timeout(LIMIT, set[0].settle()).await.expect("the dropped link ends");
    node.stand.stop().await;
}

#[tokio::test(start_paused = true)]
async fn a_failed_home_trial_keeps_its_links_and_stop_ends_each_phase() {
    use std::sync::atomic::AtomicUsize;
    use tokio::time::timeout;
    let s = Duration::from_secs(1);
    // Stop after loss, away, at login, at ping, after failure and after return.
    for phase in 0..6 {
        let (home, away) = (StandIn::new(0), StandIn::new(0));
        let servers = pod_derp::servers::fleet_with(true);
        let (first, second) = (servers[0].clone(), servers[1].clone());
        let dial: Dial = {
            let (first, home, away) = (first.clone(), home.clone(), away.clone());
            Arc::new(move |at| {
                let io = if *at == first { home.connect() } else { away.connect() };
                Box::pin(async move { Ok(io) })
            })
        };
        let (tx, mut moves) = tokio::sync::mpsc::unbounded_channel();
        let roam = Roam {
            servers: vec![first.clone(), second.clone()],
            moved: Arc::new(move |at| {
                tx.send(at.clone()).unwrap();
            }),
        };
        let secret = Arc::new(Secret::of_node(&node_identity()));
        let key = secret.public();
        let node = Node {
            secret,
            server: first.clone(),
            dial: dial.clone(),
            events: Arc::new(NoEvents),
            names: Names::default(),
        };
        let door = DerpDoor::new(derp::facts(&first), node, roam);
        let opened = Arc::new(AtomicUsize::new(0));
        let mut plain = shared(Arc::default(), echo);
        let count = opened.clone();
        plain.open = Arc::new(move |admit| {
            assert!(admit());
            count.fetch_add(1, Ordering::SeqCst);
            let (a, b) = pod_session::pipe::pair(8192);
            tokio::spawn(echo(a));
            Box::pin(async move { Ok(b) })
        });
        let stand = Stand::start(vec![Arc::new(door)], plain, Arc::new(NoEvents));
        assert!(stand.ready().await);
        home.refuses.store(true, Ordering::SeqCst);
        home.cut(&key.0);
        if phase > 0 {
            assert_eq!(timeout(30 * s, moves.recv()).await.unwrap(), Some(second.clone()));
        }
        let mute = phase == 3 || phase == 4;
        home.mute_pong.store(mute, Ordering::SeqCst);
        home.refuses.store(false, Ordering::SeqCst);
        if phase >= 2 {
            assert!(until(32 * s, || home.connected() == 1).await);
        }
        if phase == 3 {
            assert!(timeout(12 * s, moves.recv()).await.is_err());
        }
        if phase == 5 {
            assert_eq!(timeout(15 * s, moves.recv()).await.unwrap(), Some(first.clone()));
        }
        if phase == 4 {
            let ticket = pod_derp::Ticket { node: node_identity().public(), derp: key, server: first.clone() };
            let d = pod_derp::Dialer::with_servers(
                &ticket,
                vec![first.clone()],
                dial,
                Arc::new(NoEvents),
                Names::default(),
            )
            .unwrap();
            let c = client::start(
                d.link().await.unwrap(),
                pod_session::Ask::New,
                Settings::default(),
                &mut pod_session::OsEntropy,
            )
            .await
            .unwrap();
            let (mut app, driver) = tokio::io::duplex(8192);
            let t = tokio::spawn(async move { Box::pin(c.run(driver)).await });
            app.write_all(b"proof").await.unwrap();
            let mut b = [0; 5];
            timeout(3 * s, app.read_exact(&mut b)).await.unwrap().unwrap();
            assert_eq!(&b, b"proof");
            assert!(timeout(21 * s, moves.recv()).await.is_err());
            app.write_all(b"again").await.unwrap();
            timeout(3 * s, app.read_exact(&mut b)).await.unwrap().unwrap();
            assert_eq!(&b, b"again");
            assert_eq!(opened.load(Ordering::SeqCst), 1);
            assert_eq!(stand.providers(), 1);
            stand.stop().await;
            timeout(55 * s, t).await.unwrap().unwrap();
            d.close().await;
        } else {
            stand.stop().await;
        }
        assert!(until(3 * s, || home.connected() + away.connected() == 0).await, "phase {phase}");
        let logins = || home.logins.load(Ordering::SeqCst) + away.logins.load(Ordering::SeqCst);
        let n = logins();
        tokio::time::advance(600 * s).await;
        assert_eq!(logins(), n);
    }
}
