//! A link that takes no packet holds the segments of the stack. It loses no
//! retransmit (T-4572), stops no time limit, makes no loop, and gives its room
//! to each socket in turn (T-4568).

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

/// Three connections with data for a peer that keeps the link open and reads
/// nothing. Each app gets the end at the time limit, and the queue does not
/// grow. When room comes, each RST goes, and the stack frees each socket.
#[tokio::test]
async fn a_full_link_stops_no_time_limit() {
    let limit = Duration::from_millis(600);
    let mut net = NetStack::over_link(StackConfig { tcp_timeout: Some(limit), ..StackConfig::default() });
    let mut open = Vec::new();
    for port in [4001, 4002, 4003] {
        open.push(opened(&net, port).await);
    }
    fill(&net).await;
    for (stream, _) in &mut open {
        stream.write_all(&[7; 4000]).await.unwrap();
    }
    let start = std::time::Instant::now();
    for (at, (stream, _)) in open.iter_mut().enumerate() {
        let how = tokio::time::timeout(LIMIT, stream.closed()).await;
        assert_eq!(how, Ok(Closed::TimedOut), "connection {at} lives past its time limit");
        let read = tokio::time::timeout(LIMIT, stream.read(&mut [0; 1])).await;
        let err = read.expect("a read waits for ever").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::TimedOut, "{err}");
        assert!(stream.write_all(&[7; 1]).await.is_err(), "a write goes nowhere");
    }
    assert!(start.elapsed() < pod_testkit::host::scaled(2 * limit), "{:?}", start.elapsed());
    assert_eq!((net.link_out().len(), net.socket_count().0), (LINK_OUTBOUND, 3));
    net.link_out().clear();
    let mut resets = Vec::new();
    while resets.len() < 3 {
        let packet = tokio::time::timeout(LIMIT, net.link_out().recv()).await.expect("no RST");
        if is_reset(&packet) {
            resets.push(Segment::parse(&packet).from);
        }
    }
    resets.sort();
    let mut locals: Vec<_> = open.iter().map(|(stream, _)| stream.local_addr()).collect();
    locals.sort();
    assert_eq!(resets, locals);
    assert_eq!(settle(&net, 0).await, 0, "a socket stays");
    net.shutdown().await;
}

/// While the link has no room, the stack looks at its time limits some times
/// in a second, and not in a loop. Room wakes it at once, also with a long
/// time between two polls.
#[tokio::test]
async fn a_full_link_makes_no_loop_and_room_wakes_the_stack() {
    let long = Duration::from_secs(3600);
    let mut net = NetStack::over_link(StackConfig { max_poll_interval: long, ..StackConfig::default() });
    let (mut stream, peer) = opened(&net, 4001).await;
    fill(&net).await;
    stream.write_all(&[7; 4000]).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = net.device_stats().tx_held;
    tokio::time::sleep(Duration::from_secs(1)).await;
    let passes = net.device_stats().tx_held - before;
    // Two for each look: one before the service of the sockets, one after it.
    assert!((1..=40).contains(&passes), "{passes} passes in a second with no room");
    let start = std::time::Instant::now();
    net.link_out().clear();
    let segment = tokio::time::timeout(LIMIT, peer.next()).await.expect("the data waits for a timer");
    assert_eq!(segment.len, 1240);
    assert!(start.elapsed() < Duration::from_millis(80), "{:?} after the room came", start.elapsed());
    net.shutdown().await;
}

/// Six connections with much data over a link with room for four packets. The
/// link takes one packet at a time: each connection gets its part.
#[test]
fn the_sockets_take_the_room_in_turn() {
    let config = StackConfig { nodelay: true, ..StackConfig::default() };
    let mut lab = super::storm::Lab::over(config.clone(), LinkDevice::tunnel_bounded(config.mtu, 4));
    let mut open = Vec::new();
    for port in 4001..4007 {
        let (reply, mut stream) = oneshot::channel();
        lab.core.handle(Command::Connect { remote: SocketAddr::new(PEER.ip(), port), local_port: 0, reply });
        let stream = stream.try_recv().unwrap().unwrap();
        lab.pass(0);
        let mut peer = Peer::new(lab.into.clone(), lab.out.clone(), stream.local_addr());
        peer.port = port;
        let syn = Segment::parse(&lab.out.pop().expect("no SYN"));
        peer.ack = Some(syn.seq + 1);
        peer.send(TcpControl::Syn, &[]);
        lab.pass(0);
        lab.out.clear();
        open.push((stream, 0u32));
    }
    for (stream, _) in &open {
        stream.write_tx.try_send(vec![7; 60_000]).unwrap();
    }
    for _ in 0..180 {
        lab.pass(0);
        let counts: Vec<u32> = open.iter().map(|(_, sent)| *sent).collect();
        let packet = lab.out.pop().unwrap_or_else(|| panic!("the link has nothing to send after {counts:?}"));
        let packet = Segment::parse(&packet);
        let (_, sent) = open.iter_mut().find(|(stream, _)| stream.local_addr() == packet.from).unwrap();
        *sent += 1;
    }
    let sent: Vec<u32> = open.iter().map(|(_, sent)| *sent).collect();
    assert!(sent.iter().all(|sent| (25..=35).contains(sent)), "{sent:?} packets of 180");
}

/// A connection to an address that only its listener made the stack own, and
/// that listener is gone. Its RST waits for room and still goes (T-4578). The
/// stack then gives the address back.
#[tokio::test]
async fn the_address_of_a_listener_stays_for_a_reset() {
    let own = at("10.66.0.7".parse().unwrap(), 80);
    let config = StackConfig { tcp_timeout: Some(Duration::from_millis(600)), ..StackConfig::default() };
    let mut net = NetStack::over_link(config);
    let mut listener = net.listen(own).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), own);
    peer.open(false).await;
    peer.send(TcpControl::None, &[]);
    let stream = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
    drop(listener);
    fill(&net).await;
    assert_eq!(tokio::time::timeout(LIMIT, stream.closed()).await, Ok(Closed::TimedOut));
    // The app has the end: the connection is gone, and its socket waits.
    tokio::time::sleep(Duration::from_millis(300)).await;
    net.link_out().clear();
    let reset = async { while !(is_reset(&net.link_out().recv().await)) {} };
    tokio::time::timeout(LIMIT, reset).await.expect("the RST is lost");
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    // A SYN to the address finds no owner, and gets no answer.
    let mut late = Peer::new(net.link_in(), net.link_out(), own);
    late.send(TcpControl::Syn, &[]);
    let answer = tokio::time::timeout(Duration::from_millis(300), net.link_out().recv()).await;
    assert!(answer.is_err(), "the stack keeps the address");
    net.shutdown().await;
}
