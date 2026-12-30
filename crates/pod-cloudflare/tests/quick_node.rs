//! A node keeps one name when the UDP edge stops.
#![cfg(feature = "standin")]

use std::sync::Arc;
use std::time::Duration;

use pod_cloudflare::ingress::{Ingress, Service};
use pod_cloudflare::standin::{Reply, Standin};
use pod_cloudflare::tunnel::{LegKind, QuickConfig, QuickState, start_quick};
use pod_cloudflare::udp::Choice;
use tokio::time::timeout;

const LIMIT: Duration = Duration::from_secs(20);

fn config(standin: &Standin) -> QuickConfig {
    let mut config = QuickConfig::new(Ingress::new().catch_all(Service::Status(204)));
    config.service_url.clone_from(&standin.api_url);
    config
}

#[test]
fn another_protocol_registers_the_same_name_after_loss() {
    pod_testkit::need_loopback!();
    let standin = Standin::start_quic().unwrap();
    let (mut host, _) = standin.host(true, None);
    host.settings.udp = Choice::On;
    standin.block_on(async {
        let handle = start_quick(Arc::new(host), config(&standin)).await.unwrap();
        let name = handle.hostname().to_owned();
        let mut state = handle.state();
        assert!(matches!(state.borrow()[0], QuickState::Online { leg: LegKind::QuicDirect, .. }));
        standin.stop_quic();
        timeout(LIMIT, state.wait_for(|s| matches!(&s[0], QuickState::Connecting { cause: Some(_) })))
            .await
            .unwrap()
            .unwrap();
        timeout(LIMIT, state.wait_for(|s| matches!(s[0], QuickState::Online { leg: LegKind::H2Direct, .. })))
            .await
            .unwrap()
            .unwrap();
        let reply = standin.edge.visit(&name, "GET", "/", &[], vec![]).await.unwrap();
        assert_eq!(reply.status, 204);
        assert_eq!(standin.api.hits(), 1);
        assert!(
            standin.edge.registrations.lock().unwrap().iter().all(|r| r.tunnel_id.to_string() == handle.issued().id)
        );
        handle.shutdown().await;
        assert_eq!(state.borrow()[0], QuickState::Stopped);
        assert!(standin.edge.wait_closed(&name, LIMIT).await);
    });
}

#[test]
fn a_final_refusal_ends_the_node_with_the_edge_cause() {
    pod_testkit::need_loopback!();
    let standin = Standin::start_quic().unwrap();
    let (mut host, _) = standin.host(true, None);
    host.settings.udp = Choice::On;
    standin.block_on(async {
        let handle = start_quick(Arc::new(host), config(&standin)).await.unwrap();
        standin.edge.answer(Reply::Refuse("the tunnel was removed".into()));
        let mut state = handle.state();
        standin.stop_quic();
        timeout(
            LIMIT,
            state
                .wait_for(|s| matches!(&s[0], QuickState::Ended { cause, class: pod_core::Class::Refused } if cause.contains("the tunnel was removed"))),
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!(standin.api.hits(), 1);
        handle.shutdown().await;
    });
}

#[test]
fn the_second_connection_and_a_handoff_use_the_issued_tunnel() {
    pod_testkit::need_loopback!();
    let standin = Standin::start();
    let (host, _) = standin.host(true, None);
    let host = Arc::new(host);
    let mut first = config(&standin);
    first.connections = 2;
    standin.block_on(async {
        let handle = start_quick(host.clone(), first).await.unwrap();
        let mut state = handle.state();
        timeout(LIMIT, state.wait_for(|s| s.iter().all(|state| matches!(state, QuickState::Online { .. }))))
            .await
            .unwrap()
            .unwrap();
        {
            let registrations = standin.edge.registrations.lock().unwrap();
            assert_eq!(registrations.len(), 2);
            assert_eq!(registrations[0].client_id.len(), 16);
            assert!(registrations[0].client_id == registrations[1].client_id);
        }
        let mut resume = config(&standin);
        resume.issued = Some(handle.issued().clone());
        handle.shutdown().await;
        let next = start_quick(host, resume).await.unwrap();
        assert_eq!(standin.api.hits(), 1);
        assert_eq!(standin.edge.connected(next.hostname()), 1);
        next.shutdown().await;
    });
}

#[test]
fn the_start_future_fits_a_node_session() {
    pod_testkit::need_loopback!();
    let standin = Standin::start();
    let (host, _) = standin.host(true, None);
    let future = start_quick(Arc::new(host), config(&standin));
    let size = std::mem::size_of_val(&future);
    assert!(size <= 10 << 10, "{size} bytes");
}

#[test]
fn a_retryable_registration_does_not_request_another_name() {
    pod_testkit::need_loopback!();
    let standin = Standin::start();
    standin.edge.script([Reply::RefuseRetry { cause: "name still pending".into(), after: Duration::ZERO }]);
    let (host, _) = standin.host(true, None);
    standin.block_on(async {
        let began = std::time::Instant::now();
        let handle = start_quick(Arc::new(host), config(&standin)).await.unwrap();
        assert!(began.elapsed() >= Duration::from_secs(1));
        assert_eq!(standin.api.hits(), 1);
        assert_eq!(standin.edge.registrations.lock().unwrap().len(), 2);
        handle.shutdown().await;
    });
}
