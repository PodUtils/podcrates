//! Sessions of `pod-ways` over the relay and over DERP while each way goes
//! silent and comes back, sealed end to end: 600 numbered lines and 64 MiB,
//! each both ways, one application for each session, no byte lost and none
//! twice. The relay is the reverse road of this crate, the DERP server the
//! stand-in of `pod-derp`, which says nothing of a node that it does not hold.
//!
//! The short run is on each test run. The whole run, on the loopback and over
//! real paths that iptables cuts, takes some eight minutes: `--ignored`.

mod ways_harness;

use std::sync::Arc;
use std::time::Duration;

use pod_derp::standin::StandIn;
use pod_relay::pair::OperatorPart;
use tokio::net::TcpListener;
use tokio::runtime::Handle;
use ways_harness::relays_harness::Door;
use ways_harness::relays_harness::reverse_harness::Role;
use ways_harness::run::{Rig, Way, carry};
use ways_harness::{plain, serve_derp, tcp};

/// Both ways on the loopback, each through a door that a test silences.
async fn loopback(shape: impl FnOnce(&mut ways_harness::Paths)) -> Rig {
    let role = Role::start().await;
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let derp = listener.local_addr().expect("its address").port();
    tokio::spawn(serve_derp(listener, StandIn::new(0)));
    let doors = [Door::before(role.relay.port).await, Door::before(derp).await];
    let mut paths = plain(tcp(format!("127.0.0.1:{}", doors[1].port())));
    shape(&mut paths);
    let pair = doors[0].pair(role.pair());
    let parts = [(); 3].map(|()| OperatorPart::of(&pair));
    let silent = Arc::new(move |way, silent| {
        let door = &doors[usize::from(way == Way::Derp)];
        // The old connections stay silent, as on a path that lost their state.
        if silent { door.silence() } else { door.silence_open() }
    });
    Rig { node: Handle::current(), client: Handle::current(), pair, parts, paths, silent }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_goes_from_the_relay_to_derp_and_back() {
    // The node finds a dead relay in 3 s, not in 30 s.
    let quick = |paths: &mut ways_harness::Paths| paths.node.settings.ping_every = Duration::from_secs(1);
    carry(loopback(quick).await, false).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "takes some eight minutes"]
async fn a_session_outlives_the_loss_of_each_way_and_of_both() {
    carry(loopback(|_| {}).await, true).await;
}

/// Over three network namespaces, as root, with IPv4 and then with IPv6.
#[cfg(target_os = "linux")]
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "needs root, ip and iptables, and takes some eight minutes for each version of IP"]
async fn a_session_outlives_real_cuts_by_iptables() {
    for six in [false, true] {
        println!("IPv{}", if six { 6 } else { 4 });
        let (net, rig) = ways_harness::net::rig(six).await;
        carry(rig, true).await;
        drop(net);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn checks_reach_both_peers_without_an_application_or_a_kept_session() {
    pod_testkit::need_loopback!();
    use pod_core::NoEvents;
    use pod_ways::{Ways, measure::Bounds};
    use ways_harness::{NodeEnd, relays_harness::until, roads};

    let rig = loopback(|_| {}).await;
    let node = NodeEnd::start(rig.pair, rig.paths.clone(), |_| async { panic!("probe opened an application") });
    assert!(until(ways_harness::LIMIT, || node.stand.providers() == 2).await);
    let [part, _, _] = rig.parts;
    let carriers = roads(part, &rig.paths, Arc::new(NoEvents));
    let relay_road = carriers.iter().find(|road| road.facts().kind == "relay").unwrap().clone();
    let ways = Ways::new(carriers, &[], Arc::new(NoEvents)).sealed();
    let rows = ways.measure(Bounds { rate_bytes: 8192, ..Bounds::default() }).await;
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert!(row.failure.is_none(), "{row}");
        assert!(row.connected.is_some() && row.median.is_some() && row.worst >= row.median, "{row}");
        assert!(row.upload_bytes_per_sec.is_some() && row.download_bytes_per_sec.is_some(), "{row}");
    }
    (rig.silent)(Way::Derp, true);
    let rows = ways.measure(Bounds { per_road: Duration::from_secs(3), ..Bounds::default() }).await;
    let relay = rows.iter().find(|row| row.kind == "relay").unwrap();
    assert!(relay.failure.is_none() && relay.median.is_some(), "{relay}");
    let derp = rows.iter().find(|row| row.kind == "derp").unwrap();
    assert!(derp.failure.is_some() && derp.median.is_none(), "{derp}");
    tokio::time::timeout(Duration::from_secs(2), relay_road.settle()).await.expect("the last echo ends the relay link");
    assert_eq!(node.opened.load(std::sync::atomic::Ordering::SeqCst), 0);
    assert!(node.keeper.sessions.lock().unwrap().is_empty());
    node.stand.stop().await;
}
