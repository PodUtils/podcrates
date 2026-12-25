//! A copy whose pieces have the time of their write, so that each one tells
//! how long a small message behind the copy takes.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// One write of the copy.
const PIECE: usize = 4 << 10;
const SECOND: u64 = 1_000_000;

/// The time of the host's clock in microseconds, which each process reads
/// alike.
fn clock() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_micros() as u64)
}

/// When each piece went, and how long it took, in microseconds.
pub type Delays = Arc<Mutex<Vec<(u64, u64)>>>;

/// The delay in ms that 50 and 95 of 100 pieces stay under: of all until now,
/// and of those that went a second or more after the first one.
pub fn shown(delays: &Delays) -> String {
    let pieces = delays.lock().unwrap();
    let start = pieces.first().map_or(0, |(went, _)| *went);
    let from = |from: u64| {
        let mut took: Vec<u64> = pieces.iter().filter(|(went, _)| *went >= from).map(|(_, took)| *took).collect();
        took.sort_unstable();
        let part = |of: usize| took.get(took.len() * of / 100).map_or("-".to_string(), |us| (us / 1000).to_string());
        format!("{} / {}", part(50), part(95))
    };
    format!("{} | {}", from(0), from(start + SECOND))
}

/// Pieces into `to` until it ends, each with the time of its write.
pub async fn pour(mut to: impl AsyncWrite + Unpin) {
    let mut piece = vec![0x5a_u8; PIECE];
    loop {
        piece[..8].copy_from_slice(&clock().to_be_bytes());
        if to.write_all(&piece).await.is_err() {
            return;
        }
    }
}

/// Each piece of [`pour`] until the end, counted, with its delay.
pub async fn drain(mut from: impl AsyncRead + Unpin, counted: Arc<AtomicU64>, delays: Delays) {
    let mut piece = vec![0u8; PIECE];
    while from.read_exact(&mut piece).await.is_ok() {
        let went = u64::from_be_bytes(piece[..8].try_into().expect("8 bytes"));
        delays.lock().unwrap().push((went, clock().saturating_sub(went)));
        counted.fetch_add(PIECE as u64, Ordering::Relaxed);
    }
}
