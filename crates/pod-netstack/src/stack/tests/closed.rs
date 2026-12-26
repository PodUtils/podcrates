//! The end of a connection beside its reads and writes (T-4559): after the end
//! of the read side, an app with nothing to write sees a reset and a timeout
//! by `TcpStream::closed` only.

use smoltcp::wire::TcpControl;

use super::peer::{PEER, Peer};
use super::*;

const LIMIT: Duration = Duration::from_secs(5);

/// The end of a connection, in the time limit.
async fn end(closed: impl Future<Output = Closed>) -> Closed {
    tokio::time::timeout(LIMIT, closed).await.expect("closed waits for ever")
}

/// A stack and a connection of a hand-made peer to it. The listener is gone.
pub(super) async fn accepted(config: StackConfig) -> (NetStack, Peer, TcpStream) {
    let net = NetStack::over_link(config);
    let mut listener = net.listen(at(LOCAL_IP, 80)).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    peer.open(false).await;
    peer.send(TcpControl::None, &[]);
    let stream = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
    (net, peer, stream)
}

fn timed() -> StackConfig {
    StackConfig { tcp_timeout: Some(Duration::from_millis(500)), ..StackConfig::default() }
}

/// podnet's relay of a flow: a copy both ways, with the stream as `&mut`, and
/// the end of the connection beside it. The peer sent its FIN and then a RST,
/// or it went away. The other side of the relay is open and silent.
#[tokio::test]
async fn an_end_after_the_end_of_the_read_side_ends_a_relay() {
    for want in [Closed::Reset, Closed::TimedOut] {
        let (mut net, mut peer, mut stream) = accepted(timed()).await;
        let (mut near, mut far) = tokio::io::duplex(1024);
        let closed = stream.closed();
        let relay = tokio::spawn(async move {
            tokio::select! {
                _ = tokio::io::copy_bidirectional(&mut stream, &mut near) => panic!("the copy ends"),
                how = closed => how,
            }
        });
        peer.send(TcpControl::Fin, b"bye");
        let mut got = Vec::new();
        tokio::time::timeout(LIMIT, far.read_to_end(&mut got)).await.expect("no end").unwrap();
        assert_eq!(got, b"bye");
        if want == Closed::Reset {
            peer.send(TcpControl::Rst, &[]);
        }
        let how = tokio::time::timeout(LIMIT, relay).await.expect("the relay waits for ever").unwrap();
        assert_eq!(how, want);
        net.shutdown().await;
    }
}

/// A connection that both sides end is `Done`. The future can be made before
/// and after the end, more than one time, and each one ends.
#[tokio::test]
async fn a_clean_end_is_done_also_for_a_later_call() {
    let (mut net, mut peer, mut stream) = accepted(timed()).await;
    let before = [stream.closed(), stream.closed()];
    let open = tokio::time::timeout(Duration::from_millis(100), stream.closed()).await;
    assert!(open.is_err(), "an open connection is closed: {open:?}");
    peer.send(TcpControl::Fin, b"bye");
    stream.write_all(b"ok").await.unwrap();
    TcpStream::shutdown(&stream);
    loop {
        let segment = peer.next().await;
        peer.ack = Some(segment.seq + segment.len + segment.control.len());
        peer.send(TcpControl::None, &[]);
        if segment.control == TcpControl::Fin {
            break;
        }
    }
    for closed in before {
        assert_eq!(end(closed).await, Closed::Done);
    }
    assert_eq!((end(stream.closed()).await, end(stream.closed()).await), (Closed::Done, Closed::Done));
    // The bytes that came before the end are still there.
    let mut got = Vec::new();
    stream.read_to_end(&mut got).await.unwrap();
    assert_eq!(got, b"bye");
    net.shutdown().await;
}

/// Our own drop, close and abort are `Done` at once, also with a peer that
/// never answers.
#[tokio::test]
async fn an_end_of_our_own_is_done() {
    let ends: [fn(TcpStream) -> Option<TcpStream>; 3] = [
        |stream| {
            drop(stream);
            None
        },
        |stream| {
            stream.close();
            None
        },
        |stream| {
            stream.abort();
            Some(stream)
        },
    ];
    for own in ends {
        let (mut net, _peer, stream) = accepted(StackConfig::default()).await;
        let closed = stream.closed();
        let kept = own(stream);
        assert_eq!(end(closed).await, Closed::Done);
        if let Some(stream) = kept {
            assert_eq!(end(stream.closed()).await, Closed::Done);
        }
        net.shutdown().await;
    }
}

/// The end of the peer while the channel to the app has no place, and no byte
/// waits in the socket: the app reads each byte, then the reset or the clean
/// end.
#[tokio::test]
async fn an_end_behind_a_channel_of_small_events_is_not_lost() {
    for (control, want) in [(TcpControl::Rst, Err(io::ErrorKind::ConnectionReset)), (TcpControl::Fin, Ok(()))] {
        let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
        // One event for each byte, until the 64 places are full.
        let mut sent = 0;
        while stream.read_rx.len() < 64 {
            assert!(sent < 64, "{} events of {sent} bytes", stream.read_rx.len());
            peer.send(TcpControl::Psh, b"x");
            sent += 1;
            let came = async {
                while stream.held.bytes() < sent {
                    tokio::time::sleep(Duration::from_millis(1)).await;
                }
            };
            tokio::time::timeout(LIMIT, came).await.expect("a byte is lost");
        }
        peer.send(control, &[]);
        // Some passes of the reactor with no place for the end.
        tokio::time::sleep(Duration::from_millis(50)).await;
        assert_eq!(stream.read_rx.len(), 64);
        let mut got = Vec::new();
        let read = tokio::time::timeout(LIMIT, stream.read_to_end(&mut got)).await;
        let read = read.unwrap_or_else(|_| panic!("the {control:?} is lost"));
        assert_eq!((got.len(), read.map(|_| ()).map_err(|err| err.kind())), (sent, want), "{control:?}");
        net.shutdown().await;
    }
}

/// Each other end: of a connect, of the stack, and with bytes that the peer
/// never acknowledged.
#[tokio::test]
async fn each_other_end_is_told() {
    // A refused connect, and one with no answer.
    for want in [Closed::Reset, Closed::TimedOut] {
        let mut net = NetStack::over_link(timed());
        let stream = net.connect(PEER).await.unwrap();
        let mut peer = Peer::new(net.link_in(), net.link_out(), stream.local_addr());
        if want == Closed::Reset {
            peer.ack = Some(peer.next().await.seq + 1);
            peer.send(TcpControl::Rst, &[]);
        }
        assert_eq!(end(stream.closed()).await, want);
        net.shutdown().await;
    }
    // Our FIN and bytes before it have no answer after the FIN of the peer.
    let (mut net, mut peer, mut stream) = accepted(timed()).await;
    peer.send(TcpControl::Fin, &[]);
    assert_eq!(stream.read(&mut [0u8; 1]).await.unwrap(), 0);
    stream.write_all(b"lost").await.unwrap();
    TcpStream::shutdown(&stream);
    assert_eq!(end(stream.closed()).await, Closed::TimedOut);
    net.shutdown().await;
    // The stack ends each connection.
    let (mut net, _peer, stream) = accepted(StackConfig::default()).await;
    net.reset_all("the link is dead");
    assert_eq!(end(stream.closed()).await, Closed::Reset);
    net.shutdown().await;
    let (mut net, _peer, stream) = accepted(StackConfig::default()).await;
    let closed = stream.closed();
    net.shutdown().await;
    assert_eq!(end(closed).await, Closed::Reset);
}
