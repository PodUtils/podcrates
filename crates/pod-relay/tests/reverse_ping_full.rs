//! The watch of an operator's link beside its sends and its local side
//! (T-4641, T-4595). The loop of an operator polls no Ping while it sends, so
//! a Ping that waits must stop no send. The watch ends a dead link, and no
//! session whose local side stands still.
#![cfg(feature = "pair")]

use std::sync::Arc;
use std::time::Duration;

use pod_relay::reverse::operator::exchange;
use pod_relay::reverse::{OperatorLimits, Outcome};
use pod_ws::frame;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::task::JoinHandle;
use tokio::time::Instant;

const READY: &str = r#"{"type":"ready","id":"4914e9e009a64fcb88d47bb8bd1a8417"}"#;
/// The room of the socket.
const ROOM: usize = 1024;
/// A frame of this payload and its header of 8 bytes ends with the socket
/// full, so a Ping after it waits.
const CHUNK: usize = 8 * ROOM - 8;
const EVERY: Duration = Duration::from_millis(5);
const RUN: Duration = Duration::from_secs(2);
const STILL: Duration = Duration::from_secs(2);
/// The limit of one write, as on the road.
const WRITE: Duration = Duration::from_secs(60);
/// When a Pong of the relay came for sure, with a Ping each 10 s.
const HEARD: Duration = Duration::from_secs(15);

type Relay = Arc<RelaySession<DuplexStream>>;

/// An operator that is ready, on a socket of `room` with a local side of
/// `local` bytes.
async fn operator(room: usize, local: usize, limits: OperatorLimits) -> (Relay, DuplexStream, JoinHandle<Outcome>) {
    let (client, peer) = tokio::io::duplex(room);
    let (io, local) = tokio::io::duplex(local);
    let task =
        tokio::spawn(async move { exchange(RelaySession::new(client, Vec::new(), None, WRITE), io, limits).await });
    let relay = Arc::new(RelaySession::new(peer, Vec::new(), None, WRITE).as_server());
    relay.send_text(READY).await.unwrap();
    (relay, local, task)
}

/// Upload for [`RUN`] and give the bytes that came, or `Err` with them when
/// no byte came for [`STILL`]. With `relay_pings`, the relay pings too, so
/// the operator's Pongs wait for the same writer.
async fn upload(relay_pings: bool) -> Result<usize, usize> {
    // No verdict of the watch: a slow machine answers a Ping late.
    let limits =
        OperatorLimits { ping_every: EVERY, pings_allowed: u32::MAX, chunk: CHUNK, ..OperatorLimits::default() };
    let (relay, mut local, operator) = operator(ROOM, 1024 * 1024, limits).await;
    let input = tokio::spawn(async move { while local.write_all(&[7; CHUNK]).await.is_ok() {} });
    let pinger = relay.clone();
    let pings = tokio::spawn(async move {
        while relay_pings && pinger.send_ping(b"relay").await.is_ok() {
            tokio::time::sleep(EVERY).await;
        }
    });
    let (began, mut came) = (Instant::now(), 0);
    let result = loop {
        if began.elapsed() > RUN {
            break Ok(came);
        }
        match tokio::time::timeout(STILL, relay.read_frame()).await {
            Ok(read) => {
                let f = read.expect("a frame of the operator");
                assert_eq!(f.opcode, frame::OPCODE_BINARY);
                came += f.payload.len();
            }
            Err(_) => break Err(came),
        }
    };
    for task in [input, pings] {
        task.abort();
    }
    operator.abort();
    result
}

#[tokio::test]
async fn a_ping_that_waits_for_a_full_socket_does_not_stop_the_upload() {
    let came = upload(false).await;
    assert!(came.is_ok(), "the upload stands still after {came:?} bytes, with no Close and no error");
}

#[tokio::test]
async fn a_ping_in_line_behind_a_pong_does_not_stop_the_upload() {
    let came = upload(true).await;
    assert!(came.is_ok(), "the upload stands still after {came:?} bytes, with no Close and no error");
}

/// The operator reads no frame while its local side stands still, so it hears
/// nothing of a relay that lives.
#[tokio::test(start_paused = true)]
async fn a_local_reader_that_stands_still_keeps_its_session() {
    let (relay, mut local, operator) = operator(64 * ROOM, ROOM, OperatorLimits::default()).await;
    let reader = relay.clone();
    let up = tokio::spawn(async move { reader.read_frame().await });
    tokio::time::sleep(HEARD).await;
    let sent: Vec<u8> = (0..400 * ROOM).map(|i| (i % 251) as u8).collect();
    let bytes = sent.clone();
    let down = tokio::spawn(async move {
        for part in bytes.chunks(ROOM) {
            relay.send_binary(part).await.expect("the operator holds its socket");
        }
        relay
    });
    tokio::time::sleep(Duration::from_secs(45)).await;
    assert!(!down.is_finished(), "the frames did not fill the queue of the operator");
    assert!(!operator.is_finished(), "the session ended while its local reader stood still");
    let mut got = vec![0; sent.len()];
    let whole = tokio::time::timeout(Duration::from_secs(5), local.read_exact(&mut got)).await;
    assert!(matches!(whole, Ok(Ok(_))), "the bytes that waited are lost: {whole:?}");
    assert!(got == sent, "the bytes are not in order");
    let _relay = down.await.unwrap();
    // The verdict of the watch does not come later either.
    tokio::time::sleep(Duration::from_secs(5)).await;
    local.write_all(b"alive").await.unwrap();
    let f = tokio::time::timeout(Duration::from_secs(5), up).await.expect("the input").unwrap().unwrap();
    assert_eq!(f.payload, b"alive");
}

/// The seconds until the session ended with `1006`.
async fn ended(operator: JoinHandle<Outcome>, since: Instant) -> u64 {
    let outcome = tokio::time::timeout(Duration::from_secs(600), operator).await;
    let outcome = outcome.expect("the session on a dead link does not end").unwrap();
    assert!(matches!(outcome, Outcome::Ended { code: 1006, .. }), "{outcome:?}");
    since.elapsed().as_secs()
}

#[tokio::test(start_paused = true)]
async fn a_dead_link_ends_an_idle_session_in_the_time_of_the_watch() {
    let (relay, _local, operator) = operator(64 * ROOM, ROOM, OperatorLimits::default()).await;
    // The relay answers the first Ping, then reads nothing more.
    let _ = tokio::time::timeout(HEARD, relay.read_frame()).await;
    let took = ended(operator, Instant::now()).await;
    assert!((25..=40).contains(&took), "the session ended after {took} s");
}

/// The link dies, the Ping waits for the full socket, and a send comes after
/// the Ping.
#[tokio::test(start_paused = true)]
async fn a_dead_link_ends_a_session_whose_send_waits_behind_a_ping() {
    let limits = OperatorLimits { chunk: ROOM - 8, ..OperatorLimits::default() };
    let (relay, mut local, operator) = operator(ROOM, 64 * ROOM, limits).await;
    let _ = tokio::time::timeout(HEARD, relay.read_frame()).await;
    let dead = Instant::now();
    // One frame fills the socket. The Ping comes 5 s later.
    local.write_all(&[7; ROOM - 8]).await.unwrap();
    tokio::time::sleep(Duration::from_secs(8)).await;
    local.write_all(&[7; ROOM - 8]).await.unwrap();
    let took = ended(operator, dead).await;
    assert!((60..=75).contains(&took), "the session ended after {took} s");
}
