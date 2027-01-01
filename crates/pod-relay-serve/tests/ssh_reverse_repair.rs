//! An operator keeps one stream when its only relay needs a new pair.
mod common;
mod relays_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_derp::server::Admission;
use pod_relay::pair::OperatorPart;
use pod_relay::relay::Relay;
use pod_relay::reverse::several::{Config, Several, node::Node};
use pod_relay::reverse::{Exit, Wire};
use relays_harness::reverse_harness::{context, echo};
use relays_harness::{LIMIT, LOSS, WHOLE, assert_ended_well, layer, sessions, start, stream};
use tokio::sync::{mpsc, watch};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_only_relay_gives_a_new_pair_before_the_stream_ends() {
    pod_testkit::need_loopback!();
    let running = common::daemon(Admission::Open, 64).await;
    let relay = Relay { host: "127.0.0.1".into(), port: running.at.port() };
    let trust = pod_ws::Trust::caller(Arc::new(running.client_config())).unwrap();
    let node = Node { ctx: context(), trust: trust.clone(), timeout: LIMIT };
    let pairs = running.daemon.roads().ssh.as_ref().unwrap().pairs.clone();
    let held = pairs.clone();
    let opened = Arc::new(AtomicUsize::new(0));
    let handler = sessions(echo(opened.clone()));
    let (stop, stopped) = watch::channel(false);
    let (parts, mut issued) = mpsc::unbounded_channel::<OperatorPart>();
    let calls = AtomicUsize::new(0);
    let publish = move |at, part: OperatorPart| {
        assert_eq!(at, 0);
        if calls.fetch_add(1, Ordering::SeqCst) == 0 {
            // The first join gets 403, as after a restart with no saved pairs.
            held.end(&part.name, 1001, "pair expired").unwrap();
        } else {
            parts.send(part).unwrap();
        }
    };
    let serving = tokio::spawn(node.serve(vec![relay], handler, publish, stopped));
    let test = async {
        let part = issued.recv().await.unwrap();
        let name = part.name.clone();
        let config = Config {
            places: vec![part.into()],
            trust,
            ctx: context(),
            timeout: LIMIT,
            limits: Default::default(),
            wire: Wire::Tls,
        };
        let several = Several::new(config).unwrap().wait_for_replacement(Duration::from_secs(10));
        let ready = || pairs.named(&name).is_some_and(|p| p.lock().sockets.node_outbox().is_some());
        assert!(relays_harness::until(LIMIT, ready).await);
        let carried = stream(start(&several, layer()).await, LOSS, async || {
            pairs.end(&name, 1001, "pair expired").unwrap();
            let next = issued.recv().await.unwrap();
            several.replace(0, next).unwrap();
        })
        .await;
        assert_ended_well(&carried);
        assert!(carried.resumes() >= 1);
        assert_eq!(opened.load(Ordering::SeqCst), 1);
        stop.send_replace(true);
        let exits = serving.await.unwrap();
        assert!(matches!(exits.as_slice(), [(0, Exit::Stopped)]));
    };
    // 8 MiB each way through TLS: minutes under an emulator, with each step
    // in turn.
    tokio::time::timeout(pod_testkit::host::scaled(WHOLE), test).await.expect("the session ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_scoped_leg_token_opens_one_leg_at_its_own_relay() {
    use pod_e2e::legs::{Pick, WINDOW, current, during};
    use pod_relay::reverse::{self, E2e, Layered, OperatorConfig, OperatorLimits};
    use relays_harness::reverse_harness::Role;
    use relays_harness::{Lines, until};
    pod_testkit::need_loopback!();
    let (a, b) = (Role::start().await, Role::start().await);
    let (first, other) = (a.pair(), b.pair());
    let parts = [OperatorPart::of(&first), OperatorPart::of(&other)];
    let ident = Arc::new(pod_identity::Identity::from_seed(&[7; 32]));
    let channel = pod_e2e::ends::Node::open_to_all(ident, Arc::new(pod_core::NoEvents));
    let leases = channel.leases.clone();
    let handler = Layered::new(E2e::new(echo(Arc::default()), channel), layer(), reverse::layered::NODE_BUDGET);
    let scopes = [handler.beside_for(&first), handler.beside_for(&other)];
    let (stop, stopped) = watch::channel(false);
    let nodes: Vec<_> = [first, other]
        .into_iter()
        .zip(scopes)
        .map(|(pair, scope)| tokio::spawn(relays_harness::node(pair, scope, Lines::default(), stopped.clone())))
        .collect();
    let check = async {
        let lease = tokio::time::timeout(LIMIT, async {
            loop {
                if let Some(lease) = leases.issue() {
                    break lease;
                }
                tokio::task::yield_now().await;
            }
        })
        .await
        .unwrap();
        let taker = current().expect("the session");
        taker.give(*lease.seed());
        for (road, part) in [(&a, &parts[0]), (&b, &parts[1])] {
            let pair = road.ssh.pairs.named(&part.name).unwrap();
            assert!(until(LIMIT, || pair.legs() == WINDOW as usize).await);
        }
        for (i, part) in parts.iter().enumerate() {
            let scope = format!("{}/{}", part.relay.name(), part.name);
            let Pick::Leg(_, key) = taker.pick_at(&scope) else { panic!("no leg credential") };
            let holds = |r: &Role, p: &OperatorPart| {
                r.ssh.pairs.find_leg(&p.name, Some(&key), pod_relay_serve::ssh::now_ms()).is_some()
            };
            let roads = [&a, &b];
            assert!(until(LIMIT, || holds(roads[i], part)).await);
            assert!(!holds(roads[1 - i], &parts[1 - i]));
            let ctx = context();
            let config = OperatorConfig {
                relay: &part.relay,
                name: &part.name,
                connect_token: "",
                trust: &pod_ws::Trust::Default,
                ctx: &ctx,
                timeout: LIMIT,
                limits: OperatorLimits::default(),
                wire: Wire::PlainLoopback,
            };
            let (end, app) = tokio::io::duplex(4096);
            let leg = reverse::legs::start_at(&config, end).await.expect("the relay accepted its token");
            drop(app);
            assert!(!holds(roads[i], part));
            leg.abort();
        }
    };
    tokio::time::timeout(2 * LIMIT, during(check)).await.expect("registered and spent");
    stop.send_replace(true);
    for node in nodes {
        node.await.unwrap();
    }
}
