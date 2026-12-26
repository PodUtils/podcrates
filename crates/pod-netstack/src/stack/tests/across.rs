//! A RST half the sequence space away from the window: each of the two
//! numbers is "before" the other, so a window whose end is not behind its
//! start holds it. smoltcp then subtracted them the wrong way round, and
//! panicked (T-4565).

use smoltcp::wire::{TcpControl, TcpSeqNumber};

use super::peer::{Peer, bytes};
use super::*;

const LIMIT: Duration = Duration::from_secs(5);

fn across(seq: TcpSeqNumber) -> TcpSeqNumber {
    TcpSeqNumber(seq.0.wrapping_add(i32::MIN))
}

/// The stack takes one more connection.
async fn lives(net: &NetStack, listener: &mut TcpListener) {
    let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    peer.port += 7;
    // What the stack still says to the first peer goes first.
    tokio::time::sleep(Duration::from_millis(100)).await;
    net.link_out().clear();
    peer.open(false).await;
    peer.send(TcpControl::None, &[]);
    let accepted = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept");
    assert!(accepted.is_ok(), "{:?}", net.stop_reason());
    // The net under the reactor hides a panic (T-4566).
    assert_eq!(net.stats().panics, 0, "a panic of smoltcp");
}

/// A handshake that a RST ended left its window in the listen socket. A SYN
/// and a RST that come in one pass, before the SYN-ACK, met it: the peer
/// needs no number of the stack for that.
#[tokio::test]
async fn a_reset_before_the_syn_ack_meets_no_window_of_the_last_peer() {
    let net = NetStack::over_link(StackConfig::default());
    let mut listener = net.listen(at(LOCAL_IP, 80)).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    let inside = peer.seq + 100;
    peer.open(false).await;
    peer.send(TcpControl::Rst, &[]);
    peer.ack = None;
    peer.send_at(across(inside) - 1, TcpControl::Syn, &[]);
    peer.send_at(inside, TcpControl::Rst, &[]);
    lives(&net, &mut listener).await;
}

/// A FIN behind data that fills the window to its last byte: the next
/// sequence number is then one past the window that the stack told.
#[tokio::test]
async fn a_reset_after_a_fin_at_the_end_of_the_window_stops_no_stack() {
    let net = NetStack::over_link(StackConfig { tcp_buffer: 1000, ..StackConfig::default() });
    let mut listener = net.listen(at(LOCAL_IP, 80)).await.unwrap();
    let mut peer = Peer::new(net.link_in(), net.link_out(), at(LOCAL_IP, 80));
    peer.open(false).await;
    peer.send(TcpControl::Fin, &bytes(0, 1000));
    peer.send_at(across(peer.seq), TcpControl::Rst, &[]);
    let mut stream = tokio::time::timeout(LIMIT, listener.accept()).await.expect("no accept").unwrap();
    let mut got = Vec::new();
    let end = tokio::time::timeout(LIMIT, stream.read_to_end(&mut got)).await.expect("no end");
    assert!(end.is_ok() && got == bytes(0, 1000), "{end:?} after {} bytes", got.len());
    lives(&net, &mut listener).await;
}
