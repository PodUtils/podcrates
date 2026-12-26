//! A link that takes no packet holds the segments of the stack. It loses no
//! retransmit (T-4572).

use smoltcp::wire::TcpControl;

use super::peer::{PEER, Peer, Segment};
use super::*;
use crate::device::LINK_OUTBOUND;

const LIMIT: Duration = Duration::from_secs(5);

/// Fill the outbound queue with the RSTs of a closed port.
async fn fill(net: &NetStack) {
    let mut closed = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 9));
    closed.port = 9;
    (0..LINK_OUTBOUND + 8).for_each(|_| closed.send(TcpControl::Syn, &[]));
    let full = async {
        while !net.link_out().is_full() || !net.link_in().is_empty() {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    tokio::time::timeout(LIMIT, full).await.expect("the queue does not fill");
}

/// A connect of the stack to `port` of the peer, after its handshake.
async fn opened(net: &NetStack, port: u16) -> (TcpStream, Peer) {
    let mut stream = net.connect(SocketAddr::new(PEER.ip(), port)).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), stream.local_addr());
    peer.port = port;
    peer.open(true).await;
    // The ACK of the SYN-ACK.
    assert_eq!(peer.next().await.len, 0);
    tokio::time::timeout(LIMIT, stream.established()).await.expect("no handshake").unwrap();
    (stream, peer)
}

/// Three ACKs of one number ask for a segment again. The link has no room at
/// that time: the segment goes when it has.
#[tokio::test]
async fn a_fast_retransmit_that_finds_no_room_goes_later() {
    let net = NetStack::over_link(StackConfig::default());
    let (mut stream, peer) = opened(&net, 4001).await;
    let first = peer.ack.unwrap();
    stream.write_all(&[7; 4000]).await.unwrap();
    let mut sent = 0;
    while sent < 4000 {
        sent += peer.next().await.len;
    }
    fill(&net).await;
    (0..3).for_each(|_| peer.send_at(peer.seq, TcpControl::None, &[]));
    tokio::time::sleep(Duration::from_millis(50)).await;
    // Room for the segment. Its timer went off with the three ACKs, so
    // nothing else sends it.
    net.link_out().clear();
    peer.send_at(peer.seq, TcpControl::None, &[]);
    let again = async {
        loop {
            let packet = Segment::parse(&net.link_out().recv().await);
            if packet.from == peer.stack && packet.len > 0 {
                return packet.seq;
            }
        }
    };
    let seq = tokio::time::timeout(LIMIT, again).await.expect("the segment never goes again");
    assert_eq!(seq, first);
}
