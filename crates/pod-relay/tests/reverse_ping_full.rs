//! The upload of an operator goes on while a Ping waits for a full socket
//! (T-4595). A Ping that waits holds the writer of the socket, or a place in
//! the line for it. A send that waits behind such a Ping must not stop it.
#![cfg(feature = "pair")]

use std::sync::Arc;
use std::time::{Duration, Instant};

use pod_relay::reverse::OperatorLimits;
use pod_relay::reverse::operator::exchange;
use pod_ws::frame;
use pod_ws::session::RelaySession;
use tokio::io::AsyncWriteExt;

const READY: &str = r#"{"type":"ready","id":"4914e9e009a64fcb88d47bb8bd1a8417"}"#;
/// The room of the socket.
const ROOM: usize = 1024;
/// A frame of this payload and its header of 8 bytes ends with the socket
/// full, so a Ping after it waits.
const CHUNK: usize = 8 * ROOM - 8;
const EVERY: Duration = Duration::from_millis(5);
const RUN: Duration = Duration::from_secs(2);
const STILL: Duration = Duration::from_secs(2);

/// Upload for [`RUN`] and give the bytes that came, or `Err` with them when
/// no byte came for [`STILL`]. With `relay_pings`, the relay pings too, so
/// the operator's Pongs wait for the same writer.
async fn upload(relay_pings: bool) -> Result<usize, usize> {
    let (client, peer) = tokio::io::duplex(ROOM);
    let (io, mut local) = tokio::io::duplex(1024 * 1024);
    // The Pings are the matter here, not the silence that they find.
    let limits =
        OperatorLimits { ping_every: EVERY, pings_allowed: u32::MAX, chunk: CHUNK, ..OperatorLimits::default() };
    let limit = Duration::from_secs(60);
    let operator =
        tokio::spawn(async move { exchange(RelaySession::new(client, Vec::new(), None, limit), io, limits).await });
    let relay = Arc::new(RelaySession::new(peer, Vec::new(), None, limit).as_server());
    relay.send_text(READY).await.unwrap();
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
