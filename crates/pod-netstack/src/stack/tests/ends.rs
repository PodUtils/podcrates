//! The ends of a connection while the app has bytes that it did not read
//! (T-4577): no write waits for ever, the FIN goes, and each byte comes.

use smoltcp::wire::TcpControl;

use super::closed::accepted;
use super::peer::Peer;
use super::*;

const LIMIT: Duration = Duration::from_secs(5);
/// More events than the channel to the app holds.
const UNREAD: usize = 70;

/// Send [`UNREAD`] bytes, each in an event of its own: the channel to the app
/// is full, and the last ones stay in the socket.
async fn unread(peer: &mut Peer, stream: &TcpStream) {
    for n in 0..UNREAD {
        peer.send(TcpControl::Psh, &[n as u8]);
        let taken = async {
            while stream.read_rx.len() < (n + 1).min(64) {
                tokio::time::sleep(Duration::from_millis(1)).await;
            }
        };
        tokio::time::timeout(LIMIT, taken).await.expect("an event does not come");
    }
}

/// The FIN of the stack. The peer then acknowledges it.
async fn fin(peer: &mut Peer) {
    while peer.next().await.control != TcpControl::Fin {}
    peer.ack = peer.ack.map(|ack| ack + 1);
    peer.send(TcpControl::None, &[]);
}

/// Write until an error: the count of the writes that the stream took.
async fn writes(stream: &mut TcpStream) -> (usize, io::ErrorKind) {
    for n in 0..200 {
        match tokio::time::timeout(LIMIT, stream.write(b"x")).await {
            Ok(Ok(_)) => tokio::task::yield_now().await,
            Ok(Err(error)) => return (n, error.kind()),
            Err(_) => panic!("write {n} waits for ever"),
        }
    }
    panic!("the stream takes each write");
}

/// The peer resets the connection. The app writes only.
#[tokio::test]
async fn a_write_after_a_reset_fails_with_unread_bytes() {
    let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
    unread(&mut peer, &stream).await;
    peer.send(TcpControl::Rst, &[]);
    assert_eq!(tokio::time::timeout(LIMIT, stream.closed()).await, Ok(Closed::Reset));
    assert_eq!(writes(&mut stream).await, (0, io::ErrorKind::BrokenPipe));
    net.shutdown().await;
}

/// The stream takes no write after its own shutdown, also before the reactor
/// knows it.
#[tokio::test]
async fn a_write_after_the_own_shutdown_fails() {
    let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
    stream.write_all(b"last").await.unwrap();
    TcpStream::shutdown(&stream);
    assert_eq!(writes(&mut stream).await, (0, io::ErrorKind::BrokenPipe));
    assert_eq!(peer.next().await.len, 4, "the bytes before the shutdown go");
    peer.ack = peer.ack.map(|ack| ack + 4);
    peer.send(TcpControl::None, &[]);
    fin(&mut peer).await;
    assert_eq!(writes(&mut stream).await, (0, io::ErrorKind::BrokenPipe));
    net.shutdown().await;
}

/// The FIN goes with unread bytes. The app then reads each byte and a clean
/// end: also when the peer ended first, and the socket is gone before the read.
#[tokio::test]
async fn unread_bytes_do_not_hold_the_fin_and_are_not_lost() {
    for peer_first in [false, true] {
        let (mut net, mut peer, mut stream) = accepted(StackConfig::default()).await;
        unread(&mut peer, &stream).await;
        if peer_first {
            peer.send(TcpControl::Fin, &[]);
        }
        TcpStream::shutdown(&stream);
        fin(&mut peer).await;
        if !peer_first {
            peer.send(TcpControl::Fin, &[]);
        }
        assert_eq!(tokio::time::timeout(LIMIT, stream.closed()).await, Ok(Closed::Done));
        let mut got = Vec::new();
        let read = tokio::time::timeout(LIMIT, stream.read_to_end(&mut got)).await;
        read.expect("no end").expect("a clean end");
        assert!(got.iter().copied().eq(0..UNREAD as u8), "{got:?}");
        assert_eq!(settle(&net, 0).await, 0, "the socket stays");
        net.shutdown().await;
    }
}
