//! The chunk of a node's frames on a slow link (PodUtils/podssh#369,
//! T-1694), offline: `serve` over a stand-in link of 1 Mbit/s each way,
//! against a scripted relay as in `reverse_fair.rs`, under a paused clock.
//! The relay takes a frame whole, so a key's echo at the start of a large
//! frame waits for the rest of it. The local side writes an echo of one
//! byte and 63 KiB of bulk at once: with the default chunk of
//! `CHUNK_BYTES` the frame of the echo comes after 517 ms; with
//! `Settings::chunk` of `SLOW_CHUNK`, after 66 ms, and no frame carries
//! more than 8 KiB. Each byte arrives in order either way.
#![cfg(feature = "pair")]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::reverse::framing::legs::CHUNK_BYTES;
use pod_relay::reverse::{Handler, Opening, SessionId, Settings, serve};
use pod_session::SLOW_CHUNK;
use pod_ws::frame::{self, Frame, Role};
use pod_ws::session::RelaySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::Notify;
use tokio::time::Instant;

const HELLO: &str = r#"{"type":"hello","version":1,"maxFrameBytes":65536,"maxSessions":64}"#;
const A: &str = "127def7af9734ef39930ae7be7c1e4ee";
const LIMIT: Duration = Duration::from_secs(20);
const KIB: usize = 1 << 10;
/// The time of one byte on a link of 1 Mbit/s: a slice of 125 bytes is 1
/// ms, the step of the timer.
const BYTE_TIME: Duration = Duration::from_micros(8);
const SLICE: usize = 125;
/// The bulk behind the echo.
const BULK: usize = 63 * KIB;

/// The test's end of each session's local side, by id.
type Ends = Arc<Mutex<HashMap<SessionId, DuplexStream>>>;

/// Each session's local side is a pipe, whose other end the test holds.
#[derive(Default)]
struct Local {
    ends: Ends,
}

impl Handler for Local {
    type Stream = DuplexStream;

    fn open(&self, id: SessionId) -> Opening<DuplexStream> {
        let ends = self.ends.clone();
        Box::pin(async move {
            let (node_end, test_end) = tokio::io::duplex(256 * KIB);
            ends.lock().unwrap().insert(id, test_end);
            Ok(node_end)
        })
    }
}

/// One way of the stand-in link: the bytes of `from` go to `to` a slice at a
/// time, each after its time on the link.
async fn slow(mut from: ReadHalf<DuplexStream>, mut to: WriteHalf<DuplexStream>) {
    let mut buf = vec![0u8; SLICE];
    while let Ok(n) = from.read(&mut buf).await {
        if n == 0 {
            return;
        }
        tokio::time::sleep(BYTE_TIME * n as u32).await;
        if to.write_all(&buf[..n]).await.is_err() {
            return;
        }
    }
}

/// The relay's side of the socket.
struct Relay {
    peer: DuplexStream,
    buf: Vec<u8>,
}

impl Relay {
    async fn text(&mut self, text: &str) {
        let frame = Frame { fin: true, opcode: frame::OPCODE_TEXT, payload: text.as_bytes().to_vec() };
        self.peer.write_all(&frame::encode(&frame, Role::Server, [0; 4])).await.unwrap();
    }

    /// The node's next frame other than a Ping.
    async fn next(&mut self) -> Frame {
        let read = tokio::time::timeout(LIMIT, async {
            loop {
                if let Some((f, used)) = frame::decode(&self.buf, Role::Client).expect("a valid node frame") {
                    self.buf.drain(..used);
                    if f.opcode != frame::OPCODE_PING {
                        return f;
                    }
                    continue;
                }
                let mut chunk = vec![0u8; 64 * KIB];
                let n = self.peer.read(&mut chunk).await.unwrap();
                assert!(n > 0, "the node closed the stream");
                self.buf.extend_from_slice(&chunk[..n]);
            }
        });
        read.await.expect("a node frame in time")
    }
}

/// The time from the local side's write of an echo and its bulk to the
/// node's frame of the echo at the relay, with `chunk`; and the largest
/// payload of a frame of the session.
async fn echo_behind_bulk(chunk: usize) -> (Duration, usize) {
    let (client, near) = tokio::io::duplex(256 * KIB);
    let (far, peer) = tokio::io::duplex(256 * KIB);
    let (near_r, near_w) = tokio::io::split(near);
    let (far_r, far_w) = tokio::io::split(far);
    tokio::spawn(slow(near_r, far_w));
    tokio::spawn(slow(far_r, near_w));
    let handler = Local::default();
    let ends = handler.ends.clone();
    let settings = Settings { ping_every: Duration::from_secs(60), pings_allowed: 3, chunk, ..Settings::default() };
    let stop = Arc::new(Notify::new());
    let stopper = stop.clone();
    tokio::spawn(async move {
        let session = RelaySession::new(client, Vec::new(), None, LIMIT);
        let mut stop = Box::pin(async move { stopper.notified().await });
        serve(session, Arc::new(handler), settings, &mut stop).await
    });
    let mut relay = Relay { peer, buf: Vec::new() };
    relay.text(HELLO).await;
    relay.text(&format!(r#"{{"type":"open","id":"{A}"}}"#)).await;
    let ready = relay.next().await;
    assert_eq!(ready.payload, format!(r#"{{"type":"ready","id":"{A}"}}"#).into_bytes());
    let id = SessionId::parse(A.as_bytes()).unwrap();
    let mut local = ends.lock().unwrap().remove(&id).expect("a local side");
    let mut written = vec![b'k'];
    written.extend((0..BULK).map(|n| n as u8));
    local.write_all(&written).await.unwrap();
    let start = Instant::now();
    let (mut took, mut got, mut largest) = (None, Vec::new(), 0);
    while got.len() < written.len() {
        let f = relay.next().await;
        assert_eq!(f.opcode, frame::OPCODE_BINARY, "a frame of the session");
        assert_eq!(&f.payload[..32], A.as_bytes());
        took.get_or_insert(start.elapsed());
        largest = largest.max(f.payload.len() - 32);
        got.extend_from_slice(&f.payload[32..]);
    }
    assert_eq!(got, written, "the echo, then each byte of the bulk, in order");
    stop.notify_one();
    (took.unwrap(), largest)
}

#[tokio::test(start_paused = true)]
async fn an_echo_waits_for_a_frame_of_8_kib_on_a_slow_link() {
    let (slow, slow_frame) = echo_behind_bulk(SLOW_CHUNK).await;
    let (default, default_frame) = echo_behind_bulk(CHUNK_BYTES).await;
    eprintln!("the echo: {slow:?} with frames of 8 KiB, {default:?} with frames of {CHUNK_BYTES} bytes");
    assert_eq!(slow_frame, SLOW_CHUNK, "no frame of more than 8 KiB");
    assert!(default_frame > SLOW_CHUNK, "a frame of {default_frame} bytes");
    assert!(slow <= Duration::from_millis(70), "the echo came after {slow:?} with frames of 8 KiB");
    assert!(default >= Duration::from_millis(500), "the echo came after {default:?} with frames of 64 KiB");
}
