//! A link whose window is under 64 KiB (T-1452). A receiver acknowledges
//! each 64 KiB, or half the window of its road where that is less, the
//! heads of the records counted, else 200 ms after the first byte not
//! acknowledged. With a window of 32 KiB at both ends, 4 MiB go each way
//! with no wait of that delay, under a paused clock: a sender that waited
//! for the delay at each window would take 25 s. Records of one byte fill
//! the window with their heads, and still get their `ACK` before the delay.

use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::time::Instant;

use pod_session::pump::{self, ACK_DELAY, Watch};
use pod_session::{Carry, Decoder, Link};

const KIB: usize = 1 << 10;
const MIB: usize = 1 << 20;
const WINDOW: usize = 32 * KIB;
const PIPE: usize = 256 * KIB;

/// Write `len` bytes to `app` in writes of `piece` bytes, and read `back`
/// bytes from it, at once. The stream stays open: its end would end the
/// session.
async fn both_ways(app: &mut DuplexStream, len: usize, piece: usize, back: usize) {
    let (mut from, mut to) = tokio::io::split(app);
    let write = async {
        let bytes = vec![7u8; piece];
        let mut left = len;
        while left > 0 {
            let n = piece.min(left);
            to.write_all(&bytes[..n]).await.unwrap();
            // One read of the pump for each piece.
            tokio::task::yield_now().await;
            left -= n;
        }
    };
    let read = async {
        let mut buf = vec![0u8; 64 * KIB];
        let mut got = 0;
        while got < back {
            let n = from.read(&mut buf).await.unwrap();
            assert!(n > 0, "the session ended after {got} bytes");
            got += n;
        }
    };
    tokio::join!(write, read);
}

/// A client and a far end over one link, each with `window`; the client's
/// application writes `up` bytes in pieces of `piece`, the far end's
/// `down` bytes. The result is the time on the paused clock.
async fn carried(window: usize, up: usize, down: usize, piece: usize) -> Duration {
    let (client_leg, far_leg) = tokio::io::duplex(PIPE);
    let (mut client_app, mut client_test) = tokio::io::duplex(PIPE);
    let (mut far_app, mut far_test) = tokio::io::duplex(PIPE);
    let watch = Watch::default().within(Some(window));
    let far_watch = Watch::far_end().within(Some(window));
    let mut carry = Carry::new(Link::new(0, 0).with_replay(4 * MIB));
    let mut far_carry = Carry::new(Link::new(0, 0).with_replay(4 * MIB));
    let client = pump::run(&mut client_app, client_leg, Decoder::new(), &mut carry, &watch);
    let far = pump::run(&mut far_app, far_leg, Decoder::new(), &mut far_carry, &far_watch);
    let start = Instant::now();
    let tests = async {
        tokio::join!(both_ways(&mut client_test, up, piece, down), both_ways(&mut far_test, down, piece, up))
    };
    tokio::select! {
        ended = client => panic!("the client's link ended: {:?}", ended.end),
        ended = far => panic!("the far end's link ended: {:?}", ended.end),
        _ = tests => {}
    }
    start.elapsed()
}

#[tokio::test(start_paused = true)]
async fn a_window_of_32_kib_carries_4_mib_each_way_with_no_wait_of_the_delay() {
    let took = carried(WINDOW, 4 * MIB, 4 * MIB, 32 * KIB).await;
    assert!(took < ACK_DELAY, "4 MiB each way took {took:?} with a window of 32 KiB");
}

#[tokio::test(start_paused = true)]
async fn records_of_one_byte_get_their_ack_before_the_delay() {
    let took = carried(WINDOW, 16 * KIB, 0, 1).await;
    assert!(took < ACK_DELAY, "16 KiB in records of one byte took {took:?} with a window of 32 KiB");
}
