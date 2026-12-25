//! Two pumps over a way of 10 Mbit/s with a queue that has no bound, and 40 ms
//! there and back, under a paused clock. The application writes with no end,
//! each piece with the time of its write, so each piece tells how long a small
//! message behind the copy takes. The far end is one of before: it has a fixed
//! window, and answers a `PING` as each far end does. Nothing names the
//! heartbeat, so each `PING` on the link is of the rule.

use std::time::Duration;

use pod_session::pump::{self, Watch};
use pod_session::replay::{PAIR_WINDOW, PAIR_WINDOW_MAX};
use pod_session::{Carry, Decoder, Link};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf};
use tokio::sync::mpsc;
use tokio::time::Instant;

/// The bits that the slow way carries in one microsecond.
const MBIT: u64 = 10;
/// The time from one end to the other.
const WAY: Duration = Duration::from_millis(20);
/// One write of the application, and the pipe to its session, which is small,
/// so that little waits before the session.
const PIECE: usize = 4 << 10;
const APP: usize = 8 << 10;
/// The pieces that count went out from here on, in this time.
const FROM: Duration = Duration::from_secs(3);
const COUNTED: Duration = Duration::from_secs(12);

/// One direction: each read goes on once the ones before it went, and it came
/// over the way. The way never waits with a read, so it holds each byte.
async fn way(mut from: ReadHalf<DuplexStream>, mut to: WriteHalf<DuplexStream>, mbit: Option<u64>) {
    let (sent, mut pieces) = mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let take = async move {
        let (mut buf, mut busy) = (vec![0u8; 64 << 10], Instant::now());
        while let Ok(n @ 1..) = from.read(&mut buf).await {
            let takes = mbit.map_or(0, |mbit| n as u64 * 8 / mbit);
            busy = busy.max(Instant::now()) + Duration::from_micros(takes);
            if sent.send((busy + WAY, buf[..n].to_vec())).is_err() {
                return;
            }
        }
    };
    let give = async move {
        while let Some((at, piece)) = pieces.recv().await {
            tokio::time::sleep_until(at).await;
            if to.write_all(&piece).await.is_err() {
                return;
            }
        }
    };
    tokio::join!(take, give);
}

/// The bytes a second that the far application got, and the delay of a piece
/// that 95 of 100 stay under, with the client's link as `near` says.
async fn copied(near: Watch) -> (u64, Duration) {
    let (near_leg, near_way) = tokio::io::duplex(64 << 10);
    let (far_leg, far_way) = tokio::io::duplex(64 << 10);
    let ((near_read, near_write), (far_read, far_write)) = (tokio::io::split(near_way), tokio::io::split(far_way));
    let (mut near_app, mut writer) = tokio::io::duplex(APP);
    let (mut far_app, mut reader) = tokio::io::duplex(64 << 10);
    let far = Watch::far_end().within(Some(PAIR_WINDOW));
    let mut near_carry = Carry::new(Link::new(0, 0).with_replay(PAIR_WINDOW_MAX));
    let mut far_carry = Carry::new(Link::new(0, 0).with_replay(PAIR_WINDOW_MAX));
    let start = Instant::now();
    let write = async {
        let mut piece = vec![0x5a_u8; PIECE];
        loop {
            piece[..8].copy_from_slice(&(start.elapsed().as_micros() as u64).to_be_bytes());
            if writer.write_all(&piece).await.is_err() {
                return;
            }
        }
    };
    let read = async {
        let (mut piece, mut bytes, mut delays) = (vec![0u8; PIECE], 0, Vec::new());
        loop {
            reader.read_exact(&mut piece).await.expect("the session gives the piece");
            let went = Duration::from_micros(u64::from_be_bytes(piece[..8].try_into().expect("8 bytes")));
            let now = start.elapsed();
            if (FROM..FROM + COUNTED).contains(&now) {
                bytes += PIECE as u64;
            }
            if went >= FROM + COUNTED {
                delays.sort_unstable();
                return (bytes / COUNTED.as_secs(), delays[delays.len() * 95 / 100]);
            }
            if went >= FROM {
                delays.push(now - went);
            }
        }
    };
    tokio::select! {
        ended = pump::run(&mut near_app, near_leg, Decoder::new(), &mut near_carry, &near) => panic!("{:?}", ended.end),
        ended = pump::run(&mut far_app, far_leg, Decoder::new(), &mut far_carry, &far) => panic!("{:?}", ended.end),
        () = way(near_read, far_write, Some(MBIT)) => panic!("the way there ended"),
        () = way(far_read, near_write, None) => panic!("the way back ended"),
        () = write => panic!("the session takes no byte more"),
        copied = read => copied,
    }
}

#[tokio::test(start_paused = true)]
async fn a_small_message_behind_a_copy_waits_a_short_queue_and_not_a_whole_window() {
    let most = Watch::default().within(Some(PAIR_WINDOW_MAX));
    let (rate, delay) = copied(most.paced(true)).await;
    assert!(rate > 1_100_000, "{rate} bytes a second on a way of 1250000");
    assert!(delay < Duration::from_millis(300), "{delay:?} behind the copy");
}

/// The same with the whole window in flight: what the rule repairs.
#[tokio::test(start_paused = true)]
async fn a_whole_window_before_a_slow_way_holds_a_small_message_for_seconds() {
    let (rate, delay) = copied(Watch::default().within(Some(PAIR_WINDOW_MAX))).await;
    assert!(rate > 1_100_000, "{rate} bytes a second on a way of 1250000");
    assert!(delay > Duration::from_secs(3), "{delay:?} behind the copy");
}
