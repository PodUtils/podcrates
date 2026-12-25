//! The tests of a reverse socket's writer, in a file of their own so that
//! `outbox.rs` stays short: the contract's bound for a slow receiver,
//! and a line for each session to a node.

use std::time::Instant;

use pod_ws::close::close_code_and_reason;
use pod_ws::session::RelaySession;
use tokio::io::DuplexStream;

use super::*;

const LIMIT: Duration = Duration::from_secs(10);

/// A writer on a pipe of 1 KiB, so that what it is given waits in its queue
/// until the far end reads; the far end, as a client reads it.
fn on_a_small_pipe() -> (Outbox, RelaySession<DuplexStream>) {
    let (ours, theirs) = tokio::io::duplex(1024);
    let outbox = Outbox::start(Arc::new(pod_ws::server::session(ours, Vec::new(), None)), Arc::default());
    (outbox, RelaySession::new(theirs, Vec::new(), None, LIMIT))
}

/// The session id of `c`, 32 times the character.
fn id(c: u8) -> SessionId {
    SessionId::parse(&[c; 32]).unwrap()
}

/// The next frame of `client`: its opcode and payload.
async fn next(client: &RelaySession<DuplexStream>) -> (u8, Vec<u8>) {
    let frame = tokio::time::timeout(LIMIT, client.read_frame()).await.expect("a frame in time").expect("a frame");
    (frame.opcode, frame.payload)
}

#[test]
fn a_frame_takes_its_length_in_room_and_one_at_least() {
    assert_eq!(cost(0), 1);
    assert_eq!(cost(65568), 65568);
    assert_eq!(cost(usize::MAX), BOUND);
}

#[tokio::test]
async fn a_queue_for_a_slow_receiver_refuses_what_passes_the_bound() {
    // The writer's socket is never read: what is queued stays queued once
    // the pipe's own buffer is full.
    let (outbox, _client) = on_a_small_pipe();
    let mut queued = 0;
    while outbox.binary_or_full(vec![7u8; 64 * 1024]).is_ok() {
        queued += 64 * 1024;
        assert!(queued <= BOUND + 64 * 1024, "the bound held nothing back");
    }
    assert!(queued >= BOUND - 128 * 1024, "only {queued} bytes were queued");
    assert!(outbox.waiting() <= BOUND, "{} bytes wait", outbox.waiting());
}

/// PodUtils/podssh@T-648: session `a` fills its line to a node that reads nothing; session
/// `b`'s four bytes then wait for one more frame of `a` at most, not for each
/// frame that `a` queued. The wait for `a`'s line is a condition, not a time.
#[tokio::test]
async fn a_sessions_bytes_to_a_node_wait_for_one_frame_of_another_at_most() {
    let (outbox, client) = on_a_small_pipe();
    const FRAME: usize = 60_000;
    let busy = outbox.clone();
    let flood = tokio::spawn(async move {
        for _ in 0..64 {
            if busy.binary_waiting(id(b'a'), vec![b'a'; FRAME]).await.is_err() {
                return;
            }
        }
    });
    // Each frame that fits the bound waits, one of them on its way.
    let full = (BOUND / FRAME) * FRAME;
    let deadline = Instant::now() + LIMIT;
    while outbox.waiting() < full {
        assert!(Instant::now() < deadline, "a's line held {} bytes", outbox.waiting());
        tokio::task::yield_now().await;
    }
    let other = outbox.clone();
    let four = tokio::spawn(async move { other.binary_waiting(id(b'b'), b"to b".to_vec()).await });
    let mut before = 0;
    loop {
        let (opcode, payload) = next(&client).await;
        assert_eq!(opcode, frame::OPCODE_BINARY);
        if payload == b"to b" {
            break;
        }
        before += 1;
        assert!(before <= 2, "{before} frames of a came before b's four bytes");
    }
    assert_eq!(tokio::time::timeout(LIMIT, four).await.unwrap().unwrap(), Ok(()));
    flood.abort();
}

/// PodUtils/podssh@T-648: text goes before the sessions' bytes that wait; a session's
/// `close` goes after its own bytes; the frames of a session that its
/// receiver ended are dropped; and the Close goes last, after each line.
#[tokio::test]
async fn text_first_a_close_after_its_bytes_a_dropped_session_never_and_the_close_last() {
    let (outbox, client) = on_a_small_pipe();
    // Nothing yields before the reads below: the writer takes each of these
    // in its own order.
    for n in 0..3u8 {
        outbox.binary_waiting(id(b'a'), vec![b'a', n]).await.unwrap();
    }
    outbox.text_after(id(b'a'), "close a".into());
    outbox.binary_waiting(id(b'c'), b"gone".to_vec()).await.unwrap();
    outbox.drop_session(&id(b'c'));
    outbox.text("open b".into());
    outbox.close(1000, "done");
    assert_eq!(next(&client).await, (frame::OPCODE_TEXT, b"open b".to_vec()), "text first");
    for n in 0..3u8 {
        assert_eq!(next(&client).await, (frame::OPCODE_BINARY, vec![b'a', n]), "a's bytes in their order");
    }
    assert_eq!(next(&client).await, (frame::OPCODE_TEXT, b"close a".to_vec()), "a's close after its bytes");
    let (opcode, payload) = next(&client).await;
    assert_eq!(opcode, frame::OPCODE_CLOSE, "nothing of the dropped session, then the Close");
    assert_eq!(close_code_and_reason(&payload), (Some(1000), "done".to_string()));
    assert!(outbox.binary_or_full(b"late".to_vec()).is_ok(), "a frame after the Close is never written");
}

/// An operator's queue holds what the road publishes, eight times the bound of
/// a node's, and its bytes go back at once when the road ends its session,
/// though the operator reads nothing.
#[tokio::test]
async fn an_operators_queue_holds_what_the_road_publishes_and_goes_back_at_its_end() {
    const FRAME: usize = 64 * 1024;
    let (ours, _unread) = tokio::io::duplex(1024);
    let session = Arc::new(pod_ws::server::session(ours, Vec::new(), None));
    let queues = Arc::new(Queues::default());
    let outbox = Outbox::to_operator(session, Arc::default(), queues.clone());
    let mut queued = 0;
    while outbox.binary_or_full(vec![7u8; FRAME]).is_ok() {
        queued += FRAME;
        assert!(queued <= queues.one(), "the bound held nothing back");
    }
    assert_eq!((queued, queues.held()), (8 * BOUND, 8 * BOUND));
    // The writer takes a frame in hand, which the pipe does not take whole.
    tokio::task::yield_now().await;
    outbox.abort(1011, "relay backpressure");
    assert!(queues.held() <= FRAME, "{} bytes stay with an operator that ended", queues.held());
}

/// Text never waits for room, so a socket that lets more than [`TEXT_MOST`]
/// wait ends, and what waited goes.
#[tokio::test]
async fn text_that_a_node_does_not_read_ends_its_socket_at_a_bound() {
    let (outbox, client) = on_a_small_pipe();
    let text = "x".repeat(1024);
    for _ in 0..TEXT_MOST / text.len() {
        outbox.text(text.clone());
    }
    assert_eq!(outbox.texts.load(Ordering::SeqCst), TEXT_MOST, "each of them waits");
    outbox.text_after(id(b'a'), text.clone());
    let (code, why) = loop {
        let (opcode, payload) = next(&client).await;
        if opcode == frame::OPCODE_CLOSE {
            break close_code_and_reason(&payload);
        }
    };
    assert_eq!((code, why.as_str()), (Some(1011), "relay backpressure"));
    outbox.ended().await;
    assert_eq!(outbox.texts.load(Ordering::SeqCst), 0, "what waited went");
}

/// A node that reads gets any number of texts.
#[tokio::test]
async fn text_that_a_node_reads_has_no_bound() {
    let (outbox, client) = on_a_small_pipe();
    let text = "x".repeat(1024);
    for n in 0..2 * TEXT_MOST / text.len() {
        outbox.text(text.clone());
        assert_eq!(next(&client).await.0, frame::OPCODE_TEXT, "text {n}");
    }
}

/// The payload as the frames of a client, cut in pieces of `piece` bytes.
fn fragments(opcode: u8, payload: &[u8], piece: usize) -> Vec<u8> {
    let last = payload.len().div_ceil(piece) - 1;
    let frames = payload.chunks(piece).enumerate().flat_map(|(n, bytes)| {
        let opcode = if n == 0 { opcode } else { frame::OPCODE_CONTINUATION };
        frame::encode_slice(n == last, opcode, bytes, frame::Role::Client, [1, 2, 3, 4])
    });
    frames.collect()
}

/// Each message that the contract allows comes whole, in one frame or in
/// fragments, and so does one a byte too large, which gets the contract's
/// Close from the road.
#[tokio::test]
async fn each_lawful_message_passes_the_limits_of_a_reverse_socket() {
    use tokio::io::AsyncWriteExt;
    let (mut client, ours) = tokio::io::duplex(1 << 20);
    let (mut frames, reader) = frames_of(Arc::new(session(ours, Vec::new())));
    let sizes = [
        (frame::OPCODE_BINARY, NODE_FRAME_MAX),
        (frame::OPCODE_BINARY, NODE_FRAME_MAX + 1),
        (frame::OPCODE_BINARY, OPERATOR_PAYLOAD_MAX),
        (frame::OPCODE_TEXT, CONTROL_FRAME_MAX),
        (frame::OPCODE_TEXT, CONTROL_FRAME_MAX + 1),
    ];
    for (opcode, size) in sizes {
        for piece in [size, 1000] {
            client.write_all(&fragments(opcode, &vec![b'x'; size], piece)).await.unwrap();
            let got = tokio::time::timeout(LIMIT, frames.recv()).await.expect("in time").expect("open").expect("read");
            assert_eq!((got.opcode, got.payload.len()), (opcode, size), "in pieces of {piece}");
        }
    }
    reader.abort();
}

/// Sixteen messages that nobody takes hold 4 MiB at most: fragments past
/// [`READS`] end the socket, and do not join to 16 MiB.
#[tokio::test]
async fn fragments_past_the_limit_end_a_reverse_socket() {
    use tokio::io::AsyncWriteExt;
    let (client, ours) = tokio::io::duplex(1 << 20);
    let (mut frames, _reader) = frames_of(Arc::new(session(ours, Vec::new())));
    let (_answers, mut client) = tokio::io::split(client);
    let sent = fragments(frame::OPCODE_BINARY, &vec![b'x'; READS.message + 1], 64 * 1024);
    client.write_all(&sent).await.unwrap();
    let got = tokio::time::timeout(LIMIT, frames.recv()).await.expect("in time").expect("the end");
    assert!(matches!(got, Err(SessionError::TooLarge(_))), "{:?}", got.map(|f| f.payload.len()));
    const { assert!(WAITING * READS.message <= 4 << 20) };
}
