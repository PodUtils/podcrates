//! The STUN responder on a loopback UDP socket: a Binding request gets the
//! client's address, a datagram that is not one gets nothing, and a flood
//! from one source is cut at its burst.

use std::time::Duration;

use pod_turn::stun::{self, Rates};
use tokio::net::UdpSocket;

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(300);

async fn responder(rates: Rates) -> std::net::SocketAddr {
    let socket = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let at = socket.local_addr().unwrap();
    tokio::spawn(stun::serve(socket, rates));
    at
}

#[tokio::test]
async fn a_binding_request_gets_its_address_over_the_loopback() {
    let at = responder(Rates::default()).await;
    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    client.send_to(b"no stun", at).await.unwrap();
    let id = [9u8; 12];
    client.send_to(&stun::binding_request(&id), at).await.unwrap();
    let mut buffer = [0u8; 256];
    let (n, _) = tokio::time::timeout(WAIT, client.recv_from(&mut buffer)).await.unwrap().unwrap();
    let read = stun::decode(&buffer[..n]).unwrap();
    assert_eq!((read.kind, read.id), (stun::BINDING_SUCCESS, id), "the first answer is the request's");
    assert_eq!(read.mapped().unwrap().unwrap(), client.local_addr().unwrap());
}

#[tokio::test]
async fn a_flood_from_one_source_gets_its_burst_alone() {
    let rates = Rates { per_source: 1, source_burst: 3, ..Rates::default() };
    let at = responder(rates).await;
    let client = UdpSocket::bind("127.0.0.1:0").await.unwrap();
    for i in 0..20u8 {
        client.send_to(&stun::binding_request(&[i; 12]), at).await.unwrap();
    }
    let mut buffer = [0u8; 256];
    let mut answers = 0;
    while let Ok(got) = tokio::time::timeout(QUIET, client.recv_from(&mut buffer)).await {
        got.unwrap();
        answers += 1;
    }
    // Each second gives one more token; the read stops after a quiet time
    // shorter than that.
    assert!((3..=4).contains(&answers), "{answers} answers");
}
