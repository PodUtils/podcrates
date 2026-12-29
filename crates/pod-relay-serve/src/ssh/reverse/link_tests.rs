//! The tests of a planned stop of the pairs' sockets, in a file of their own
//! so that `link.rs` stays short (podssh's `pairs_tests.rs`, T-255).

use pod_relay_core::ssh::pairs::Role;
use pod_ws::close::close_code_and_reason;
use pod_ws::frame;
use pod_ws::session::RelaySession;
use tokio::io::DuplexStream;

use super::*;

/// A pair with one operator's socket on a pipe of 1 KiB, so that its frames
/// wait in the queue, four of 16 KiB queued; the client's end of the socket.
fn one_operator_with_four_frames() -> (Pairs, RelaySession<DuplexStream>) {
    let pairs = Pairs::in_memory();
    let made = pairs.make(1_000).unwrap();
    let pair = pairs.find(&made.name, Role::Connect, Some(&made.connect), 2_000).unwrap();
    let (ours, theirs) = tokio::io::duplex(1024);
    let outbox = Outbox::start(Arc::new(pod_ws::server::session(ours, Vec::new(), None)), pairs.writers.clone());
    let id = SessionId::parse(b"0123456789abcdef0123456789abcdef").unwrap();
    let session = Session { operator: outbox.clone(), ready: true, answer: None, bytes: 0, by: None };
    pair.lock().sockets.sessions.insert(id, session);
    for n in 0..4u8 {
        outbox.binary_or_full(vec![n; 16 * 1024]).unwrap();
    }
    (pairs, RelaySession::new(theirs, Vec::new(), None, Duration::from_secs(10)))
}

/// The name goes to a newer socket that asks for it, once in
/// [`REPLACE_EVERY`]; a refusal changes nothing, and a free name counts as no
/// replacement.
#[tokio::test(start_paused = true)]
async fn a_name_takes_one_replacement_in_its_time() {
    let mut link = Link::default();
    assert!(matches!(link.claim(1, true), Claim::Taken), "a free name");
    assert!(matches!(link.claim(2, false), Claim::Held(_)) && link.holds(1));
    assert!(matches!(link.claim(3, true), Claim::Replaced(None, sessions) if sessions.is_empty()));
    assert!(matches!(link.claim(4, true), Claim::TooSoon(wait) if wait == REPLACE_EVERY) && link.holds(3));
    tokio::time::advance(REPLACE_EVERY - Duration::from_millis(1)).await;
    assert!(matches!(link.claim(5, true), Claim::TooSoon(_)) && link.holds(3));
    // The node went: the name is free at once.
    link.node = None;
    assert!(matches!(link.claim(6, true), Claim::Taken));
    tokio::time::advance(Duration::from_millis(1)).await;
    assert!(matches!(link.claim(7, true), Claim::Replaced(..)) && link.holds(7));
}

/// The first byte of each binary frame that `client` reads, then its Close.
async fn frames_then_close(client: &RelaySession<DuplexStream>) -> (Vec<u8>, (Option<u16>, String)) {
    let mut firsts = Vec::new();
    loop {
        let read = tokio::time::timeout(Duration::from_secs(10), client.read_frame()).await;
        let f = read.expect("a frame in time").expect("a frame");
        if f.opcode == frame::OPCODE_CLOSE {
            return (firsts, close_code_and_reason(&f.payload));
        }
        firsts.push(f.payload.first().copied().unwrap_or_default());
    }
}

/// PodUtils/podssh@T-255: a planned stop gives a socket the frames that
/// wait for it, the sessions' last bytes, and then its `1012`.
#[tokio::test]
async fn a_planned_stop_sends_what_waits_then_its_1012() {
    let (pairs, client) = one_operator_with_four_frames();
    let (closed, (firsts, close)) = tokio::join!(pairs.restart(Duration::from_secs(5)), frames_then_close(&client));
    assert!(closed, "each Close went out");
    assert_eq!(firsts, [0, 1, 2, 3], "each frame that waited, in order, before the Close");
    assert_eq!(close, (Some(1012), "relay restarting".to_string()));
    assert!(!pairs.stopping(), "the stop is over");
}

/// PodUtils/podssh@T-255: a socket that takes nothing for the grace gets
/// its `1012` before what still waits, and no socket joins while the stop
/// runs.
#[tokio::test]
async fn past_the_grace_a_socket_that_took_nothing_gets_1012_first() {
    let (pairs, client) = one_operator_with_four_frames();
    let grace = Duration::from_millis(200);
    let stop = pairs.restart_with(grace, Duration::from_secs(5));
    tokio::pin!(stop);
    // Nobody reads: the writer stays in its first frame past the grace.
    assert!(tokio::time::timeout(2 * grace, &mut stop).await.is_err(), "the stop waits for the socket");
    assert!(pairs.stopping(), "no socket joins while the stop runs");
    let (closed, (firsts, close)) = tokio::join!(stop, frames_then_close(&client));
    assert!(closed, "each Close went out");
    assert_eq!(firsts, [0], "the frame on its way, and none after it");
    assert_eq!(close, (Some(1012), "relay restarting".to_string()));
    assert!(!pairs.stopping(), "the stop is over");
}

#[tokio::test(start_paused = true)]
async fn late_frame_budget_and_ids_belong_to_one_socket() {
    let mut link = Link::default();
    link.claim(7, false);
    let id = link.new_id().unwrap();
    let unknown = Err((1003, "unknown session id"));
    for number in [0, 2] {
        let other = SessionId::parse(format!("{:016x}{number:016x}", 7).as_bytes()).unwrap();
        assert_eq!(link.late_frame(&other, 32, 64), unknown);
    }
    assert_eq!(link.late_frame(&id, 32, 64), Ok(true));
    assert_eq!(link.late_frame(&id, 32, 64), Ok(false));
    assert_eq!(link.late_frame(&id, 32, 64), Err((1013, "reverse message rate cap")));
    tokio::time::advance(Duration::from_secs(60)).await;
    assert_eq!(link.late_frame(&id, 32, 64), Ok(true));
    link.claim(8, true);
    let next = link.new_id().unwrap();
    assert_ne!(id, next);
    assert_eq!(link.late_frame(&id, 32, 64), unknown);
    assert_eq!(link.late_frame(&next, 32, 64), Ok(true));
}
