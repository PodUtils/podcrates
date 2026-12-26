//! `pod-relay`'s client of the nets against the daemon, over TLS and its
//! router: the owner puts, a member reads, pairs and draws a leg. The path of
//! a leg by the key of a node reaches its road too.

mod common;
mod nets_harness;

use common::daemon_shaped;
use nets_harness::reverse_harness::{LIMIT, context};
use nets_harness::*;
use pod_derp::server::Admission;
use pod_relay::pair::PairContext;
use pod_relay::pair::nets::{Got, Member, NetError, offered, put as give};
use pod_relay::relay::Relay;
use pod_relay::reverse::{
    ChannelHandler, Exit, NodeConfig, OperatorConfig, OperatorLimits, Settings, Wire, channel, operator, run,
};
use pod_relay_serve::ssh::Mint;

fn refused(e: NetError) -> (String, bool) {
    match e {
        NetError::Refused(why) => (why.code, why.retry),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_owner_and_two_machines_meet_through_the_daemon() {
    let dir = Dir::new("client");
    let running =
        daemon_shaped(Admission::Open, 64, Mint::Anyone, |ssh| keep_in(ssh, &dir.0).expect("the state")).await;
    let relay = Relay { host: "127.0.0.1".into(), port: running.at.port() };
    let config = std::sync::Arc::new(running.client_config());
    let (ctx, trust) = (context(), pod_tls::Trust::caller(config).expect("no ALPN"));
    let ctx = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: LIMIT };
    let document = running.get(common::NAMES[0], "/relays.json").await;
    assert!(offered(&serde_json::from_str(document.split_once("\r\n\r\n").unwrap().1).unwrap()), "{document}");

    // A list near the bound, whose answer is more than 64 KiB.
    let list = list_with(OWNER, 2, &[LAPTOP, LAB], &[b'x'; 60_000]);
    let done = give(&ctx, &list).await.expect("the relay takes the list");
    assert!(done.changed && done.times.serial == 2);
    assert!(!give(&ctx, &list).await.unwrap().changed, "a member gives its copy again");
    let old = give(&ctx, &list_with(OWNER, 1, &[LAPTOP], b"x")).await.unwrap_err();
    assert_eq!(refused(old), ("old_serial".to_string(), false));

    let (laptop, lab, phone) = (machine(LAPTOP), machine(LAB), machine(PHONE));
    let mut member = Member::new(&ctx, owner_id(OWNER), &laptop);
    match member.get(0).await.expect("the list") {
        Got::Newer(times, got) => assert!(times == done.times || times.taken_ms == done.times.taken_ms, "{got:?}"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(member.get(2).await, Ok(Got::Same(times)) if times.serial == 2));
    assert!(matches!(member.get(3).await, Ok(Got::Older(times)) if times.serial == 2));
    let stranger = Member::new(&ctx, owner_id(OWNER), &phone).get(0).await.unwrap_err();
    assert_eq!(refused(stranger), ("not_listed".to_string(), false));

    let waits = member.leg(&lab.public()).await.err().expect("no node is there");
    assert!(waits.retry(), "{waits}");
    let pair = Member::new(&ctx, owner_id(OWNER), &lab).pair().await.expect("a pair");
    assert_eq!((pair.connect_token(), &pair.relay), ("", &relay));
    let held = &running.daemon.roads().ssh.as_ref().unwrap().pairs;
    assert!(held.named(&pair.name).is_some_and(|pair| pair.net().is_some()));
    assert_eq!(running.daemon.health()["nets"], serde_json::json!({ "lists": 1, "floors": 0, "pairs": 1 }));
}

/// A machine that its net removes hears the cause at the end of its node, and
/// a leg that it drew before says what its host can know of the refusal.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_machine_hears_the_cause_from_its_node_and_from_its_leg() {
    let dir = Dir::new("cause");
    let running =
        daemon_shaped(Admission::Open, 64, Mint::Anyone, |ssh| keep_in(ssh, &dir.0).expect("the state")).await;
    let relay = Relay { host: "127.0.0.1".into(), port: running.at.port() };
    let config = std::sync::Arc::new(running.client_config());
    let (ctx, trust) = (context(), pod_tls::Trust::caller(config).expect("no ALPN"));
    let ctx = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: LIMIT };
    give(&ctx, &list(OWNER, 1, &[LAPTOP, LAB])).await.expect("the relay takes the list");
    let lab = machine(LAB);
    let near = "weur".parse().expect("a hint");
    let pair = Member::new(&ctx, owner_id(OWNER), &lab).pair_near(Some(&near)).await.expect("a pair");
    assert_eq!((pair.location_hint(), pair.edge_colo()), (None, None), "podrelay is one place");
    let (online, mut joined) = tokio::sync::mpsc::unbounded_channel();
    let say = move |line: String| drop(online.send(line));
    let mut node = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: ctx.ctx,
        timeout: LIMIT,
        settings: Settings::default(),
        repair: None,
        wire: Wire::Tls,
        say: Some(&say),
    };
    let handler: std::sync::Arc<ChannelHandler> = std::sync::Arc::new(channel(1).0);
    let removed = async {
        assert!(joined.recv().await.expect("a line").starts_with("online"));
        let drawn = Member::new(&ctx, owner_id(OWNER), &lab).leg(&lab.public()).await.expect("a leg");
        give(&ctx, &list(OWNER, 2, &[LAPTOP])).await.expect("the relay takes the new list");
        drawn
    };
    let both = async { tokio::join!(run(&mut node, handler, std::future::pending()), removed) };
    let (exit, drawn) = tokio::time::timeout(LIMIT, both).await.expect("the node ends");
    let Exit::Forbidden(why) = exit else { panic!("{exit:?}") };
    let (refusal, before) = why.split_once("; before that, ").expect("both parts");
    assert_eq!(refusal, "the relay refused the node's token (403: reverse: forbidden)");
    assert_eq!(before, "the relay closed the node's socket (relay close 1008: not a member of the net)");

    let config = OperatorConfig {
        relay: &relay,
        name: &drawn.name,
        connect_token: drawn.token(),
        trust: &trust,
        ctx: ctx.ctx,
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::Tls,
    };
    let error = operator::run(&config, tokio::io::duplex(64).0).await.expect_err("a token of before the removal");
    let why = drawn.refused(&error).expect("the words of a refused token");
    assert!(why.contains("(403: reverse: forbidden)") && why.contains("the net removed one of the two"), "{why}");
}

/// The daemon's router has the path of a leg for a relay of one list.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_daemon_routes_a_leg_by_the_key_of_a_node() {
    let running = common::daemon(Admission::Open, 64).await;
    let path = format!("/v1/leg/{}", machine(LAB).public().hex());
    let name = common::NAMES[0];
    let request = format!("POST {path} HTTP/1.1\r\nHost: {name}\r\nConnection: close\r\nContent-Length: 2\r\n\r\n{{}}");
    let answer = running.ask(name, &request).await;
    assert!(answer.starts_with("HTTP/1.1 403 ") && answer.contains("only to the keys that it mints for"), "{answer}");
}
