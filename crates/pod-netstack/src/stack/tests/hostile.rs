//! A peer that breaks the rules of TCP harms its own connection only: the
//! stack runs on, and the app reads no byte that the peer did not send
//! (T-4563).

use smoltcp::wire::TcpControl;

use super::peer::{PEER, Peer, bytes};
use super::*;

const LIMIT: Duration = Duration::from_secs(5);

/// The sizes of the consumers, the ones around a scaled window, and odd ones.
const SIZES: [usize; 16] = [
    1000,
    4096,
    16 << 10,
    65_535,
    64 << 10,
    128 << 10,
    144_000,
    200_000,
    262_080,
    256 << 10,
    512 << 10,
    1_048_320,
    1 << 20,
    2 << 20,
    3 << 20,
    16 << 20,
];

/// A connection with a buffer of `size` bytes whose peer sends a segment
/// behind the buffer, before the first ACK of the stack, and then each byte
/// of its stream. The error tells what the app saw.
async fn a_segment_behind_the_buffer(size: usize, connects: bool) -> io::Result<()> {
    let mut net = NetStack::over_link(StackConfig { tcp_buffer: size, ..StackConfig::default() });
    let mut listener = net.listen(at(LOCAL_IP, 80)).await?;
    let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    let mut stream = if connects { Some(net.connect(PEER).await?) } else { None };
    peer.open(connects).await;
    peer.send_at(peer.seq + size, TcpControl::None, &bytes(size, 50));
    let late = |_| io::Error::from(io::ErrorKind::TimedOut);
    // The second part comes after the app read the first one.
    for (at, len) in [(0, size), (size, size.min(1000))] {
        // Each piece is a multiple of the step of each scaled window.
        bytes(at, len).chunks(48 << 10).for_each(|chunk| peer.send(TcpControl::None, chunk));
        let stream = match &mut stream {
            Some(stream) => stream,
            none => none.insert(tokio::time::timeout(LIMIT, listener.accept()).await.map_err(late)??),
        };
        let mut got = vec![0; len];
        tokio::time::timeout(LIMIT, stream.read_exact(&mut got)).await.map_err(late)??;
        if got != bytes(at, len) {
            return Err(io::Error::other(format!("the app reads other bytes after byte {at}")));
        }
    }
    if net.stats().panics > 0 {
        return Err(io::Error::other("the net caught a panic"));
    }
    net.shutdown().await;
    Ok(())
}

/// The window of a SYN and of a SYN-ACK has no scale. A segment behind the
/// receive buffer that comes before the first ACK of the stack must not count
/// as received, for each size of the buffer, when the stack listens and when
/// it connects.
#[tokio::test]
async fn a_segment_behind_the_receive_buffer_stops_no_stack() {
    let mut faults = Vec::new();
    for size in SIZES {
        for connects in [false, true] {
            if let Err(err) = a_segment_behind_the_buffer(size, connects).await {
                faults.push(format!("{size} bytes, connects {connects}: {err}"));
            }
        }
    }
    assert!(faults.is_empty(), "{} faults:\n{}", faults.len(), faults.join("\n"));
}
