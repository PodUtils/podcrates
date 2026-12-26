//! The chunk of a slow link (PodUtils/podssh#369, T-1694). A record reaches
//! the far end's application whole, so a key's echo at the start of a large
//! record waits for the rest of it. Over a stand-in link of 1 Mbit/s, under
//! a paused clock, the far end's application writes an echo of one byte
//! and 31 KiB of bulk at once: with the default chunk of 32 KiB the echo
//! comes after the whole record of 31 KiB, 255 ms; with `SLOW_CHUNK` (8
//! KiB), after the first record of 8 KiB, 66 ms. Each byte arrives in order
//! either way.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::time::Instant;

use pod_session::pump::{self, CHUNK, Watch};
use pod_session::{Carry, Decoder, Link, SLOW_CHUNK};

const KIB: usize = 1 << 10;
/// The time of one byte on a link of 1 Mbit/s.
const BYTE_TIME: Duration = Duration::from_micros(8);
/// The bulk behind the echo.
const BULK: usize = 31 * KIB;
/// The bytes before the measure: a read after a rest is of 4 KiB at most, and
/// the reads of a stream that goes on are of the chunk.
const WARM: usize = 8 * KIB;

/// One way of the stand-in link: the bytes of `from` go to `to` a slice at a
/// time, each after its time on the link. A slice of 125 bytes is 1 ms, the
/// step of the timer.
async fn slow(mut from: ReadHalf<DuplexStream>, mut to: WriteHalf<DuplexStream>) {
    let mut buf = vec![0u8; 125];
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

/// A link of 1 Mbit/s each way between the client's leg and the far end's.
fn slow_link() -> (DuplexStream, DuplexStream) {
    let (client, near) = tokio::io::duplex(256 * KIB);
    let (far_side, far) = tokio::io::duplex(256 * KIB);
    let (near_r, near_w) = tokio::io::split(near);
    let (far_r, far_w) = tokio::io::split(far_side);
    tokio::spawn(slow(near_r, far_w));
    tokio::spawn(slow(far_r, near_w));
    (client, far)
}

/// The time from the far end's write of an echo and its bulk to the echo at
/// the client, with `chunk` at both ends; and whether each byte came.
async fn echo_behind_bulk(chunk: usize) -> Duration {
    let (client_leg, far_leg) = slow_link();
    let (mut client_app, mut client_test) = tokio::io::duplex(256 * KIB);
    let (mut far_app, mut far_test) = tokio::io::duplex(256 * KIB);
    let watch = Watch::default().chunked(chunk);
    let far_watch = Watch::far_end().chunked(chunk);
    let mut carry = Carry::new(Link::new(0, 0).with_replay(1 << 20));
    let mut far_carry = Carry::new(Link::new(0, 0).with_replay(1 << 20));
    let mut written = vec![b'k'];
    written.extend((0..BULK).map(|n| n as u8));
    let client = pump::run(&mut client_app, client_leg, Decoder::new(), &mut carry, &watch);
    let far = pump::run(&mut far_app, far_leg, Decoder::new(), &mut far_carry, &far_watch);
    let read = async {
        far_test.write_all(&[0; WARM]).await.unwrap();
        client_test.read_exact(&mut [0; WARM]).await.unwrap();
        let start = Instant::now();
        far_test.write_all(&written).await.unwrap();
        let mut echo = [0u8; 1];
        client_test.read_exact(&mut echo).await.unwrap();
        let took = start.elapsed();
        assert_eq!(echo[0], b'k', "the echo first");
        let mut rest = vec![0u8; BULK];
        client_test.read_exact(&mut rest).await.unwrap();
        assert_eq!(rest, written[1..], "each byte of the bulk, in order");
        took
    };
    tokio::select! {
        ended = client => panic!("the client's link ended: {:?}", ended.end),
        ended = far => panic!("the far end's link ended: {:?}", ended.end),
        took = read => took,
    }
}

#[tokio::test(start_paused = true)]
async fn an_echo_waits_for_a_record_of_8_kib_on_a_slow_link() {
    let slow = echo_behind_bulk(SLOW_CHUNK).await;
    let default = echo_behind_bulk(CHUNK).await;
    eprintln!("the echo: {slow:?} with records of 8 KiB, {default:?} with records of 32 KiB");
    assert!(slow <= Duration::from_millis(70), "the echo came after {slow:?} with records of 8 KiB");
    assert!(default >= Duration::from_millis(250), "the echo came after {default:?} with records of 32 KiB");
}
