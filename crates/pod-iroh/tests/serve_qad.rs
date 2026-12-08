//! QUIC address discovery of the server road (feature `server`): iroh-relay's
//! own QUIC server on a socket that the test bound tells a client of
//! iroh-relay's code its own address; the rate bound of each source lets a
//! burst through and ignores the attempt after it.

use std::net::{Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use iroh_relay::quic::{QUIC_ADDR_DISC_CLOSE_CODE, QUIC_ADDR_DISC_CLOSE_REASON, QuicClient};
use iroh_relay::server::QuicAdmit;
use n0_future::StreamExt;
use pod_iroh::serve::qad::{self, SourceLimit};
use pod_turn::stun::Rates;

const LIMIT: Duration = Duration::from_secs(20);

fn tls() -> rustls::ServerConfig {
    let (cert, key) = pod_iroh::test_relay::self_signed("localhost").unwrap();
    rustls::ServerConfig::builder_with_provider(Arc::new(pod_tls::crypto::ring_classical()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert], key.into())
        .unwrap()
}

/// No refill (`per_source: 0`): the burst is a count, so a slow host cannot
/// refill it.
fn rates(burst: u32) -> Rates {
    Rates { per_source: 0, source_burst: burst, total: 1000, total_burst: 1000, sources: 16 }
}

/// A client endpoint on the loopback, its address, and iroh-relay's client
/// of QUIC address discovery over it.
fn client() -> (noq::Endpoint, SocketAddr, QuicClient) {
    let endpoint = noq::Endpoint::client((Ipv4Addr::LOCALHOST, 0).into()).unwrap();
    let addr = endpoint.local_addr().unwrap();
    let quic = QuicClient::new(endpoint.clone(), iroh_relay::tls::make_dangerous_client_config());
    (endpoint, addr, quic)
}

/// The address that the server observed for `quic`, or `None` when it gave
/// no answer within `wait`.
async fn observed(quic: &QuicClient, server: SocketAddr, wait: Duration) -> Option<SocketAddr> {
    let asked = async {
        let conn = quic.create_conn(server, "localhost").await.ok()?;
        let seen = conn.observed_external_addr().next().await;
        conn.close(QUIC_ADDR_DISC_CLOSE_CODE, QUIC_ADDR_DISC_CLOSE_REASON);
        seen.map(|addr| SocketAddr::new(addr.ip().to_canonical(), addr.port()))
    };
    tokio::time::timeout(wait, asked).await.ok().flatten()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_learns_its_own_address_from_the_server_on_the_caller_s_socket() {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bound = socket.local_addr().unwrap();
    let server = qad::spawn(socket, tls(), Rates::default()).await.expect("the server of QUIC address discovery");
    assert_eq!(server.addr(), bound, "the server runs on the caller's socket");
    let (endpoint, addr, quic) = client();
    assert_eq!(observed(&quic, bound, LIMIT).await, Some(addr));
    endpoint.wait_idle().await;
    server.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_attempt_past_the_burst_of_its_source_gets_no_answer() {
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let bound = socket.local_addr().unwrap();
    let server = qad::spawn(socket, tls(), rates(1)).await.expect("the server of QUIC address discovery");
    let (_first, addr, quic) = client();
    assert_eq!(observed(&quic, bound, LIMIT).await, Some(addr), "the burst lets the first attempt through");
    let (_second, _, quic) = client();
    assert_eq!(observed(&quic, bound, Duration::from_secs(1)).await, None, "the next attempt gets no answer");
    server.shutdown().await;
}

#[test]
fn the_bound_counts_each_source_apart() {
    let limit = SourceLimit::new(rates(2));
    let (a, b): (SocketAddr, SocketAddr) = ("192.0.2.1:7000".parse().unwrap(), "192.0.2.2:7000".parse().unwrap());
    assert!(limit.admit(a) && limit.admit(a), "a burst of 2");
    assert!(!limit.admit(a), "the third attempt of one source within a second");
    // Another port of the same address is the same source.
    assert!(!limit.admit("192.0.2.1:7001".parse().unwrap()));
    assert!(limit.admit(b), "another source has its own burst");
}
