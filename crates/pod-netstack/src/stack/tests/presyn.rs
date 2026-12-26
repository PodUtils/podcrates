//! A segment of the peer that comes before the stack told its window: the own
//! SYN waits at a full link, or a RST gave a listen socket back (T-4564).

use smoltcp::wire::{TcpControl, TcpSeqNumber};

use super::peer::{PEER, Peer, Segment, bytes};
use super::*;
use crate::device::LINK_OUTBOUND;

const LIMIT: Duration = Duration::from_secs(5);

/// A stack whose outbound queue is full.
async fn with_a_full_link(config: StackConfig) -> NetStack {
    let net = NetStack::over_link(config);
    let mut closed = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 9));
    // Each SYN to a closed port gives one RST.
    (0..LINK_OUTBOUND + 8).for_each(|_| closed.send(TcpControl::Syn, &[]));
    let full = async {
        while !net.link_out().is_full() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(LIMIT, full).await.expect("the queue does not fill");
    net
}

/// The next segment of the stack to the port of `peer`.
async fn answer(net: &NetStack, peer: &Peer) -> Segment {
    loop {
        let packet = tokio::time::timeout(LIMIT, net.link_out().recv()).await.expect("no segment in 5 s");
        // The RSTs of the closed port come first.
        if Segment::parse(&packet).from == peer.stack {
            return Segment::parse(&packet);
        }
    }
}

/// The link takes no packet, so the SYN of a connect waits in its socket. A
/// SYN of the peer then comes first.
#[tokio::test]
async fn a_syn_of_the_peer_before_the_own_syn_stops_no_stack() {
    let mut net = with_a_full_link(StackConfig::default()).await;
    let stream = net.connect(PEER).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), stream.local_addr());
    peer.send(TcpControl::Syn, &[]);
    let stopped = tokio::time::timeout(Duration::from_secs(1), net.stopped()).await;
    assert!(stopped.is_err(), "{stopped:?}");
    assert_eq!(net.stats().panics, 0);
    net.shutdown().await;
}

/// Two SYNs that cross give one connection, also when the SYN of the stack
/// did not leave yet: its SYN-ACK goes when the link takes packets again.
#[tokio::test]
async fn two_syns_that_cross_give_a_connection() {
    for held in [false, true] {
        let mut net = if held {
            with_a_full_link(StackConfig::default()).await
        } else {
            NetStack::over_link(StackConfig::default())
        };
        let mut stream = net.connect(PEER).await.unwrap();
        let mut peer = Peer::new(net.link_in(), net.link_out(), stream.local_addr());
        if !held {
            assert_eq!((answer(&net, &peer).await.control, peer.ack), (TcpControl::Syn, None));
        }
        peer.send(TcpControl::Syn, &[]);
        if held {
            // Some passes of the reactor at the full link.
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let head = answer(&net, &peer).await;
        assert_eq!((head.control, head.ack), (TcpControl::Syn, Some(peer.seq)), "held {held}");
        peer.ack = Some(head.seq + 1);
        peer.send(TcpControl::Psh, b"ping");
        tokio::time::timeout(LIMIT, stream.established()).await.expect("no handshake").unwrap();
        let mut got = [0u8; 4];
        tokio::time::timeout(LIMIT, stream.read_exact(&mut got)).await.expect("no data").unwrap();
        assert_eq!(&got, b"ping");
        assert_eq!(net.stats().panics, 0);
        net.shutdown().await;
    }
}

/// A handshake that a RST ends gives its listen socket back. The next peer of
/// that socket gets a scaled window, and nothing of the window of the first
/// one stays: a segment that comes before the SYN-ACK is in no window.
///
/// The peer must know the first sequence number of the stack for it. Two
/// stacks with one seed choose the same.
#[tokio::test]
async fn a_listen_socket_keeps_nothing_of_a_handshake_that_a_reset_ended() {
    let size = 128 << 10;
    let (mut first, mut scale) = (None, None);
    for guess in [false, true] {
        let mut net = NetStack::over_link(StackConfig { tcp_buffer: size, random_seed: 7, ..StackConfig::default() });
        let mut listener = net.listen(at(LOCAL_IP, 80)).await.unwrap();
        let mut one = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
        // The first peer scales no window.
        one.scale = None;
        one.seq = TcpSeqNumber(1 << 30);
        one.open(false).await;
        one.send(TcpControl::Rst, &[]);
        let mut two = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
        two.port += 1;
        if guess {
            // The SYN, and data far behind the buffer, in one pass.
            two.send(TcpControl::Syn, &[]);
            two.ack = first;
            two.send_at(two.seq + size + 1, TcpControl::None, &bytes(size + 1, 100));
        } else {
            let head = two.open(false).await;
            (first, scale) = (two.ack, head.scale);
        }
        two.send(TcpControl::None, &[]);
        let stream = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept");
        let mut stream = stream.unwrap_or_else(|_| panic!("{:?}", net.stop_reason()));
        // Each byte up to that segment, then some more.
        for at in (0..size + 10_000).step_by(10_000) {
            two.send(TcpControl::None, &bytes(at, 10_000));
            let mut got = vec![0; 10_000];
            tokio::time::timeout(LIMIT, stream.read_exact(&mut got)).await.expect("no data").unwrap();
            assert!(got == bytes(at, got.len()), "the app reads other bytes after byte {at}");
        }
        assert_eq!(net.stats().panics, 0);
        net.shutdown().await;
    }
    assert!(scale > Some(0), "the window of the next peer has no scale");
}
