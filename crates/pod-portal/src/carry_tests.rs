//! The life of one open WebSocket on streams in memory, with the clock
//! paused: a dead client, a target that takes no bytes, each end and the
//! stop.

use std::future::pending;

use pod_ws::frame::OPCODE_CLOSE;
use pod_ws::{NoTally, server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::*;

const ROOM: usize = 1 << 20;
const DEAD: Duration = Duration::from_secs(60);

fn times() -> Times {
    let secs = Duration::from_secs;
    Times { ping: secs(20), dead: DEAD, stall: DEAD * 2, linger: secs(5), drain: Duration::ZERO, close: secs(2) }
}

impl Up for DuplexStream {}

/// A connection over streams of `room` bytes: the raw stream of the client,
/// the far side of the target, and the task.
fn open<F>(room: usize, times: Times, stopped: F) -> (DuplexStream, DuplexStream, JoinHandle<Ended>)
where
    F: Future<Output = ()> + Send + 'static,
{
    let (near, far) = tokio::io::duplex(room);
    let (up, target) = tokio::io::duplex(room);
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        carry(&session, up, &NoTally, times, &Room::new(ROOM), stopped).await
    });
    (far, target, task)
}

fn client(far: DuplexStream) -> RelaySession<DuplexStream> {
    RelaySession::new(far, Vec::new(), None, DEAD)
}

/// A client that sends nothing, no pong either, ends after the time of a
/// dead client, and its target sees the end.
#[tokio::test(start_paused = true)]
async fn a_silent_client_is_dead_after_its_time() {
    let start = Instant::now();
    let (mut far, mut target, task) = open(ROOM, times(), pending());
    let mut rest = Vec::new();
    target.read_to_end(&mut rest).await.unwrap();
    let took = start.elapsed();
    assert!(took >= DEAD && took < DEAD + Duration::from_secs(1), "{took:?}");
    drop(target);
    let ended = task.await.unwrap();
    assert_eq!(ended.why, "client_dead");
    assert_eq!(ended.failure.unwrap().class, Class::Timeout);
    // A client that stood still and goes on reads why its session ended.
    let mut left = Vec::new();
    far.read_to_end(&mut left).await.unwrap();
    let close = pod_ws::close::close_payload(Some(1001), "client_dead");
    assert!(left.ends_with(&close) && left[left.len() - close.len() - 2] == 0x80 | OPCODE_CLOSE, "{left:?}");
}

/// A client that answers the pings lives, with no byte of data.
#[tokio::test(start_paused = true)]
async fn a_client_that_answers_the_pings_lives() {
    let (far, mut target, task) = open(ROOM, times(), pending());
    let client = client(far);
    // The read answers each ping, and gives no frame.
    let read = timeout(Duration::from_secs(3600), client.read_frame()).await;
    assert!(read.is_err(), "{read:?}");
    client.send_binary(b"still here").await.unwrap();
    let mut got = [0u8; 10];
    target.read_exact(&mut got).await.unwrap();
    assert_eq!(&got, b"still here");
    client.send_close(1000, "").await.unwrap();
    // The target sees the end of the client before it goes: with both ends at
    // once, each of the two is a right answer.
    assert_eq!(target.read(&mut got).await.unwrap(), 0);
    drop(target);
    assert_eq!(task.await.unwrap().why, "client_closed");
}

/// A large message that comes in small parts for longer than the time of a dead
/// client is a sign of life.
#[tokio::test(start_paused = true)]
async fn a_client_with_a_slow_message_is_not_dead() {
    let (mut far, mut target, task) = open(ROOM, times(), pending());
    let message = pod_ws::frame::encode_slice(true, 2, &[7; 1000], pod_ws::frame::Role::Client, [1, 2, 3, 4]);
    for part in message.chunks(100) {
        sleep(DEAD / 2).await;
        far.write_all(part).await.unwrap();
    }
    let mut got = [0; 1000];
    target.read_exact(&mut got).await.unwrap();
    assert!(got == [7; 1000] && !task.is_finished());
}

/// This program stood still for longer than the time of a dead client, and the
/// client lives: it has its whole time again.
#[tokio::test(start_paused = true)]
async fn a_client_has_its_time_again_after_the_server_stood_still() {
    let (far, _target, task) = open(ROOM, times(), pending());
    let client = client(far);
    assert!(timeout(DEAD, client.read_frame()).await.is_err());
    // No task runs while the clock moves.
    tokio::time::advance(DEAD * 3 / 2).await;
    assert!(timeout(DEAD * 3, client.read_frame()).await.is_err());
    assert!(!task.is_finished());
    // A client that stays silent afterwards is dead after its time.
    let start = Instant::now();
    tokio::time::advance(DEAD * 3 / 2).await;
    assert_eq!(task.await.unwrap().why, "client_dead");
    assert!(start.elapsed() < DEAD * 3, "{:?}", start.elapsed());
}

/// A target that takes no bytes for a time under its bound stops the reads
/// of the client: the client is not taken for a dead one, and no byte is lost.
#[tokio::test(start_paused = true)]
async fn a_target_that_waits_does_not_make_its_client_dead() {
    let (near, far) = tokio::io::duplex(ROOM);
    let (up, mut target) = tokio::io::duplex(16);
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        let times = Times { stall: DEAD * 20, ..times() };
        carry(&session, up, &NoTally, times, &Room::new(ROOM), pending()).await
    });
    let client = client(far);
    let sent: Vec<u8> = (0..1000usize).map(|n| (n % 251) as u8).collect();
    client.send_binary(&sent).await.unwrap();
    client.send_close(1000, "").await.unwrap();
    sleep(DEAD * 10).await;
    assert!(!task.is_finished());
    let mut got = Vec::new();
    target.read_to_end(&mut got).await.unwrap();
    assert_eq!(got, sent);
    drop(target);
    assert_eq!(task.await.unwrap().why, "client_closed");
}

/// The far side of a target with room for 16 bytes, its client, which sent
/// `sent`, and the task.
async fn narrow(sent: &[u8]) -> (DuplexStream, RelaySession<DuplexStream>, JoinHandle<Ended>) {
    let (near, far) = tokio::io::duplex(ROOM);
    let (up, target) = tokio::io::duplex(16);
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        carry(&session, up, &NoTally, times(), &Room::new(ROOM), pending()).await
    });
    let client = client(far);
    client.send_binary(sent).await.unwrap();
    (target, client, task)
}

/// A target that takes no byte for its bound ends the connection, and its
/// client gets a Close that says so.
#[tokio::test(start_paused = true)]
async fn a_target_that_takes_no_bytes_is_left_after_its_time() {
    let start = Instant::now();
    let (_target, client, task) = narrow(&[7; 1000]).await;
    // Bytes that the server did not read when the target stalled.
    client.send_binary(&[8; 1000]).await.unwrap();
    // The read answers each ping: the client lives.
    let close = timeout(DEAD * 10, client.read_frame()).await.expect("a Close in time").unwrap();
    assert_eq!((close.opcode, &close.payload[..2]), (OPCODE_CLOSE, &1011u16.to_be_bytes()[..]));
    let ended = task.await.unwrap();
    assert_eq!(ended.why, "target_stalled");
    assert_eq!(ended.failure.unwrap().class, Class::Timeout);
    let took = start.elapsed();
    assert!(took >= DEAD * 2 && took < DEAD * 2 + Duration::from_secs(1), "{took:?}");
}

/// A target that takes some bytes before each end of its bound is slow, and
/// not stalled.
#[tokio::test(start_paused = true)]
async fn a_slow_target_is_not_a_stalled_one() {
    let sent: Vec<u8> = (0..160u8).collect();
    let (mut target, client, task) = narrow(&sent).await;
    client.send_close(1000, "").await.unwrap();
    let mut got = Vec::new();
    let mut part = [0u8; 16];
    while got.len() < sent.len() {
        sleep(DEAD * 2 - Duration::from_secs(1)).await;
        let n = target.read(&mut part).await.unwrap();
        got.extend_from_slice(&part[..n]);
    }
    assert_eq!(got, sent);
    drop(target);
    assert_eq!(task.await.unwrap().why, "client_closed");
}

/// A client that takes no bytes and sends none is dead: the slot is free
/// after the bound of one write and the linger.
#[tokio::test(start_paused = true)]
async fn a_client_that_takes_no_bytes_is_dead() {
    let start = Instant::now();
    let (near, _far) = tokio::io::duplex(1024);
    let (up, mut target) = tokio::io::duplex(ROOM);
    target.write_all(&vec![7; 100 << 10]).await.unwrap();
    let task = tokio::spawn(async move {
        let session = server::session(near, Vec::new(), None).holding_close_answer();
        carry(&session, up, &NoTally, times(), &Room::new(ROOM), pending()).await
    });
    assert_eq!(task.await.unwrap().why, "client_dead");
    let took = start.elapsed();
    assert!(took >= DEAD && took <= DEAD + times().linger * 2, "{took:?}");
}

/// The end of the target closes the client with 1000 after the last byte.
#[tokio::test(start_paused = true)]
async fn the_end_of_the_target_closes_the_client_after_its_last_byte() {
    let (far, mut target, task) = open(ROOM, times(), pending());
    target.write_all(b"the last line").await.unwrap();
    drop(target);
    let client = client(far);
    assert_eq!(client.read_frame().await.unwrap().payload, b"the last line");
    let close = client.read_frame().await.unwrap();
    assert_eq!((close.opcode, &close.payload[..2]), (OPCODE_CLOSE, &1000u16.to_be_bytes()[..]));
    let ended = task.await.unwrap();
    assert_eq!(ended.why, "target_closed");
    assert!(ended.failure.is_none());
}

/// A message over the limit closes with 1009 and has its own word.
#[tokio::test(start_paused = true)]
async fn a_message_over_the_limit_has_its_own_word() {
    let (near, far) = tokio::io::duplex(ROOM);
    let (up, _target) = tokio::io::duplex(ROOM);
    let task = tokio::spawn(async move {
        let limits = pod_ws::Limits { message: 1000, frame: 1000 };
        let session = server::session(near, Vec::new(), None).with_limits(limits);
        carry(&session, up, &NoTally, times(), &Room::new(ROOM), pending()).await
    });
    let client = client(far);
    client.send_binary(&[1; 1001]).await.unwrap();
    let close = client.read_frame().await.unwrap();
    assert_eq!((close.opcode, &close.payload[..2]), (OPCODE_CLOSE, &1009u16.to_be_bytes()[..]));
    let ended = task.await.unwrap();
    assert_eq!(ended.why, "message_too_large", "{:?}", ended.failure);
}

/// A stop waits for the drain, then closes with 1001; the answer of the
/// client ends the connection at once, and a client with no answer is left
/// after its time.
#[tokio::test(start_paused = true)]
async fn a_stop_closes_with_1001_after_the_drain() {
    for answers in [true, false] {
        let drain = Duration::from_secs(30);
        let start = Instant::now();
        let (far, mut target, task) = open(ROOM, Times { drain, ..times() }, async {});
        let client = client(far);
        target.write_all(b"in the drain").await.unwrap();
        assert_eq!(client.read_frame().await.unwrap().payload, b"in the drain");
        if answers {
            let close = client.read_frame().await.unwrap();
            assert_eq!((close.opcode, &close.payload[..2]), (OPCODE_CLOSE, &1001u16.to_be_bytes()[..]));
        }
        assert_eq!(task.await.unwrap().why, "stopped");
        let took = start.elapsed();
        let most = drain + Duration::from_secs(1) + if answers { Duration::ZERO } else { times().close };
        assert!(took >= drain && took <= most, "{took:?}");
    }
}

/// A target that sends without an end does not hold a stop.
#[tokio::test(start_paused = true)]
async fn a_stop_under_load_ends_in_its_time() {
    let (far, mut target, task) = open(ROOM, times(), sleep(Duration::from_secs(3)));
    // A target that never waits would hold the paused clock: after the Close
    // its bytes are read and dropped, and no task waits.
    let load = tokio::spawn(async move {
        while target.write_all(&[5; 4096]).await.is_ok() {
            sleep(Duration::from_millis(1)).await;
        }
    });
    let client = client(far);
    let mut bytes = 0;
    let code = loop {
        let frame = client.read_frame().await.unwrap();
        if frame.opcode == OPCODE_CLOSE {
            break u16::from_be_bytes([frame.payload[0], frame.payload[1]]);
        }
        bytes += frame.payload.len();
        // The paused clock moves only while each task waits.
        sleep(Duration::from_millis(10)).await;
    };
    assert_eq!(code, 1001);
    assert!(bytes > 0);
    assert_eq!(task.await.unwrap().why, "stopped");
    load.await.unwrap();
}
