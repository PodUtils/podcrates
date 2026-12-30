//! The chunk of a slow link (PodUtils/podssh#369, T-1694). A message of the
//! channel opens only once the whole of it came, so a key's echo at the
//! start of a large message waits for the rest of it. Over a stand-in link
//! of 1 Mbit/s, under a paused clock, the node's target writes an echo of
//! one byte and 63 KiB of bulk at once: with the default chunk of
//! `MAX_DATA` the echo comes after the whole message, 517 ms; with
//! `Channel::chunked(SLOW_CHUNK)`, after its first message of 8 KiB, 66 ms.
//! Each byte arrives in order either way.
//!
//! A consumer holds no `Channel` of a node or of an operator: `Node::chunk`
//! and `ends::Operator::chunked` set the chunk of each end, and the node's
//! chunk holds after a handover (PodUtils/podssh#388, T-2180).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Event, Events};
use pod_e2e::ends::{self, Node, Operator};
use pod_e2e::hold::{self, ChannelState};
use pod_e2e::{self as e2e, Channel, MAGIC, MAX_DATA, TAG};
use pod_identity::Identity;
use pod_session::{SLOW_CHUNK, SessionId};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::Instant;

const KIB: usize = 1 << 10;
/// The time of one byte on a link of 1 Mbit/s: a slice of 125 bytes is 1
/// ms, the step of the timer.
const BYTE_TIME: Duration = Duration::from_micros(8);
const SLICE: usize = 125;
/// The bulk behind the echo.
const BULK: usize = 63 * KIB;
/// The bytes before the measure: a read after a rest is of 4 KiB at most, and
/// the reads of a stream that goes on are of the chunk.
const WARM: usize = 8 * KIB;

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

/// The two channels of one handshake over a link of 1 Mbit/s each way: the
/// operator's, then the node's.
async fn slow_pair() -> (Channel<DuplexStream>, Channel<DuplexStream>) {
    let (a, near) = tokio::io::duplex(256 * KIB);
    let (far, b) = tokio::io::duplex(256 * KIB);
    let (near_r, near_w) = tokio::io::split(near);
    let (far_r, far_w) = tokio::io::split(far);
    tokio::spawn(slow(near_r, far_w));
    tokio::spawn(slow(far_r, near_w));
    let operator = tokio::spawn(async move {
        let me = Identity::from_seed(&[1; 32]);
        e2e::initiate(a, &me).await?.accept(None).await
    });
    let node = Identity::from_seed(&[2; 32]);
    let node = e2e::respond(b, &node).await.unwrap().admit().await.unwrap();
    (operator.await.unwrap().unwrap(), node)
}

/// The time from the target's write of an echo and its bulk to the echo at
/// the operator's application, with `chunk` at both ends.
async fn echo_behind_bulk(chunk: usize) -> Duration {
    let (operator, node) = slow_pair().await;
    let (operator, node) = (operator.chunked(chunk), node.chunked(chunk));
    let (app, mut user) = tokio::io::duplex(256 * KIB);
    let (target, mut sshd) = tokio::io::duplex(256 * KIB);
    let mut written = vec![b'k'];
    written.extend((0..BULK).map(|n| n as u8));
    let read = async {
        sshd.write_all(&[0; WARM]).await.unwrap();
        user.read_exact(&mut [0; WARM]).await.unwrap();
        let start = Instant::now();
        sshd.write_all(&written).await.unwrap();
        let mut echo = [0u8; 1];
        user.read_exact(&mut echo).await.unwrap();
        let took = start.elapsed();
        assert_eq!(echo[0], b'k', "the echo first");
        let mut rest = vec![0u8; BULK];
        user.read_exact(&mut rest).await.unwrap();
        assert_eq!(rest, written[1..], "each byte of the bulk, in order");
        took
    };
    tokio::select! {
        carried = operator.carry(app) => panic!("the operator's carry ended: {:?}", carried.err()),
        carried = node.carry(target) => panic!("the node's carry ended: {:?}", carried.err()),
        took = read => took,
    }
}

#[tokio::test(start_paused = true)]
async fn an_echo_waits_for_a_message_of_8_kib_on_a_slow_link() {
    let slow = echo_behind_bulk(SLOW_CHUNK).await;
    let default = echo_behind_bulk(MAX_DATA).await;
    eprintln!("the echo: {slow:?} with messages of 8 KiB, {default:?} with messages of {MAX_DATA} bytes");
    assert!(slow <= Duration::from_millis(70), "the echo came after {slow:?} with messages of 8 KiB");
    assert!(default >= Duration::from_millis(500), "the echo came after {default:?} with messages of 64 KiB");
}

/// The most bytes of one Noise message that carries `chunk` bytes of the
/// application: the type of the message, the bytes and the tag.
fn message_of(chunk: usize) -> usize {
    chunk + 1 + TAG
}

/// The length of each Noise message in `stream`, the bytes of one way of
/// the channel: after the magic when it has one, frames of a 2-byte length.
fn messages(stream: &[u8], magic: bool) -> Vec<usize> {
    let mut at = if magic { MAGIC.len() } else { 0 };
    let mut lengths = Vec::new();
    while at + 2 <= stream.len() {
        let n = u16::from_be_bytes([stream[at], stream[at + 1]]) as usize;
        lengths.push(n);
        at += 2 + n;
    }
    lengths
}

/// Each byte that goes from `from` to `to`, kept as it passes.
fn tap(
    from: impl tokio::io::AsyncRead + Unpin + Send + 'static,
    to: impl tokio::io::AsyncWrite + Unpin + Send + 'static,
) -> Arc<Mutex<Vec<u8>>> {
    let kept = Arc::new(Mutex::new(Vec::new()));
    let keep = kept.clone();
    let (mut from, mut to) = (from, to);
    tokio::spawn(async move {
        let mut buf = vec![0u8; 16 * KIB];
        while let Ok(n) = from.read(&mut buf).await {
            if n == 0 || to.write_all(&buf[..n]).await.is_err() {
                return;
            }
            keep.lock().unwrap().extend_from_slice(&buf[..n]);
        }
    });
    kept
}

fn bulk(seed: u8) -> Vec<u8> {
    (0..BULK).map(|n| (n as u8).wrapping_add(seed)).collect()
}

fn node_of(chunk: usize) -> Node {
    let events: Arc<dyn Events> = Arc::new(|_: Event| {});
    Node { chunk, ..Node::open_to_all(Arc::new(Identity::from_seed(&[2; 32])), events) }
}

/// The longest Noise message of the node's way, then of the operator's,
/// once 63 KiB went each way through a node with `node_chunk` and an
/// operator with `operator_chunk`.
async fn longest(node_chunk: usize, operator_chunk: usize) -> (usize, usize) {
    let (far, link) = tokio::io::duplex(256 * KIB);
    let (target, sshd) = tokio::io::duplex(256 * KIB);
    let node = node_of(node_chunk);
    let served = tokio::spawn(async move {
        ends::serve_node(link, &node, move || std::future::ready(Ok::<_, String>(target))).await;
    });
    let (app, user) = tokio::io::duplex(256 * KIB);
    let end = Operator::new(Arc::new(Identity::from_seed(&[1; 32]))).chunked(operator_chunk);
    let (stream, session) = end.bound(app, |_| Ok(()), |_, _| std::future::ready(None), |_| {});
    let (stream_r, stream_w) = tokio::io::split(stream);
    let (far_r, far_w) = tokio::io::split(far);
    let to_node = tap(stream_r, far_w);
    let to_operator = tap(far_r, stream_w);
    let session = tokio::spawn(session);
    let (up, down) = (bulk(1), bulk(2));
    let ((mut user_r, mut user_w), (mut sshd_r, mut sshd_w)) = (tokio::io::split(user), tokio::io::split(sshd));
    let carried = async {
        let ((), (), (), ()) = tokio::join!(
            async { user_w.write_all(&up).await.unwrap() },
            async { sshd_w.write_all(&down).await.unwrap() },
            async {
                let mut got = vec![0u8; BULK];
                sshd_r.read_exact(&mut got).await.unwrap();
                assert_eq!(got, up, "the operator's bytes at the target, in order");
            },
            async {
                let mut got = vec![0u8; BULK];
                user_r.read_exact(&mut got).await.unwrap();
                assert_eq!(got, down, "the target's bytes at the operator, in order");
            },
        );
    };
    tokio::time::timeout(Duration::from_secs(30), carried).await.expect("the bytes of both ways came");
    served.abort();
    session.abort();
    let node_way = messages(&to_operator.lock().unwrap(), true).into_iter().max().unwrap();
    let operator_way = messages(&to_node.lock().unwrap(), true).into_iter().max().unwrap();
    (node_way, operator_way)
}

#[tokio::test]
async fn the_node_and_the_operator_each_seal_messages_of_their_own_chunk() {
    let (node_way, operator_way) = longest(SLOW_CHUNK, MAX_DATA).await;
    assert!(node_way <= message_of(SLOW_CHUNK), "the node sealed a message of {node_way} bytes");
    assert!(operator_way > message_of(SLOW_CHUNK), "the operator took the node's chunk: {operator_way} bytes");
    let (node_way, operator_way) = longest(MAX_DATA, SLOW_CHUNK).await;
    assert!(operator_way <= message_of(SLOW_CHUNK), "the operator sealed a message of {operator_way} bytes");
    assert!(node_way > message_of(SLOW_CHUNK), "the node took the operator's chunk: {node_way} bytes");
}

/// The node of the next binary carries the channel on with its own chunk:
/// a channel that a handover gave does not take the default again.
#[tokio::test]
async fn a_handover_keeps_the_chunk_of_the_node() {
    let state = ChannelState {
        keys: zeroize::Zeroizing::new([5u8; 64]),
        sent: 3,
        received: 2,
        out_ended: false,
        in_ended: false,
        unread: Vec::new(),
        to_layer: Vec::new(),
        peer: [8u8; 32],
        net: false,
        lease: None,
        stay: hold::Stay::UntilChange,
    };
    let (target, mut sshd) = tokio::io::duplex(256 * KIB);
    let node = node_of(SLOW_CHUNK);
    let mut layer = hold::resume(SessionId([7; 16]), &state.encode(), target, &node).unwrap();
    sshd.write_all(&bulk(3)).await.unwrap();
    let mut stream = Vec::new();
    let mut buf = vec![0u8; 16 * KIB];
    let carried = async {
        // Each byte of the bulk, sealed, and the frames of its messages.
        while messages(&stream, false).iter().map(|n| n - 1 - TAG).sum::<usize>() < BULK {
            let n = layer.read(&mut buf).await.unwrap();
            assert!(n > 0, "the channel ended");
            stream.extend_from_slice(&buf[..n]);
        }
    };
    tokio::time::timeout(Duration::from_secs(30), carried).await.expect("the bulk came");
    let longest = messages(&stream, false).into_iter().max().unwrap();
    assert!(longest <= message_of(SLOW_CHUNK), "after a handover, a message of {longest} bytes");
}
