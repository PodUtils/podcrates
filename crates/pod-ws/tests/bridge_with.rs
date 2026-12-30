//! The bridge over a session that the caller keeps (`bridge_with`): the size
//! of a message, and the bound of each way after the other way ended. Each
//! test runs on streams in memory, with the clock paused where a time counts.

use std::time::Duration;

use pod_ws::frame::{self, Frame};
use pod_ws::{Copying, Limits, NoTally, RelaySession, SessionError, bridge_with, server};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::time::Instant;

const LINGER: Duration = Duration::from_secs(5);
const ROOM: usize = 1 << 20;

/// A bridge as a server runs it, over `io`: the client's session, and the
/// task with its result.
fn bridged(
    io: DuplexStream,
    how: Copying,
) -> (RelaySession<DuplexStream>, tokio::task::JoinHandle<Result<(), pod_core::Failure>>) {
    let (near, far) = tokio::io::duplex(ROOM);
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        bridge_with(&session, io, how, &NoTally, |_| {}).await
    });
    let limits = Limits { message: ROOM, frame: ROOM };
    (RelaySession::new(far, Vec::new(), None, Duration::from_secs(60)).with_limits(limits), task)
}

/// The next data message of the server, or its Close.
async fn next(client: &RelaySession<DuplexStream>) -> Result<Frame, SessionError> {
    client.read_frame().await
}

/// One read is one message: 200 KiB that wait in the raw stream go out as
/// one message with a chunk of 256 KiB, and in 16 KiB pieces by default.
#[tokio::test]
async fn the_chunk_is_the_size_of_a_message() {
    for (chunk, first) in [(256 << 10, 200 << 10), (Copying::default().chunk, 16 << 10)] {
        let (io, mut target) = tokio::io::duplex(ROOM);
        let sent: Vec<u8> = (0..200usize << 10).map(|n| (n % 253) as u8).collect();
        target.write_all(&sent).await.unwrap();
        target.shutdown().await.unwrap();
        let (client, task) = bridged(io, Copying { chunk, linger: Some(LINGER) });
        let mut got = Vec::new();
        let mut sizes = Vec::new();
        loop {
            let message = next(&client).await.unwrap();
            if message.opcode == frame::OPCODE_CLOSE {
                break;
            }
            sizes.push(message.payload.len());
            got.extend_from_slice(&message.payload);
        }
        assert_eq!(sizes[0], first, "{sizes:?}");
        assert!(got == sent, "each byte, in order");
        task.await.unwrap().unwrap();
    }
}

/// An empty target needs no pages of the large read buffer.
#[tokio::test(start_paused = true)]
async fn an_empty_target_gets_uninitialized_room() {
    use std::pin::Pin;
    use std::task::{Context, Poll};
    use tokio::io::{AsyncRead, ReadBuf};

    struct Empty;
    impl AsyncRead for Empty {
        fn poll_read(self: Pin<&mut Self>, _: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
            assert_eq!(buf.initialized().len(), 0);
            Poll::Ready(Ok(()))
        }
    }

    let (near, _peer) = tokio::io::duplex(128);
    let session = server::session(near, Vec::new(), None);
    let how = Copying { chunk: 256 << 10, linger: Some(LINGER) };
    bridge_with(&session, tokio::io::join(Empty, tokio::io::sink()), how, &NoTally, |_| {}).await.unwrap();
}

/// The bytes that the raw stream still gives after the Close of the far end
/// go to a far end that waits, before the answer to its Close.
#[tokio::test(start_paused = true)]
async fn the_last_bytes_of_the_raw_stream_go_out_before_the_answer_to_a_close() {
    let (io, mut target) = tokio::io::duplex(ROOM);
    let (client, task) = bridged(io, Copying { linger: Some(LINGER), ..Copying::default() });
    client.send_binary(b"the request").await.unwrap();
    client.send_close(1000, "").await.unwrap();
    // The target reads to its end, then answers and ends.
    let mut request = Vec::new();
    target.read_to_end(&mut request).await.unwrap();
    assert_eq!(request, b"the request");
    target.write_all(b"the answer").await.unwrap();
    target.shutdown().await.unwrap();
    assert_eq!(next(&client).await.unwrap().payload, b"the answer");
    assert_eq!(next(&client).await.unwrap().opcode, frame::OPCODE_CLOSE);
    task.await.unwrap().unwrap();
}

/// A raw stream that never ends holds the bridge for the linger alone after
/// the Close of the far end.
#[tokio::test(start_paused = true)]
async fn a_raw_stream_with_no_end_is_left_after_the_linger() {
    let (io, _target) = tokio::io::duplex(ROOM);
    let (client, task) = bridged(io, Copying { linger: Some(LINGER), ..Copying::default() });
    let start = Instant::now();
    client.send_close(1000, "").await.unwrap();
    assert_eq!(next(&client).await.unwrap().opcode, frame::OPCODE_CLOSE);
    task.await.unwrap().unwrap();
    let took = start.elapsed();
    assert!(took >= LINGER && took < LINGER * 2, "{took:?}");
}

/// A far end that never answers the Close of the bridge holds it for the
/// linger alone.
#[tokio::test(start_paused = true)]
async fn a_far_end_that_answers_no_close_is_left_after_the_linger() {
    let (io, target) = tokio::io::duplex(ROOM);
    let (_client, task) = bridged(io, Copying { linger: Some(LINGER), ..Copying::default() });
    let start = Instant::now();
    drop(target);
    task.await.unwrap().unwrap();
    let took = start.elapsed();
    assert!(took >= LINGER && took < LINGER * 2, "{took:?}");
}

/// A far end that is gone gives the error of its session, after the raw
/// stream got each byte that came.
#[tokio::test(start_paused = true)]
async fn a_far_end_that_vanished_is_an_error_and_its_bytes_arrive() {
    let (io, mut target) = tokio::io::duplex(ROOM);
    let (client, task) = bridged(io, Copying { linger: Some(LINGER), ..Copying::default() });
    client.send_binary(b"the last words").await.unwrap();
    drop(client);
    let mut got = Vec::new();
    target.read_to_end(&mut got).await.unwrap();
    assert_eq!(got, b"the last words");
    drop(target);
    let failure = task.await.unwrap().unwrap_err();
    assert_eq!(failure.stage, pod_core::Stage::WebSocket, "{}", failure.chain());
}

/// A far end that closed and takes no more bytes does not hold the bridge in
/// the write of a message, and gets no Close in the middle of it.
#[tokio::test(start_paused = true)]
async fn a_message_that_nobody_takes_is_cut_after_the_linger() {
    let (io, mut target) = tokio::io::duplex(ROOM);
    target.write_all(&vec![7u8; 200 << 10]).await.unwrap();
    // The stream of the session holds 1 KiB: the message does not fit.
    let (near, far) = tokio::io::duplex(1024);
    let how = Copying { chunk: 256 << 10, linger: Some(LINGER) };
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        bridge_with(&session, io, how, &NoTally, |_| {}).await
    });
    let client = RelaySession::new(far, Vec::new(), None, Duration::from_secs(60));
    let start = Instant::now();
    client.send_close(1000, "").await.unwrap();
    task.await.unwrap().unwrap();
    let took = start.elapsed();
    assert!(took >= LINGER && took < LINGER * 2, "{took:?}");
    let left = next(&client).await.unwrap_err();
    assert!(matches!(left, SessionError::ClosedWithoutClose(_)), "{left:?}");
}

/// A far end that takes no bytes and sends no Close holds the bridge for the
/// bound of one write and the linger of each way, and gets no Close in the
/// middle of the message.
#[tokio::test(start_paused = true)]
async fn a_write_that_stalls_ends_the_bridge_with_no_close() {
    let (io, mut target) = tokio::io::duplex(ROOM);
    target.write_all(&vec![7u8; 200 << 10]).await.unwrap();
    let (near, mut far) = tokio::io::duplex(1024);
    let how = Copying { chunk: 256 << 10, linger: Some(LINGER) };
    let start = Instant::now();
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        bridge_with(&session, io, how, &NoTally, |_| {}).await
    });
    let failure = task.await.unwrap().unwrap_err();
    assert_eq!(failure.class, pod_core::Class::Timeout, "{}", failure.chain());
    let took = start.elapsed();
    let bound = pod_ws::client::WRITE_TIMEOUT;
    assert!(took >= bound && took <= bound + LINGER * 3, "{took:?}");
    let mut wire = Vec::new();
    far.read_to_end(&mut wire).await.unwrap();
    // The head of a frame of 64 bits of length, then its payload alone.
    assert_eq!((wire.len(), wire[0]), (1024, 0x82));
    assert!(wire[10..].iter().all(|b| *b == 7));
}

/// A read of a size of the caller's gives the same messages.
#[tokio::test]
async fn a_session_with_a_larger_read_reads_the_same_messages() {
    let payload: Vec<u8> = (0..150_000usize).map(|n| (n % 241) as u8).collect();
    for chunk in [1, 1000, 64 << 10] {
        let (near, far) = tokio::io::duplex(ROOM);
        let client = RelaySession::new(far, Vec::new(), None, Duration::from_secs(60));
        let session = server::session(near, Vec::new(), None).with_read_chunk(chunk);
        client.send_binary(&payload).await.unwrap();
        client.send_binary(b"k").await.unwrap();
        assert!(session.read_frame().await.unwrap().payload == payload, "a read of {chunk} bytes");
        assert_eq!(session.read_frame().await.unwrap().payload, b"k");
    }
}
