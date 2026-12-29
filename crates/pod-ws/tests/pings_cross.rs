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

/// A Ping that its caller holds and does not poll, as the watch of a `select!`
/// whose other arm sends: with a place in the line of the writers, and with a
/// part of it on its way, it stops neither a send nor a Pong.
#[tokio::test(start_paused = true)]
async fn a_ping_that_is_held_and_not_polled_stops_no_writer_and_no_pong() {
    for room in [0, 3] {
        let (client, mut far) = client();
        fill(&client).await;
        far.read_exact(&mut vec![0u8; room]).await.unwrap();
        let mut ping = std::pin::pin!(client.send_ping(b"held"));
        assert!(poll_fn(|cx| Poll::Ready(ping.as_mut().poll(cx).is_pending())).await);
        far.write_all(&framed(frame::OPCODE_PING, b"far")).await.unwrap();
        let reader = client.clone();
        let read = tokio::spawn(async move { reader.read_message().await.map(|m| m.opcode) });
        sleep(Duration::from_millis(1)).await;
        // The Ping is the last one that polled the socket.
        assert!(poll_fn(|cx| Poll::Ready(ping.as_mut().poll(cx).is_pending())).await);
        let (sender, mut all) = (client.clone(), Vec::new());
        let sent = tokio::spawn(async move { sender.send_binary(b"sent").await });
        let _ = timeout(Duration::from_secs(1), far.read_to_end(&mut all)).await;
        // The rest of the first frame, the Pong, the Ping and the message.
        assert_eq!(all.len(), HOLDS - room + 9 + 10 + 10, "{room}");
        sent.await.unwrap().expect("the message goes");
        ping.await.expect("the Ping went");
        read.abort();
    }
}

/// The reader alone sends the Pong, though a Ping that nobody polls looked at
/// the socket after it.
#[tokio::test(start_paused = true)]
async fn the_socket_wakes_the_reader_behind_a_ping_that_is_held() {
    let (client, mut far) = client();
    fill(&client).await;
    far.write_all(&framed(frame::OPCODE_PING, b"far")).await.unwrap();
    let reader = client.clone();
    let read = tokio::spawn(async move { reader.read_message().await.map(|m| m.opcode) });
    sleep(Duration::from_millis(1)).await;
    let mut ping = std::pin::pin!(client.send_ping(b"held"));
    assert!(poll_fn(|cx| Poll::Ready(ping.as_mut().poll(cx).is_pending())).await);
    let frames = wrote(&mut far).await;
    let want = [(frame::OPCODE_BINARY, &b""[..]), (frame::OPCODE_PONG, b"far"), (frame::OPCODE_PING, b"")];
    assert_eq!(seen(&frames), want);
    read.abort();
}

/// A Ping with no room ends at the bound of a write, as its watch needs it.
#[tokio::test(start_paused = true)]
async fn a_ping_that_never_goes_fails_at_the_bound_of_a_write() {
    let (client, _far) = client();
    fill(&client).await;
    let started = Instant::now();
    let sent = timeout(WRITE_TIMEOUT + SOON, client.send_ping(b"p")).await.expect("the Ping ends");
    assert!(matches!(sent, Err(SessionError::WriteStalled(_))), "{sent:?}");
    assert!(started.elapsed() >= WRITE_TIMEOUT);
    // The way out is cut: the next one ends at once.
    let next = timeout(SOON, client.send_ping(b"q")).await.expect("at once");
    assert!(matches!(next, Err(SessionError::WriteStalled(_))), "{next:?}");
}
/// A send that is held in its middle and not polled keeps the way out: the next
/// frame fails once nothing went for the bound of a write, and a Close and a
/// Ping after it at once.
#[tokio::test(start_paused = true)]
async fn a_frame_behind_a_send_that_nobody_polls_fails_at_the_bound() {
    let (client, _far) = client();
    let mut held = std::pin::pin!(client.send_binary(&[1; LARGE]));
    assert!(poll_fn(|cx| Poll::Ready(held.as_mut().poll(cx).is_pending())).await);
    sleep(SOON).await;
    let started = Instant::now();
    let sent = timeout(WRITE_TIMEOUT + SOON, client.send_binary(b"next")).await.expect("the send ends");
    assert!(matches!(sent, Err(SessionError::WriteStalled(_))), "{sent:?}");
    assert!(started.elapsed() >= WRITE_TIMEOUT, "{:?}", started.elapsed());
    let started = Instant::now();
    assert!(matches!(client.send_close(1000, "").await, Err(SessionError::WriteStalled(_))));
    assert!(matches!(client.send_ping(b"p").await, Err(SessionError::WriteStalled(_))));
    assert_eq!(started.elapsed(), Duration::ZERO, "no second wait");
}

/// The program stood still for longer than the bound of a write, as on a host
/// that was paused, and a sender in the line looks first: its wait starts again,
/// and the session goes on. The bound still holds after that.
#[tokio::test(start_paused = true)]
async fn a_program_that_stood_still_cuts_no_session() {
    for goes_on in [true, false] {
        let (client, mut far) = client();
        // One more poll sends the rest of it, once there is room.
        let mut held = std::pin::pin!(client.send_binary(&[1; HOLDS + 100]));
        assert!(poll_fn(|cx| Poll::Ready(held.as_mut().poll(cx).is_pending())).await);
        let (sender, pinger) = (client.clone(), client.clone());
        let next = tokio::spawn(async move { sender.send_binary(b"next").await });
        let ping = tokio::spawn(async move { pinger.send_ping(b"p").await });
        sleep(Duration::from_millis(1)).await;
        tokio::time::advance(3 * WRITE_TIMEOUT).await;
        sleep(SOON).await;
        assert!(!next.is_finished() && !ping.is_finished(), "the waits start again");
        if goes_on {
            far.read_exact(&mut vec![0u8; HOLDS]).await.unwrap();
            held.await.expect("the rest of the frame");
            next.await.unwrap().expect("the next frame");
            ping.await.unwrap().expect("the Ping");
            client.send_close(1000, "").await.expect("the session goes on");
        } else {
            let started = Instant::now();
            for sent in [next, ping] {
                assert!(matches!(sent.await.unwrap(), Err(SessionError::WriteStalled(_))));
            }
            assert!(started.elapsed() < WRITE_TIMEOUT + SOON, "{:?}", started.elapsed());
        }
    }
}

/// Four senders in line on a slow link that lives: the last one waits for longer
/// than the bound of one write, and each message goes. A Pong and a Ping go too.
#[tokio::test(start_paused = true)]
async fn a_line_of_senders_on_a_slow_link_has_no_bound() {
    let (client, mut far) = client();
    let sends: Vec<_> = (0..4)
        .map(|_| {
            let client = client.clone();
            tokio::spawn(async move { client.send_binary(&[1; 32 * HOLDS]).await })
        })
        .collect();
    sleep(Duration::from_millis(1)).await;
    far.write_all(&framed(frame::OPCODE_PING, b"far")).await.unwrap();
    let (reader, pinger, started) = (client.clone(), client.clone(), Instant::now());
    let read = tokio::spawn(async move { reader.read_message().await.map(|m| m.opcode) });
    let ping = tokio::spawn(async move { pinger.send_ping(b"near").await });
    let drain = tokio::spawn(async move {
        let (mut all, mut chunk) = (Vec::new(), [0u8; HOLDS]);
        // 1 KiB each 1.5 s: about 48 s for each message.
        while all.len() < 4 * 32 * HOLDS {
            let n = far.read(&mut chunk).await.unwrap();
            all.extend_from_slice(&chunk[..n]);
            sleep(Duration::from_millis(1500)).await;
        }
        let _ = timeout(Duration::from_secs(1), far.read_to_end(&mut all)).await;
        (all, far)
    });
    for send in sends {
        send.await.unwrap().expect("the message goes");
    }
    assert!(started.elapsed() > 2 * WRITE_TIMEOUT, "{:?}", started.elapsed());
    ping.await.unwrap().expect("the Ping goes");
    let (mut all, _far) = drain.await.unwrap();
    let mut opcodes = Vec::new();
    while let Some((frame, used)) = frame::decode(&all, Role::Client).expect("whole frames alone") {
        all.drain(..used);
        opcodes.push(frame.opcode);
    }
    let (data, pong, ping) = (frame::OPCODE_BINARY, frame::OPCODE_PONG, frame::OPCODE_PING);
    assert_eq!(opcodes, [data, pong, ping, data, data, data]);
    assert!(!read.is_finished(), "the read waits for a message");
    read.abort();
}
/// A caller that takes no message for two minutes, as its target takes no
/// bytes: that is no silence of the link. The Pong and the Ping that waited go
/// after it, the watch finds the link alive, and each message is there.
#[tokio::test(start_paused = true)]
async fn a_pause_of_the_caller_is_no_silence_of_the_link() {
    let (client, mut far) = client();
    // The far end answered a Ping once, so that the watch judges it.
    client.send_ping(b"one").await.unwrap();
    assert_eq!(seen(&wrote(&mut far).await), [(frame::OPCODE_PING, &b""[..])]);
    far.write_all(&[framed(frame::OPCODE_PONG, b"one"), framed(frame::OPCODE_BINARY, b"a")].concat()).await.unwrap();
    assert_eq!(&client.read_message().await.unwrap().body[..], b"a");
    let mut watch = std::pin::pin!(client.watch_liveness(Duration::from_secs(10), 3));
    let mut watched = async |time| timeout(time, watch.as_mut()).await.is_err();
    assert!(watched(Duration::from_secs(5)).await);
    fill(&client).await;
    far.write_all(&[framed(frame::OPCODE_PING, b"far"), framed(frame::OPCODE_BINARY, b"b")].concat()).await.unwrap();
    assert_eq!(&client.read_message().await.unwrap().body[..], b"b");
    far.write_all(&framed(frame::OPCODE_BINARY, b"c")).await.unwrap();
    // Nobody polls the session. The far end takes what was sent.
    let first = wrote(&mut far).await;
    sleep(Duration::from_secs(120)).await;
    assert!(watched(Duration::from_secs(1)).await, "the link is alive");
    assert_eq!(&timeout(SOON, client.read_message()).await.unwrap().unwrap().body[..], b"c");
    client.send_binary(b"on").await.expect("the session goes on");
    let (data, pong, ping) = (frame::OPCODE_BINARY, frame::OPCODE_PONG, frame::OPCODE_PING);
    let frames: Vec<Frame> = first.into_iter().chain(wrote(&mut far).await).collect();
    assert_eq!(seen(&frames), [(data, &b""[..]), (pong, b"far"), (ping, b""), (data, b"")]);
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
