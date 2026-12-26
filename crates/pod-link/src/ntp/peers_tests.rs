//! The tests of the bounds of the listener's peers.

use super::super::wire;
use super::*;

const RING: usize = 1024;

/// The source address number `n`.
fn at(n: u32) -> SocketAddr {
    (std::net::Ipv4Addr::from(0x0a00_0000 + n), 40_000).into()
}

/// A request that names `origin`, with no bytes.
fn asks(origin: Timestamp) -> Packet {
    wire::request(Timestamp::now(), 5, origin, Timestamp::ZERO, 0x2000, Vec::new())
}

/// Make the peer `n` prove its address at `now`.
fn prove(peers: &mut Peers, n: u32, now: Instant, accept: &mpsc::Sender<DuplexStream>) {
    let sent = Timestamp(u64::from(n) + 1);
    let peer = peers.take(at(n), &asks(Timestamp::ZERO), now, RING, accept).unwrap().expect("a place");
    peer.answered = Some(sent);
    peers.take(at(n), &asks(sent), now, RING, accept).unwrap().expect("its place");
}

/// Forged addresses take at most [`MOST`] places, never one of a client that
/// got a reply, and none after [`UNPROVEN`].
#[tokio::test]
async fn forged_addresses_keep_no_place() {
    let (accept, mut accepted) = mpsc::channel(8);
    let (mut peers, start) = (Peers::default(), Instant::now());
    prove(&mut peers, 0, start, &accept);
    let _client = accepted.recv().await.unwrap();
    for n in 1..=(4 * MOST as u32) {
        let now = start + Duration::from_millis(u64::from(n));
        assert!(peers.take(at(n), &asks(Timestamp::ZERO), now, RING, &accept).unwrap().is_some(), "{n}");
        drop(accepted.recv().await);
        assert!(peers.len() <= MOST, "{} peers", peers.len());
    }
    assert!(peers.by.contains_key(&at(0)), "the client with a proven address keeps its place");
    peers.sweep(start + UNPROVEN + Duration::from_secs(10));
    assert_eq!(peers.len(), 1, "each forged address is gone");
    peers.sweep(start + IDLE);
    assert_eq!(peers.len(), 0, "a silent client goes after its time");
}

/// When each peer proved its address, one more gets no place, and no peer
/// loses its own.
#[tokio::test]
async fn a_full_table_of_clients_takes_no_other() {
    let (accept, mut accepted) = mpsc::channel(8);
    let (mut peers, now) = (Peers::default(), Instant::now());
    for n in 0..MOST as u32 {
        prove(&mut peers, n, now, &accept);
        drop(accepted.recv().await);
    }
    assert!(peers.take(at(9999), &asks(Timestamp::ZERO), now, RING, &accept).unwrap().is_none());
    assert_eq!(peers.len(), MOST);
    // The end of one stream gives its place.
    peers.by.get_mut(&at(7)).unwrap().end = None;
    assert!(peers.take(at(9999), &asks(Timestamp::ZERO), now, RING, &accept).unwrap().is_some());
    assert!(!peers.by.contains_key(&at(7)) && peers.len() == MOST);
}

/// A listener that nobody asks for its peers takes no more than its queue,
/// and does not wait; one that is gone says so.
#[tokio::test]
async fn a_full_queue_of_accepts_makes_no_peer() {
    let (accept, accepted) = mpsc::channel(2);
    let (mut peers, now) = (Peers::default(), Instant::now());
    let mut takes = |n| peers.take(at(n), &asks(Timestamp::ZERO), now, RING, &accept).map(|peer| peer.is_some());
    assert_eq!((takes(1), takes(2), takes(3), takes(1)), (Ok(true), Ok(true), Ok(false), Ok(true)));
    drop(accepted);
    assert_eq!((takes(4), takes(2)), (Err(Closed), Ok(true)));
    assert_eq!(peers.len(), 2);
}
