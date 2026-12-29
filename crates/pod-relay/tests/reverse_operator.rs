//! The operator runner (podssh T-080), offline: `exchange` over an in-memory stream,
//! against a scripted relay that writes WebSocket frames as the live relay
//! did (`ready {id}`, data with no id, a text `reject` before a Close; see
//! `scripts/capture-reverse.py`).
#![cfg(feature = "pair")]

use std::time::Duration;

use pod_relay::reverse::operator::{QUEUE_BEFORE_READY, exchange};
use pod_relay::reverse::{OperatorLimits, Outcome};
use pod_ws::frame::{self, Frame, Role};
use pod_ws::session::{RelaySession, close_code_and_reason};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const ID: &str = "4914e9e009a64fcb88d47bb8bd1a8417";
const LIMIT: Duration = Duration::from_secs(5);

fn ready() -> String {
    format!(r#"{{"type":"ready","id":"{ID}"}}"#)
}

struct Relay {
    peer: DuplexStream,
    buf: Vec<u8>,
}

impl Relay {
    async fn send(&mut self, opcode: u8, payload: &[u8]) {
        let bytes = frame::encode(&Frame { fin: true, opcode, payload: payload.to_vec() }, Role::Server, [0; 4]);
        self.peer.write_all(&bytes).await.unwrap();
    }

    async fn close(&mut self, code: u16, reason: &str) {
        let mut payload = code.to_be_bytes().to_vec();
        payload.extend_from_slice(reason.as_bytes());
        self.send(frame::OPCODE_CLOSE, &payload).await;
    }

    /// The operator's next frame other than a Ping, or `None` after `wait`.
    async fn next(&mut self, wait: Duration) -> Option<Frame> {
        tokio::time::timeout(wait, async {
            loop {
                if let Some((f, used)) = frame::decode(&self.buf, Role::Client).expect("a valid operator frame") {
                    self.buf.drain(..used);
                    if f.opcode == frame::OPCODE_PING {
                        continue;
                    }
                    return f;
                }
                let mut chunk = [0u8; 8192];
                let n = self.peer.read(&mut chunk).await.unwrap();
                assert!(n > 0, "the operator closed the stream");
                self.buf.extend_from_slice(&chunk[..n]);
            }
        })
        .await
        .ok()
    }
}

fn limits() -> OperatorLimits {
    OperatorLimits {
        ready_limit: Duration::from_secs(3),
        close_limit: Duration::from_secs(2),
        ping_every: Duration::from_secs(60),
        pings_allowed: 3,
        node_ends: None,
        on_ready: None,
        eof_idle: None,
        chunk: 65536,
    }
}

/// An operator over one pipe to the scripted relay, with `local` as the
/// user's side.
fn start(limits: OperatorLimits) -> (Relay, DuplexStream, tokio::task::JoinHandle<Outcome>) {
    let (client, peer) = tokio::io::duplex(4 * 1024 * 1024);
    let (io, local) = tokio::io::duplex(4 * 1024 * 1024);
    let task = tokio::spawn(async move {
        let session = RelaySession::new(client, Vec::new(), None, LIMIT);
        exchange(session, io, limits).await
    });
    (Relay { peer, buf: Vec::new() }, local, task)
}

async fn outcome(task: tokio::task::JoinHandle<Outcome>) -> Outcome {
    tokio::time::timeout(LIMIT, task).await.expect("an outcome in time").unwrap()
}

#[tokio::test]
async fn input_before_ready_is_kept_then_sent_in_order() {
    let (mut relay, mut local, _task) = start(limits());
    local.write_all(b"early ").await.unwrap();
    local.write_all(b"bytes").await.unwrap();
    assert!(relay.next(Duration::from_millis(500)).await.is_none(), "no data frame before ready");
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    let mut got = Vec::new();
    while got.len() < 11 {
        let f = relay.next(LIMIT).await.expect("the kept input");
        assert_eq!(f.opcode, frame::OPCODE_BINARY, "the operator sends no text frame");
        got.extend_from_slice(&f.payload);
    }
    assert_eq!(got, b"early bytes", "bare and in order: no id added");
    relay.send(frame::OPCODE_BINARY, b"back").await;
    relay.send(frame::OPCODE_BINARY, b"").await;
    let mut back = [0u8; 4];
    local.read_exact(&mut back).await.unwrap();
    assert_eq!(&back, b"back");
}

#[tokio::test]
async fn each_close_after_ready_but_1000_is_a_failure_with_its_code_and_reason() {
    for (code, reason) in
        [(1008, "wait for ready"), (1003, "binary frames required"), (1009, "frame byte cap"), (1000, "session ended")]
    {
        let (mut relay, _local, task) = start(limits());
        relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
        relay.close(code, reason).await;
        let got = outcome(task).await;
        assert_eq!(got, Outcome::Ended { code, reason: reason.into() });
        assert_eq!(got.is_success(), code == 1000, "{got:?}");
    }
}

#[tokio::test]
async fn legacy_node_interruptions_fail_after_ready() {
    for reason in ["the node's local side does not read", "the node is stopping", "the node is upgrading"] {
        let (mut relay, _local, task) = start(limits());
        relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
        relay.close(1000, reason).await;
        let end = outcome(task).await;
        assert!(!end.is_success(), "{end:?}");
    }
}

#[tokio::test]
async fn a_node_interruption_crossing_the_local_close_is_a_failure() {
    for code in [1000, 1011] {
        let (mut relay, mut local, task) = start(limits());
        relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
        local.shutdown().await.unwrap();
        assert_eq!(relay.next(LIMIT).await.unwrap().opcode, frame::OPCODE_CLOSE);
        let reason = "the node is upgrading";
        relay.close(code, reason).await;
        assert_eq!(outcome(task).await, Outcome::Interrupted { code, reason: reason.into() });
    }
}

/// The relay cuts the Close's reason to 123 bytes; the text `reject` before
/// it carries the node's whole reason, and that is the one kept.
#[tokio::test]
async fn a_long_reject_reason_reaches_the_outcome_whole() {
    let (mut relay, _local, task) = start(limits());
    let reason = "r".repeat(200);
    let reject = format!(r#"{{"type":"reject","id":"{ID}","reason":"{reason}"}}"#);
    relay.send(frame::OPCODE_TEXT, reject.as_bytes()).await;
    relay.close(1011, &reason[..123]).await;
    let got = outcome(task).await;
    assert_eq!(got, Outcome::NeverReady { code: Some(1011), reason });
    assert!(!got.is_success());
}

#[tokio::test]
async fn no_ready_in_time_fails_and_is_never_a_success() {
    let (mut relay, _local, task) = start(OperatorLimits { ready_limit: Duration::from_millis(300), ..limits() });
    let got = outcome(task).await;
    assert!(matches!(&got, Outcome::NeverReady { code: None, reason } if reason.contains("did not answer")), "{got:?}");
    assert!(!got.is_success());
    let f = relay.next(LIMIT).await.expect("a Close");
    assert_eq!((f.opcode, close_code_and_reason(&f.payload).0), (frame::OPCODE_CLOSE, Some(1000)));
}

/// An upload that starts at once is more than the queue: the operator stops
/// to read, and each byte goes in order once the node is ready.
#[tokio::test]
async fn more_input_than_the_queue_waits_for_ready() {
    let (mut relay, mut local, task) = start(limits());
    // More than the queue, the channel of the input and the pipe hold.
    let sent: Vec<u8> = (0..QUEUE_BEFORE_READY * 10).map(|i| (i % 251) as u8).collect();
    let bytes = sent.clone();
    let writer = tokio::spawn(async move {
        local.write_all(&bytes).await.unwrap();
        local
    });
    assert!(relay.next(Duration::from_millis(500)).await.is_none(), "no data frame before ready");
    assert!(!task.is_finished(), "the session ended before the node was ready");
    assert!(!writer.is_finished(), "the operator keeps all of the input");
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    let mut got = Vec::new();
    while got.len() < sent.len() {
        got.extend_from_slice(&relay.next(LIMIT).await.expect("the input").payload);
    }
    assert!(got == sent, "the input is not whole or not in order");
    drop(writer);
}

/// After `ready`, a text `close` keeps its reason for the outcome.
#[tokio::test]
async fn a_text_close_after_ready_keeps_its_reason() {
    let (mut relay, _local, task) = start(limits());
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    let close = format!(r#"{{"type":"close","id":"{ID}","reason":"the node is stopping"}}"#);
    relay.send(frame::OPCODE_TEXT, close.as_bytes()).await;
    relay.close(1000, "close").await;
    assert_eq!(outcome(task).await, Outcome::Interrupted { code: 1000, reason: "the node is stopping".into() });
}

/// At the end of the input: a Close 1000, then the last bytes still arrive
/// until the relay answers it.
#[tokio::test]
async fn the_end_of_input_sends_a_close_and_waits_for_the_last_bytes() {
    let (mut relay, mut local, task) = start(limits());
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    local.write_all(b"last").await.unwrap();
    local.shutdown().await.unwrap();
    let f = relay.next(LIMIT).await.expect("the input");
    assert_eq!(f.payload, b"last");
    let f = relay.next(LIMIT).await.expect("a Close");
    assert_eq!((f.opcode, close_code_and_reason(&f.payload).0), (frame::OPCODE_CLOSE, Some(1000)));
    relay.send(frame::OPCODE_BINARY, b"tail").await;
    relay.close(1000, "").await;
    let mut tail = [0u8; 4];
    local.read_exact(&mut tail).await.unwrap();
    assert_eq!(&tail, b"tail");
    assert_eq!(outcome(task).await, Outcome::LocalEnd);
}

/// A Close that crosses this side's Close with another code than `1000` is
/// a failure: the node's end of the session broke before the last bytes.
#[tokio::test]
async fn a_close_that_crosses_the_end_of_input_with_another_code_is_a_failure() {
    let (mut relay, mut local, task) = start(limits());
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    local.shutdown().await.unwrap();
    let f = relay.next(LIMIT).await.expect("a Close");
    assert_eq!((f.opcode, close_code_and_reason(&f.payload).0), (frame::OPCODE_CLOSE, Some(1000)));
    relay.close(1011, "write failed").await;
    let outcome = outcome(task).await;
    assert_eq!(outcome, Outcome::Ended { code: 1011, reason: "write failed".into() });
    assert!(!outcome.is_success());
}

/// A leg of the resumable layer (podssh T-388): when the input ends, the operator
/// sends no Close of its own, takes and drops the node's bytes still on
/// their way, and ends with the node's close; a Close of its own would cross
/// those bytes, and the relay ends the node's socket for a frame of an id it
/// forgot.
#[tokio::test]
async fn with_the_layer_the_end_of_the_input_waits_for_the_node_to_close() {
    let limits = OperatorLimits { node_ends: Some(Duration::from_secs(3)), ..limits() };
    let (mut relay, local, task) = start(limits);
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    drop(local);
    relay.send(frame::OPCODE_BINARY, b"the node's last bytes").await;
    assert!(
        relay.next(Duration::from_millis(800)).await.is_none(),
        "no Close of the operator's while the node may send"
    );
    relay.close(1000, "").await;
    assert_eq!(outcome(task).await, Outcome::LocalEnd);
}

/// A node that does not end the session in the time gets the operator's
/// Close after it, and its answer ends the session.
#[tokio::test]
async fn with_the_layer_a_node_that_does_not_close_gets_a_close_after_the_wait() {
    let limits = OperatorLimits { node_ends: Some(Duration::from_millis(500)), ..limits() };
    let (mut relay, local, task) = start(limits);
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    drop(local);
    assert!(relay.next(Duration::from_millis(300)).await.is_none(), "no Close before the wait");
    let close = relay.next(LIMIT).await.expect("the Close after the wait");
    assert_eq!(close.opcode, frame::OPCODE_CLOSE);
    relay.close(1000, "").await;
    assert_eq!(outcome(task).await, Outcome::LocalEnd);
}

/// A local side that holds each write until a flush, as the line buffer of
/// a process's stdout holds the bytes after its last newline.
struct HeldUntilFlush {
    inner: DuplexStream,
    held: Vec<u8>,
}

impl tokio::io::AsyncRead for HeldUntilFlush {
    fn poll_read(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut tokio::io::ReadBuf<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        std::pin::Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl tokio::io::AsyncWrite for HeldUntilFlush {
    fn poll_write(
        mut self: std::pin::Pin<&mut Self>,
        _cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> std::task::Poll<std::io::Result<usize>> {
        self.held.extend_from_slice(buf);
        std::task::Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(
        mut self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        let this = &mut *self;
        while !this.held.is_empty() {
            match std::pin::Pin::new(&mut this.inner).poll_write(cx, &this.held) {
                std::task::Poll::Ready(Ok(n)) => {
                    this.held.drain(..n);
                }
                other => return other.map(|r| r.map(|_| ())),
            }
        }
        std::pin::Pin::new(&mut this.inner).poll_flush(cx)
    }

    fn poll_shutdown(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<std::io::Result<()>> {
        self.poll_flush(cx)
    }
}

/// The node's bytes reach a local side that buffers its writes, before the
/// end of the session: SSH through `ProxyCommand` on a process's stdout
/// waits for the server's binary KEXINIT, which has no newline
/// (PodUtils/podnet#502, T-327).
#[tokio::test]
async fn the_node_bytes_reach_a_buffered_local_side_at_once() {
    let (client, peer) = tokio::io::duplex(4 * 1024 * 1024);
    let (io, mut local) = tokio::io::duplex(4 * 1024 * 1024);
    let held = HeldUntilFlush { inner: io, held: Vec::new() };
    let _task = tokio::spawn(async move {
        let session = RelaySession::new(client, Vec::new(), None, LIMIT);
        exchange(session, held, limits()).await
    });
    let mut relay = Relay { peer, buf: Vec::new() };
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    relay.send(frame::OPCODE_BINARY, b"SSH-2.0-sshd\r\n").await;
    relay.send(frame::OPCODE_BINARY, b"\x00\x00\x01\x14\x0a\x14kexinit-with-no-newline").await;
    let want = b"SSH-2.0-sshd\r\n\x00\x00\x01\x14\x0a\x14kexinit-with-no-newline";
    let mut got = vec![0u8; want.len()];
    tokio::time::timeout(LIMIT, local.read_exact(&mut got)).await.expect("the bytes before the end").unwrap();
    assert_eq!(&got[..], &want[..]);
}

/// An abort of the task that runs `exchange` (a leg cut by its owner, as in
/// podssh's test of a resume) closes the socket and the local stream at
/// once, with no write of either side to find the loss (PodUtils/podssh#361).
#[tokio::test]
async fn an_aborted_exchange_closes_the_socket_and_the_local_stream_at_once() {
    let (mut relay, mut local, task) = start(limits());
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    local.write_all(b"up").await.unwrap();
    assert_eq!(relay.next(LIMIT).await.expect("the input").payload, b"up");
    relay.send(frame::OPCODE_BINARY, b"down").await;
    let mut down = [0u8; 4];
    local.read_exact(&mut down).await.unwrap();
    task.abort();
    let cut = Duration::from_secs(1);
    let socket_closed = tokio::time::timeout(cut, async {
        let mut chunk = [0u8; 8192];
        while relay.peer.read(&mut chunk).await.map(|n| n > 0).unwrap_or(false) {}
    })
    .await;
    assert!(socket_closed.is_ok(), "the role's socket stays open after the abort");
    let mut rest = Vec::new();
    let local_ended = tokio::time::timeout(cut, local.read_to_end(&mut rest)).await;
    assert!(local_ended.is_ok(), "the local stream gets no end after the abort");
}

/// The chunk of the input (PodUtils/podssh#369, T-1694): with
/// `OperatorLimits::chunk` of `SLOW_CHUNK`, no frame carries more than 8
/// KiB of a write of 64 KiB. The default promises no large frame: the
/// socket can give the write in small reads (T-1868). Each byte arrives
/// in order either way.
#[tokio::test]
async fn the_input_goes_in_frames_of_the_chunk_at_most() {
    for (chunk, slow) in [(pod_session::SLOW_CHUNK, true), (65536, false)] {
        let (mut relay, mut local, _task) = start(OperatorLimits { chunk, ..limits() });
        relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
        let written: Vec<u8> = (0..64 * 1024).map(|n| n as u8).collect();
        local.write_all(&written).await.unwrap();
        let (mut got, mut largest) = (Vec::new(), 0);
        while got.len() < written.len() {
            let f = relay.next(LIMIT).await.expect("the input");
            assert_eq!(f.opcode, frame::OPCODE_BINARY);
            largest = largest.max(f.payload.len());
            got.extend_from_slice(&f.payload);
        }
        assert_eq!(got, written, "in order");
        if slow {
            assert!(largest <= pod_session::SLOW_CHUNK, "a largest frame of {largest} bytes with a chunk of {chunk}");
        }
    }
}

/// The input that comes before `ready` waits in a queue, and the queue goes
/// in frames of the chunk too (T-1969): two reads of 8 KiB in the queue
/// made one frame of 16 KiB with a chunk of `SLOW_CHUNK`.
#[tokio::test]
async fn the_input_before_ready_goes_in_frames_of_the_chunk_at_most() {
    let chunk = pod_session::SLOW_CHUNK;
    let (mut relay, mut local, _task) = start(OperatorLimits { chunk, ..limits() });
    let written: Vec<u8> = (0..4 * chunk).map(|n| (n % 251) as u8).collect();
    local.write_all(&written).await.unwrap();
    // The operator reads the input into its queue before the node is ready.
    tokio::time::sleep(Duration::from_millis(200)).await;
    relay.send(frame::OPCODE_TEXT, ready().as_bytes()).await;
    let (mut got, mut largest) = (Vec::new(), 0);
    while got.len() < written.len() {
        let f = relay.next(LIMIT).await.expect("the input");
        assert_eq!(f.opcode, frame::OPCODE_BINARY);
        largest = largest.max(f.payload.len());
        got.extend_from_slice(&f.payload);
    }
    assert_eq!(got, written, "in order");
    assert!(largest <= chunk, "a largest frame of {largest} bytes with a chunk of {chunk}");
}
