//! The chunk of a slow link (PodUtils/podssh#369, T-1694). A message of the
//! channel opens only once the whole of it came, so a key's echo at the
//! start of a large message waits for the rest of it. Over a stand-in link
//! of 1 Mbit/s, under a paused clock, the node's target writes an echo of
//! one byte and 63 KiB of bulk at once: with the default chunk of
//! `MAX_DATA` the echo comes after the whole message, 517 ms; with
//! `Channel::chunked(SLOW_CHUNK)`, after its first message of 8 KiB, 66 ms.
//! Each byte arrives in order either way.

use std::time::Duration;

use pod_e2e::{self as e2e, Channel, MAX_DATA};
use pod_identity::Identity;
use pod_session::SLOW_CHUNK;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::Instant;

const KIB: usize = 1 << 10;
/// The time of one byte on a link of 1 Mbit/s: a slice of 125 bytes is 1
/// ms, the step of the timer.
const BYTE_TIME: Duration = Duration::from_micros(8);
const SLICE: usize = 125;
/// The bulk behind the echo.
const BULK: usize = 63 * KIB;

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
    sshd.write_all(&written).await.unwrap();
    let start = Instant::now();
    let read = async {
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
