//! The answer to a Ping while the way out is full: the reader goes on, no
//! frame is cut, and the newest Ping has its Pong once there is room.

use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use pod_ws::client::WRITE_TIMEOUT;
use pod_ws::frame::{self, Frame, Role};
use pod_ws::server;
use pod_ws::session::{RelaySession, close_code_and_reason, close_payload};
use pod_ws::{Body, SessionError};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::task::JoinHandle;
use tokio::time::{Instant, sleep, timeout};

type Session = Arc<RelaySession<DuplexStream>>;

/// What the stream between the two ends holds, each way.
const HOLDS: usize = 1024;
/// More than it holds.
const LARGE: usize = 64 * 1024;
/// Far under the bound of a write. The clock of each test is paused.
const SOON: Duration = Duration::from_secs(5);

/// A client over a stream whose far end is the test's.
fn client() -> (Session, DuplexStream) {
    let (near, far) = tokio::io::duplex(HOLDS);
    (Arc::new(RelaySession::new(near, Vec::new(), None, WRITE_TIMEOUT)), far)
}

fn ends() -> (Session, Session) {
    let (client, far) = client();
    (client, Arc::new(server::session(far, Vec::new(), None)))
}

/// Fill the way out of the client to its last byte. The send ends, so that no
/// writer has the way out. A frame of this size has a head of 8 bytes.
async fn fill(client: &Session) {
    timeout(SOON, client.send_binary(&[0; HOLDS - 8])).await.expect("the frame fits").expect("it goes");
}

fn framed(opcode: u8, payload: &[u8]) -> Vec<u8> {
    frame::encode(&Frame { fin: true, opcode, payload: payload.to_vec() }, Role::Server, [0; 4])
}

/// Each frame that the client wrote until nothing more comes.
async fn wrote(far: &mut DuplexStream) -> Vec<Frame> {
    let (mut bytes, mut chunk) = (Vec::new(), [0u8; 4096]);
    while let Ok(Ok(n)) = timeout(Duration::from_secs(1), far.read(&mut chunk)).await {
        if n == 0 {
            break;
        }
        bytes.extend_from_slice(&chunk[..n]);
    }
    let mut frames = Vec::new();
    while let Some((frame, used)) = frame::decode(&bytes, Role::Client).expect("whole frames alone") {
        bytes.drain(..used);
        frames.push(frame);
    }
    assert!(bytes.is_empty(), "a part of a frame is left: {} bytes", bytes.len());
    frames
}

/// The opcode of each frame, and the payload of each Pong.
fn seen(frames: &[Frame]) -> Vec<(u8, &[u8])> {
    let pong = |frame: &Frame| frame.opcode == frame::OPCODE_PONG;
    frames.iter().map(|f| (f.opcode, if pong(f) { &f.payload[..] } else { &[] })).collect()
}

/// A Ping of `from`, a message that fills the way behind it, then a Close
/// where `closes`.
fn full(from: &Session, closes: bool) -> JoinHandle<Result<(), SessionError>> {
    let from = from.clone();
    tokio::spawn(async move {
        from.send_ping(b"ping").await?;
        from.send_binary(&vec![7; LARGE]).await?;
        if closes { from.send_close(1000, "done").await } else { Ok(()) }
    })
}

/// The Pings of both ends cross while a writer of each end waits for room.
#[tokio::test(start_paused = true)]
async fn pings_that_cross_on_two_full_streams_stop_neither_end() {
    let (client, server) = ends();
    let writes = [full(&client, false), full(&server, false)];
    // Both streams are full before a reader starts.
    sleep(Duration::from_millis(1)).await;
    let both = async { tokio::join!(client.read_message(), server.read_message()) };
    let (a, b) = timeout(SOON, both).await.expect("each end reads on");
    assert_eq!((a.expect("a message").body.len(), b.expect("a message").body.len()), (LARGE, LARGE));
    for write in writes {
        write.await.expect("the task").expect("the message goes");
    }
    // Each reader goes on, and each Ping has its Pong.
    let _ = timeout(SOON, async { tokio::join!(client.read_message(), server.read_message()) }).await;
    assert_eq!((client.pongs_received(), server.pongs_received()), (1, 1));
}

/// No writer has the way out, and it is full: a reader that took it for its
/// Pong would wait there.
#[tokio::test(start_paused = true)]
async fn a_pong_with_no_room_and_no_writer_does_not_stop_the_reader() {
    let (client, mut far) = client();
    fill(&client).await;
    far.write_all(&[framed(frame::OPCODE_PING, b"one"), framed(frame::OPCODE_BINARY, b"data")].concat()).await.unwrap();
    let read = timeout(SOON, client.read_message()).await.expect("the reader goes on").expect("the message");
    assert_eq!(&read.body[..], b"data");
    // The Pong goes while a read waits, once there is room.
    let (reader, started) = (client.clone(), Instant::now());
    let waits = tokio::spawn(async move { reader.read_message().await.map(|m| m.opcode) });
    let frames = wrote(&mut far).await;
    assert_eq!(seen(&frames), [(frame::OPCODE_BINARY, &b""[..]), (frame::OPCODE_PONG, b"one")]);
    assert!(started.elapsed() < SOON);
    waits.abort();
}

/// A Pong goes in part, and the read that began it is dropped: the next frame
/// waits for its rest, and a send that is dropped before its frame cuts nothing.
#[tokio::test(start_paused = true)]
async fn a_pong_that_went_in_part_is_whole_before_the_next_frame() {
    let (client, mut far) = client();
    fill(&client).await;
    far.write_all(&framed(frame::OPCODE_PING, &[b'p'; 100])).await.unwrap();
    // Room for a part of the Pong.
    let mut frames = vec![0u8; 7];
    far.read_exact(&mut frames).await.unwrap();
    assert!(timeout(Duration::from_millis(10), client.read_message()).await.is_err(), "no message came");
    assert!(timeout(Duration::from_millis(10), client.send_binary(b"dropped")).await.is_err(), "no room");
    let sender = client.clone();
    let sent = tokio::spawn(async move { sender.send_binary(b"after").await });
    let mut chunk = [0u8; 4096];
    while let Ok(Ok(n)) = timeout(Duration::from_secs(1), far.read(&mut chunk)).await {
        frames.extend_from_slice(&chunk[..n]);
    }
    sent.await.unwrap().expect("the frame goes");
    let mut got = Vec::new();
    while let Some((frame, used)) = frame::decode(&frames, Role::Client).expect("whole frames alone") {
        frames.drain(..used);
        got.push((frame.opcode, frame.payload.len()));
    }
    assert_eq!(got, [(frame::OPCODE_BINARY, HOLDS - 8), (frame::OPCODE_PONG, 100), (frame::OPCODE_BINARY, 5)]);
    assert!(frames.is_empty());
}

/// A read that its caller holds and does not poll, with a Pong on its way,
/// keeps the way out from no writer.
#[tokio::test(start_paused = true)]
async fn a_read_that_is_held_and_not_polled_stops_no_writer() {
    let (client, mut far) = client();
    fill(&client).await;
    far.write_all(&framed(frame::OPCODE_PING, b"held")).await.unwrap();
    far.read_exact(&mut [0u8; 3]).await.unwrap();
    let mut read = std::pin::pin!(client.read_message());
    assert!(poll_fn(|cx| Poll::Ready(read.as_mut().poll(cx).is_pending())).await);
    let drained = tokio::spawn(async move {
        let mut all = Vec::new();
        let _ = timeout(Duration::from_secs(1), far.read_to_end(&mut all)).await;
        (all, far)
    });
    timeout(SOON, client.send_binary(b"sent")).await.expect("the way out is free").expect("it goes");
    let (all, _far) = drained.await.unwrap();
    // The rest of the first frame, the Pong and the message: 6 bytes of a head each.
    assert_eq!(all.len(), HOLDS - 3 + 10 + 10);
}

/// The writer sends the Pong of a Ping that came while its frame went, with no
/// read after it.
#[tokio::test(start_paused = true)]
async fn a_writer_sends_the_pong_that_waited_for_its_frame() {
    let (client, mut far) = client();
    let sender = client.clone();
    let sent = tokio::spawn(async move { sender.send_body(Body::from(vec![1u8; LARGE])).await });
    sleep(Duration::from_millis(1)).await;
    far.write_all(&[framed(frame::OPCODE_PING, b"p"), framed(frame::OPCODE_BINARY, b"data")].concat()).await.unwrap();
    assert_eq!(&client.read_message().await.unwrap().body[..], b"data");
    let frames = wrote(&mut far).await;
    assert_eq!(seen(&frames), [(frame::OPCODE_BINARY, &b""[..]), (frame::OPCODE_PONG, b"p")]);
    sent.await.unwrap().expect("the message goes");
}

/// RFC 6455 section 5.5.3: many Pings with no room for an answer get the
/// newest one, after the one that had begun.
#[tokio::test(start_paused = true)]
async fn many_pings_with_no_room_leave_one_answer() {
    const PINGS: u32 = 10_000;
    let (client, mut far) = client();
    fill(&client).await;
    // The first Pong starts, and takes this room.
    let mut first = [0u8; 2];
    far.read_exact(&mut first).await.unwrap();
    let reader = client.clone();
    let read = tokio::spawn(async move { reader.read_message().await.map(|m| m.body.len()) });
    let pings = async {
        for n in 0..PINGS {
            far.write_all(&framed(frame::OPCODE_PING, &n.to_be_bytes())).await.unwrap();
        }
        far.write_all(&framed(frame::OPCODE_BINARY, b"data")).await.unwrap();
    };
    timeout(SOON, pings).await.expect("the reader takes each Ping");
    assert_eq!(timeout(SOON, read).await.expect("the data behind the Pings").unwrap().unwrap(), 4);
    let sender = client.clone();
    let sent = tokio::spawn(async move { sender.send_binary(b"mine").await });
    let mut all = first.to_vec();
    let _ = timeout(Duration::from_secs(1), far.read_to_end(&mut all)).await;
    sent.await.unwrap().expect("the data goes");
    let mut pongs = Vec::new();
    while let Some((frame, used)) = frame::decode(&all, Role::Client).expect("whole frames alone") {
        all.drain(..used);
        if frame.opcode == frame::OPCODE_PONG {
            pongs.push(u32::from_be_bytes(frame.payload[..].try_into().unwrap()));
        }
    }
    assert_eq!(pongs, [0, PINGS - 1]);
}

/// Pings cross on two full streams, and each end closes behind its bytes: each
/// reads the message, then the Close.
#[tokio::test(start_paused = true)]
async fn a_close_behind_a_full_stream_comes_to_both_ends() {
    for server_closes in [false, true] {
        let (client, server) = ends();
        let writes = [full(&client, true), full(&server, server_closes)];
        sleep(Duration::from_millis(1)).await;
        let read = async |end: &Session| {
            let message = end.read_message().await.expect("the message");
            let close = end.read_message().await.expect("the Close");
            (message.body.len(), close.opcode, close_code_and_reason(&close.body).0)
        };
        let both = async { tokio::join!(read(&client), read(&server)) };
        let (a, b) = timeout(SOON, both).await.expect("both ends close");
        let want = (LARGE, frame::OPCODE_CLOSE, Some(1000));
        assert_eq!((a, b), (want, want), "the server closes too: {server_closes}");
        for write in writes {
            write.await.unwrap().expect("each frame goes");
        }
    }
}

/// A Pong that waits is not sent after the far end's Close, and the answer to
/// the Close is the last frame.
#[tokio::test(start_paused = true)]
async fn the_answer_to_a_close_goes_and_the_pong_that_waited_does_not() {
    let (client, mut far) = client();
    fill(&client).await;
    let close = framed(frame::OPCODE_CLOSE, &close_payload(Some(1000), "bye"));
    far.write_all(&[framed(frame::OPCODE_PING, b"late"), close].concat()).await.unwrap();
    let reader = client.clone();
    let read = tokio::spawn(async move { reader.read_message().await.map(|m| m.opcode) });
    // The reader has both while there is no room.
    sleep(Duration::from_millis(1)).await;
    let frames = wrote(&mut far).await;
    assert_eq!(seen(&frames), [(frame::OPCODE_BINARY, &b""[..]), (frame::OPCODE_CLOSE, b"")]);
    assert_eq!(read.await.unwrap().unwrap(), frame::OPCODE_CLOSE);
}

/// A far end that takes nothing ends the read at the bound of a write, after
/// each message that came before.
#[tokio::test(start_paused = true)]
async fn a_pong_that_never_goes_ends_the_read_at_the_bound_of_a_write() {
    let (client, mut far) = client();
    fill(&client).await;
    let started = Instant::now();
    far.write_all(&framed(frame::OPCODE_PING, b"p")).await.unwrap();
    let reader = client.clone();
    let reads = tokio::spawn(async move {
        let mut messages = 0;
        loop {
            match reader.read_message().await {
                Ok(_) => messages += 1,
                Err(e) => return (messages, e),
            }
        }
    });
    for _ in 0..5 {
        sleep(Duration::from_secs(10)).await;
        far.write_all(&framed(frame::OPCODE_BINARY, b"data")).await.unwrap();
    }
    let (messages, error) = timeout(WRITE_TIMEOUT, reads).await.expect("the read ends").unwrap();
    assert_eq!(messages, 5);
    assert!(matches!(error, SessionError::WriteStalled(_)), "{error:?}");
    let took = started.elapsed();
    assert!(took >= WRITE_TIMEOUT && took < WRITE_TIMEOUT + SOON, "{took:?}");
    assert!(client.send_binary(b"no more").await.is_err());
}
