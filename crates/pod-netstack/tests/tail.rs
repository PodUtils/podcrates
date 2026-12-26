//! A reader that stands still for longer than TIME-WAIT, its own write side
//! closed first, reads each byte of the peer and then the end (T-4582).

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::time::Duration;

use pod_netstack::{NetStack, StackConfig, TcpStream};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const LIMIT: Duration = Duration::from_secs(20);
/// smoltcp ends a TIME-WAIT after 10 s.
const STILL: Duration = Duration::from_secs(12);
/// Writes of one byte: each is an event, and the channel to the app is full
/// after 64. What comes behind them waits in the socket.
const EVENTS: usize = 100;
const BEHIND: usize = 20_000;

#[tokio::test]
async fn a_reader_that_stands_still_past_time_wait_loses_no_byte() {
    let ip = Ipv4Addr::new(10, 66, 0, 2);
    let net = NetStack::loopback_with(StackConfig { local_v4: ip, ..StackConfig::default() });
    let at = SocketAddr::new(IpAddr::V4(ip), 9000);
    let mut listener = net.listen(at).await.unwrap();
    let mut still = net.connect(at).await.unwrap();
    let mut peer = listener.accept().await.unwrap();
    still.established().await.unwrap();
    // The side that ends first is the one that passes TIME-WAIT.
    TcpStream::shutdown(&still);
    let mut end = Vec::new();
    tokio::time::timeout(LIMIT, peer.read_to_end(&mut end)).await.expect("no end").unwrap();
    // With no delay each write is a segment of its own, and so an event.
    peer.set_nodelay(true);
    let mut sent = Vec::new();
    for n in 0..EVENTS {
        peer.write_all(&[n as u8]).await.unwrap();
        sent.push(n as u8);
        tokio::time::sleep(Duration::from_millis(15)).await;
    }
    let behind: Vec<u8> = (0..BEHIND).map(|n| (n % 249) as u8).collect();
    peer.write_all(&behind).await.unwrap();
    sent.extend(&behind);
    TcpStream::shutdown(&peer);
    tokio::time::sleep(STILL).await;
    let mut got = Vec::new();
    let read = tokio::time::timeout(LIMIT, still.read_to_end(&mut got)).await;
    read.expect("no end").expect("a clean end");
    assert_eq!(got.len(), sent.len(), "the end came before {} bytes", sent.len() - got.len());
    assert!(got == sent, "the app reads other bytes");
}
