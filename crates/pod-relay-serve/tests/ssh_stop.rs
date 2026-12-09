//! A planned stop of the ssh road (`Ssh::restart`, which `Daemon::stop` runs
//! at SIGTERM): each WebSocket of the forward road (also one that waits for
//! its first bytes with `?dial=lazy`), of the resumable layer, of the
//! mailbox and of the reverse road gets `1012 relay restarting`, which its
//! client tells apart from a lost link, and the stop ends once each client
//! answered. A socket that upgrades after the stop began gets its `1012` at
//! once. podssh's role closed its reverse sockets alone so
//! (`relay_serve_contract.rs`, `a_planned_stop_closes_each_socket_with_1012`,
//! ported here); the pair outlives the stop.

mod ssh_harness;

use std::time::Duration;

use pod_relay_core::ssh::stop::{CODE, REASON};
use pod_ws::client::ConnectError;
use pod_ws::session::RelaySession;
use ssh_harness::{LIMIT, Role, greeting, next, token, until_close};
use tokio::net::TcpStream;

/// The next frame of `socket` as JSON text.
async fn text(socket: &RelaySession<TcpStream>) -> serde_json::Value {
    let (opcode, payload) = next(socket).await.expect("a frame");
    assert_eq!(opcode, pod_ws::frame::OPCODE_TEXT, "{:?}", String::from_utf8_lossy(&payload));
    serde_json::from_slice(&payload).expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_stop_closes_each_websocket_of_the_road_with_1012() {
    let role = Role::private().await;
    let port = greeting("SSH-2.0-stop\r\n").await;
    let token = token();
    let forward = role.socket(&format!("/connect/127.0.0.1/{port}"), &token).await.expect("a forward session");
    let (_, banner) = next(&forward).await.expect("the target's first bytes");
    assert_eq!(banner, b"SSH-2.0-stop\r\n");
    let lazy = role.socket(&format!("/connect/127.0.0.1/{port}?dial=lazy"), &token).await.expect("a lazy session");
    let layer = role.socket(&format!("/v1/layer/127.0.0.1/{port}"), &token).await.expect("a link of the layer");
    let mailbox = role.socket("/v1/mailbox", &token).await.expect("a client of the mailbox");
    let (_, welcome) = next(&mailbox).await.expect("the mailbox's welcome");
    assert!(String::from_utf8_lossy(&welcome).contains("welcome"));
    let made = role.ssh.pairs.make(pod_relay_serve::ssh::now_ms()).expect("a pair");
    let node = role.socket(&format!("/v1/node/{}", made.name), &made.node).await.expect("the node's socket");
    let (_, hello) = next(&node).await.expect("the node's hello");
    assert!(String::from_utf8_lossy(&hello).contains("hello"));
    role.until_said("upgrade layer").await;

    let wait = Duration::from_secs(5);
    let stop = role.ssh.restart(wait);
    let (stopped, forward, lazy, layer, mailbox, node) = tokio::join!(
        stop,
        until_close(&forward, LIMIT),
        until_close(&lazy, LIMIT),
        until_close(&layer, LIMIT),
        until_close(&mailbox, LIMIT),
        until_close(&node, LIMIT),
    );
    assert!(stopped, "each Close went out, and each client answered it");
    let restart = (Some(CODE), REASON.to_string());
    for (name, (_, close)) in
        [("forward", forward), ("lazy", lazy), ("layer", layer), ("mailbox", mailbox), ("node", node)]
    {
        assert_eq!(close, restart, "{name}");
    }
    assert_eq!(role.ssh.stop.live(), 0, "each socket ended");
    assert!(role.said("end close 1012 relay restarting"), "the line of a session that the stop ended");

    // A session that upgrades once the stop began hears it at once.
    let started = std::time::Instant::now();
    let late = role.socket(&format!("/connect/127.0.0.1/{port}"), &token).await.expect("a late session");
    assert_eq!(until_close(&late, LIMIT).await.1, restart);
    assert!(started.elapsed() < LIMIT / 2, "at once: {:?}", started.elapsed());
}

/// PodUtils/podssh@T-255: a planned stop closes the node's socket and the
/// socket of an operator's ready session with `1012`, and waits for each
/// peer's answer to it; the pair stays, and its node joins it again once the
/// road let the old socket go.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_stop_closes_each_socket_with_1012() {
    let role = Role::private().await;
    let made = role.ssh.pairs.make(pod_relay_serve::ssh::now_ms()).expect("a pair");
    let node = role.socket(&format!("/v1/node/{}", made.name), &made.node).await.expect("the node's socket");
    assert_eq!(text(&node).await["type"], "hello");
    let operator =
        role.socket(&format!("/v1/connect/{}", made.name), &made.connect).await.expect("the operator's socket");
    let open = text(&node).await;
    assert_eq!(open["type"], "open", "{open}");
    let id = open["id"].as_str().expect("an id");
    node.send_text(&format!(r#"{{"type":"ready","id":"{id}"}}"#)).await.unwrap();
    assert_eq!(text(&operator).await["type"], "ready");
    let stop = role.ssh.restart(Duration::from_secs(5));
    let (stopped, (_, operator_saw), (_, node_saw)) =
        tokio::join!(stop, until_close(&operator, LIMIT), until_close(&node, LIMIT));
    assert!(stopped, "each Close went out, and each peer answered it");
    assert_eq!(operator_saw, (Some(CODE), REASON.to_string()));
    assert_eq!(node_saw, (Some(CODE), REASON.to_string()));
    for _ in 0..100 {
        match role.socket(&format!("/v1/node/{}", made.name), &made.node).await {
            Ok(_) => return,
            Err(ConnectError::Refused { status: 409, .. }) => tokio::time::sleep(Duration::from_millis(50)).await,
            Err(other) => panic!("the pair outlives a planned stop: {other}"),
        }
    }
    panic!("the old node's socket was held for 5 s");
}
