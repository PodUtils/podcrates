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
use relays_harness::{LIMIT, LOSS, assert_ended_well, layer, sessions, start, stream};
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
    tokio::time::timeout(3 * LIMIT, test).await.expect("the session ended");
}
