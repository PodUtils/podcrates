//! A RST of a peer that ended its side before (T-4585).

use smoltcp::wire::TcpControl;

use super::peer::Peer;
use super::*;

const LIMIT: Duration = Duration::from_secs(5);
/// More events than the channel to the app holds: the last ones wait in the
/// socket.
const EVENTS: usize = 70;

/// The peer sends all, ends its side and forgets the connection: a later
/// segment of the stack gets a RST. A slow reader gets each byte and a clean
/// end, also when the RST comes in the same pass as the FIN. A write fails.
#[tokio::test]
async fn a_reset_after_the_fin_of_the_peer_is_an_end_for_the_reader() {
    for together in [false, true] {
        let mut net = NetStack::over_link(StackConfig::default());
        let mut listener = net.listen(at(LOCAL_IP, 8474)).await.unwrap();
        let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 8474));
        peer.open(false).await;
        peer.send(TcpControl::None, &[]);
        let mut stream = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
        for n in 0..EVENTS {
            peer.send(TcpControl::Psh, &[n as u8]);
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
        peer.send(TcpControl::Fin, &[]);
        if !together {
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
        peer.send(TcpControl::Rst, &[]);
        tokio::time::sleep(Duration::from_millis(30)).await;
        let mut got = Vec::new();
        let read = tokio::time::timeout(LIMIT, stream.read_to_end(&mut got)).await.expect("no end");
        assert!(read.is_ok(), "{read:?} after {} bytes, together: {together}", got.len());
        assert!(got.iter().copied().eq(0..EVENTS as u8), "{got:?}");
        assert_eq!(settle(&net, 1).await, 1, "the socket stays");
        assert!(stream.write_all(b"x").await.is_err(), "a write to a peer that is gone");
        net.shutdown().await;
    }
}
