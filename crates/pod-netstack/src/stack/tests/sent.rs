//! `TcpStream::reset_when_sent` (T-4594): the peer gets each byte and then a
//! reset, not a clean end; and each edge of the wait for its acknowledgement.

use std::sync::atomic::AtomicUsize;

use smoltcp::wire::TcpControl;

use super::burst::{gated, stop};
use super::closed::accepted;
use super::peer::{Peer, Segment, bytes};
use super::*;

const LIMIT: Duration = Duration::from_secs(20);

/// The settings of a stack whose dropped streams wait for `ms`.
fn linger(ms: u64) -> StackConfig {
    StackConfig { linger: Duration::from_millis(ms), ..StackConfig::default() }
}

/// `work`, in the time limit.
async fn soon<T>(what: &str, work: impl Future<Output = T>) -> T {
    let limit = pod_testkit::host::scaled(LIMIT);
    tokio::time::timeout(limit, work).await.unwrap_or_else(|_| panic!("{what} waits for ever"))
}

/// Write `data` in blocks: each is one message to the reactor, whatever its
/// size, and a full channel holds the writer.
async fn write_blocks(stream: &mut TcpStream, data: &[u8]) {
    for block in data.chunks(16 * 1024) {
        stream.write_all(block).await.unwrap();
    }
}

/// The bytes that `stream` gives, and how it ends.
async fn read_all(stream: &mut TcpStream, pause: Duration) -> (Vec<u8>, Result<(), io::ErrorKind>) {
    let (mut got, mut buffer) = (Vec::new(), vec![0u8; 16 * 1024]);
    loop {
        match soon("a read", stream.read(&mut buffer)).await {
            Ok(0) => return (got, Ok(())),
            Ok(n) => got.extend_from_slice(&buffer[..n]),
            Err(err) => return (got, Err(err.kind())),
        }
        if !pause.is_zero() {
            tokio::time::sleep(pause).await;
        }
    }
}

/// The next segment of the stack that has no byte that the peer has: the
/// stack can send a segment again before it sees the ACK.
async fn after(peer: &Peer) -> Segment {
    loop {
        let segment = peer.next().await;
        if segment.len == 0 {
            return segment;
        }
    }
}

/// Take segments until the peer has `len` bytes, and acknowledge none.
async fn take(peer: &Peer, len: usize) {
    let start = peer.ack.unwrap();
    let mut end = start;
    while end < start + len {
        let segment = peer.next().await;
        assert!(!matches!(segment.control, TcpControl::Rst | TcpControl::Fin), "{segment:?} before the bytes");
        end = end.max(segment.seq + segment.len);
    }
}

/// Acknowledge `len` more bytes.
fn acknowledge(peer: &mut Peer, len: usize) {
    peer.ack = Some(peer.ack.unwrap() + len);
    peer.send(TcpControl::None, &[]);
}

/// Each byte, and then a reset: nothing, a few bytes, and more than the send
/// buffer, the channel and the window hold; with a reader that starts late and
/// reads slowly, and with a link that loses packets. No FIN crosses the link,
/// `closed` tells that each byte arrived, and no socket stays.
#[tokio::test]
async fn each_byte_arrives_and_then_a_reset() {
    for (size, pause, loses) in
        [(0, 0, false), (5, 0, false), (2 << 20, 0, false), (2 << 20, 2, false), (400_000, 1, true), (5, 0, true)]
    {
        let what = format!("{size} bytes, pause {pause} ms, loss {loses}");
        let (fins, count) = (Arc::new(AtomicUsize::new(0)), AtomicUsize::new(0));
        let seen = fins.clone();
        let drops = move |packet: &[u8]| {
            let segment = Segment::parse(packet);
            if segment.control == TcpControl::Fin {
                seen.fetch_add(1, Ordering::Relaxed);
            }
            // The first of forty data segments, so that also the only one is lost.
            loses && segment.len > 0 && count.fetch_add(1, Ordering::Relaxed) % 40 == 0
        };
        let (server_net, client_net, gate, pumps) = gated(StackConfig::default(), drops);
        gate.notify_one();
        let mut listener = server_net.listen(at(LOCAL_IP, 8480)).await.unwrap();
        let (resting, _) = server_net.socket_count();
        let mut client = client_net.connect(at(LOCAL_IP, 8480)).await.unwrap();
        soon("the handshake", client.established()).await.unwrap();
        let mut server = soon("the accept", listener.accept()).await.unwrap();
        let closed = server.closed();
        let data = bytes(0, size);
        let sent = data.clone();
        let writer = tokio::spawn(async move {
            write_blocks(&mut server, &sent).await;
            server.reset_when_sent();
        });
        if pause > 0 {
            // The reader starts when its window is full.
            while client.held.room() > 0 {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        }
        let (got, end) = read_all(&mut client, Duration::from_millis(pause)).await;
        assert_eq!(got.len(), size, "{what}: the reset lost bytes");
        assert!(got == data, "{what}: the reader got other bytes");
        assert_eq!(end, Err(io::ErrorKind::ConnectionReset), "{what}");
        soon("the writer", writer).await.unwrap();
        assert_eq!(soon("closed", closed).await, Closed::Done, "{what}");
        assert_eq!(fins.load(Ordering::Relaxed), 0, "{what}: a FIN went");
        assert_eq!(settle(&server_net, resting).await, resting, "{what}: the socket of the sender stays");
        assert_eq!(settle(&client_net, 0).await, 0, "{what}: the socket of the reader stays");
        stop(server_net, client_net, pumps).await;
    }
}

/// With nothing that waits, the RST goes at once. A second call and a drop
/// after it change nothing; a write and a read of the kept stream fail.
#[tokio::test]
async fn a_reset_with_nothing_to_send_goes_at_once() {
    let (mut net, peer, mut stream) = accepted(StackConfig::default()).await;
    stream.reset_when_sent();
    stream.reset_when_sent();
    let error = stream.write_all(b"late").await.unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe, "{error}");
    let segment = peer.next().await;
    assert_eq!((segment.control, Some(segment.seq)), (TcpControl::Rst, peer.ack));
    assert_eq!(read_all(&mut stream, Duration::ZERO).await, (Vec::new(), Err(io::ErrorKind::ConnectionReset)));
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    stream.reset_when_sent();
    drop(stream);
    net.shutdown().await;
    assert!(peer.out.is_empty(), "a segment after the RST");
}

/// A copy writes in another task while a handle asks for the reset: a write that
/// began before the call has its place in the channel, and its bytes go before
/// the RST. A write that begins later fails.
#[tokio::test]
async fn a_write_that_began_before_the_call_goes_before_the_reset() {
    let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
    let closed = stream.closed();
    let write = stream.write_tx.clone().try_reserve_owned().unwrap();
    stream.reset_handle().reset_when_sent();
    let early = tokio::time::timeout(Duration::from_millis(100), peer.next()).await;
    assert!(early.is_err(), "{early:?} before the bytes of the write");
    drop(write.send(b"abc".to_vec()));
    stream.kick.notify_one();
    take(&peer, 3).await;
    acknowledge(&mut peer, 3);
    assert_eq!(after(&peer).await.control, TcpControl::Rst);
    assert_eq!(soon("closed", closed).await, Closed::Done);
    assert_eq!(stream.write_all(b"late").await.unwrap_err().kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    net.shutdown().await;
}

/// The RST waits for the acknowledgement, not for the send: the stack sends the
/// bytes again, and only their last ACK brings the RST. A handle asks for it
/// too, with the stream in another place, and a shutdown before it sends no FIN.
#[tokio::test]
async fn the_reset_waits_for_the_acknowledgement() {
    for shut in [false, true] {
        let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
        let (closed, handle) = (stream.closed(), stream.reset_handle());
        stream.write_all(b"abcdef").await.unwrap();
        if shut {
            TcpStream::shutdown(&stream);
        }
        handle.reset_when_sent();
        drop(stream);
        take(&peer, 6).await;
        // The retransmit: no RST and no FIN came in its place.
        take(&peer, 6).await;
        acknowledge(&mut peer, 3);
        take(&peer, 3).await;
        acknowledge(&mut peer, 3);
        let segment = after(&peer).await;
        assert_eq!((segment.control, Some(segment.seq)), (TcpControl::Rst, peer.ack), "after a shutdown: {shut}");
        assert_eq!(soon("closed", closed).await, Closed::Done);
        assert_eq!(settle(&net, 0).await, 0, "the socket stays");
        net.shutdown().await;
    }
}

/// A peer that takes nothing ends the wait, for a kept and for a dropped stream:
/// the linger, for a closed window whose probes get answers and for a peer that
/// is gone, and the TCP timeout. `closed` tells that bytes are missing.
#[tokio::test]
async fn a_peer_that_takes_nothing_does_not_hold_the_socket() {
    let timeout = Duration::from_millis(400);
    let timed = StackConfig { tcp_timeout: Some(timeout), ..StackConfig::default() };
    for (config, answers, keeps, want) in [
        (linger(400), true, true, Closed::Reset),
        (linger(400), false, false, Closed::Reset),
        (timed, false, false, Closed::TimedOut),
    ] {
        let (mut net, mut peer, mut stream) = accepted(config).await;
        if answers {
            peer.window = 0;
            peer.send(TcpControl::None, &[]);
        }
        let closed = stream.closed();
        stream.write_all(&bytes(0, 5000)).await.unwrap();
        stream.reset_when_sent();
        let _kept = keeps.then_some(stream);
        let reset = async {
            while peer.next().await.control != TcpControl::Rst {
                if answers {
                    peer.send(TcpControl::None, &[]);
                }
            }
        };
        soon("the RST", reset).await;
        assert_eq!(soon("closed", closed).await, want, "answers: {answers}");
        assert_eq!(settle(&net, 0).await, 0, "the socket stays, answers: {answers}");
        net.shutdown().await;
    }
}

/// A peer that sends and does not read before it sent all: the stack discards
/// its bytes, also for a kept stream, so its window stays open. The peer then
/// reads each byte and the reset.
#[tokio::test]
async fn a_peer_that_sends_meanwhile_gets_each_byte() {
    let (server_net, client_net, gate, pumps) = gated(StackConfig::default(), |_| false);
    gate.notify_one();
    let mut listener = server_net.listen(at(LOCAL_IP, 8481)).await.unwrap();
    let mut client = client_net.connect(at(LOCAL_IP, 8481)).await.unwrap();
    let mut server = soon("the accept", listener.accept()).await.unwrap();
    // More than the client holds: the wait goes on until the client reads.
    let data = bytes(0, 512 * 1024);
    soon("the write", write_blocks(&mut server, &data)).await;
    server.reset_when_sent();
    soon("the write of the peer", write_blocks(&mut client, &vec![1u8; 4 << 20])).await;
    let (got, end) = read_all(&mut client, Duration::ZERO).await;
    assert!(got == data, "{} of {} bytes", got.len(), data.len());
    assert_eq!(end, Err(io::ErrorKind::ConnectionReset));
    drop(server);
    stop(server_net, client_net, pumps).await;
}

/// The peer ends its side while the bytes wait: they go on, and the RST comes
/// after them. A RST of the peer then ends the wait. The kept stream reads no
/// clean end in both.
#[tokio::test]
async fn a_fin_of_the_peer_does_not_end_the_wait() {
    let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
    stream.write_all(b"abc").await.unwrap();
    stream.reset_when_sent();
    take(&peer, 3).await;
    peer.send(TcpControl::Fin, b"unread");
    take(&peer, 3).await;
    acknowledge(&mut peer, 3);
    let last = async {
        loop {
            let segment = after(&peer).await;
            assert_ne!(segment.control, TcpControl::Fin);
            if segment.control == TcpControl::Rst {
                return segment;
            }
        }
    };
    assert_eq!(Some(soon("the RST", last).await.seq), peer.ack);
    assert_eq!(read_all(&mut stream, Duration::ZERO).await, (Vec::new(), Err(io::ErrorKind::ConnectionReset)));
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    net.shutdown().await;
    let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
    stream.write_all(b"abc").await.unwrap();
    stream.reset_when_sent();
    take(&peer, 3).await;
    peer.send(TcpControl::Fin, b"unread");
    peer.send(TcpControl::Rst, &[]);
    assert_eq!(read_all(&mut stream, Duration::ZERO).await, (Vec::new(), Err(io::ErrorKind::ConnectionReset)));
    assert_eq!(soon("closed", stream.closed()).await, Closed::Reset, "no ACK of the bytes came");
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    net.shutdown().await;
}

/// Our FIN went out before the call, with or without its ACK: the RST goes at
/// once, behind the FIN. After the FIN of both sides, no RST goes.
#[tokio::test]
async fn a_reset_after_the_own_fin_goes_at_once() {
    for acknowledged in [false, true] {
        let (mut net, mut peer, stream) = accepted(StackConfig::default()).await;
        TcpStream::shutdown(&stream);
        let fin = peer.next().await;
        assert_eq!(fin.control, TcpControl::Fin);
        if acknowledged {
            acknowledge(&mut peer, 1);
        }
        stream.reset_when_sent();
        let segment = peer.next().await;
        assert_eq!((segment.control, segment.seq), (TcpControl::Rst, fin.seq + 1), "acknowledged: {acknowledged}");
        assert_eq!(settle(&net, 0).await, 0, "the socket stays");
        net.shutdown().await;
    }
    let (mut net, mut peer, stream) = accepted(StackConfig::default()).await;
    TcpStream::shutdown(&stream);
    assert_eq!(peer.next().await.control, TcpControl::Fin);
    peer.ack = Some(peer.ack.unwrap() + 1);
    peer.send(TcpControl::Fin, &[]);
    // The stack takes the FIN and the call in one pass.
    stream.reset_when_sent();
    assert_eq!(soon("closed", stream.closed()).await, Closed::Done);
    stream.reset_when_sent();
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    net.shutdown().await;
    while !peer.out.is_empty() {
        assert_ne!(peer.next().await.control, TcpControl::Rst, "a RST after a clean end");
    }
}

/// The end of the stack and a reset of each socket do not wait for the bytes:
/// `closed` tells `Reset`. An abort after the call drops the bytes and is
/// `Done`, as each abort.
#[tokio::test]
async fn an_end_of_the_stack_and_an_abort_end_the_wait() {
    for end in ["stop", "reset", "abort"] {
        let (mut net, peer, mut stream) = accepted(StackConfig::default()).await;
        let closed = stream.closed();
        stream.write_all(b"abc").await.unwrap();
        stream.reset_when_sent();
        take(&peer, 3).await;
        match end {
            "stop" => net.shutdown().await,
            "reset" => net.reset_all("the link is dead"),
            _ => stream.abort(),
        }
        if end != "stop" {
            assert_eq!(after(&peer).await.control, TcpControl::Rst, "{end}");
            assert_eq!(settle(&net, 0).await, 0, "{end}: the socket stays");
        }
        let want = if end == "abort" { Closed::Done } else { Closed::Reset };
        assert_eq!(soon("closed", closed).await, want, "{end}");
        net.shutdown().await;
    }
}

/// A connection that waits counts in `max_connections` until its RST: the wait
/// is no way around the bound.
#[tokio::test]
async fn a_connection_that_waits_counts() {
    let (mut net, mut peer, mut stream) = accepted(StackConfig { max_connections: 1, ..StackConfig::default() }).await;
    stream.write_all(b"abc").await.unwrap();
    stream.reset_when_sent();
    drop(stream);
    take(&peer, 3).await;
    let refused = net.connect(super::peer::PEER).await.unwrap_err();
    assert_eq!((refused.kind(), net.socket_count().0), (io::ErrorKind::WouldBlock, 1));
    acknowledge(&mut peer, 3);
    assert_eq!(after(&peer).await.control, TcpControl::Rst);
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    assert!(net.connect(super::peer::PEER).await.is_ok());
    net.shutdown().await;
}

/// A call before the end of the handshake: the bytes wait for it, then go, and
/// the RST comes after them.
#[tokio::test]
async fn a_reset_before_the_handshake_sends_the_bytes_first() {
    let mut net = NetStack::over_link(StackConfig::default());
    let mut stream = net.connect(super::peer::PEER).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), stream.local_addr());
    stream.write_all(b"abc").await.unwrap();
    stream.reset_when_sent();
    drop(stream);
    peer.open(true).await;
    take(&peer, 3).await;
    acknowledge(&mut peer, 3);
    assert_eq!(after(&peer).await.control, TcpControl::Rst);
    assert_eq!(settle(&net, 0).await, 0, "the socket stays");
    net.shutdown().await;
}

/// The link loses the RST: the next packet of the peer brings another one.
#[tokio::test]
async fn a_lost_reset_comes_again_at_the_next_packet_of_the_peer() {
    let lost = Arc::new(AtomicUsize::new(0));
    let count = lost.clone();
    let drops = move |packet: &[u8]| is_reset(packet) && count.fetch_add(1, Ordering::Relaxed) == 0;
    let (server_net, client_net, gate, pumps) = gated(StackConfig::default(), drops);
    gate.notify_one();
    let mut listener = server_net.listen(at(LOCAL_IP, 8482)).await.unwrap();
    let mut client = client_net.connect(at(LOCAL_IP, 8482)).await.unwrap();
    let mut server = soon("the accept", listener.accept()).await.unwrap();
    server.write_all(b"abc").await.unwrap();
    server.reset_when_sent();
    let mut got = [0u8; 3];
    soon("the bytes", client.read_exact(&mut got)).await.unwrap();
    let gone = async {
        while lost.load(Ordering::Relaxed) == 0 {
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
    };
    soon("the first RST", gone).await;
    client.write_all(b"x").await.unwrap();
    assert_eq!(read_all(&mut client, Duration::ZERO).await, (Vec::new(), Err(io::ErrorKind::ConnectionReset)));
    stop(server_net, client_net, pumps).await;
}
