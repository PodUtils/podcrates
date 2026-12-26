//! `?taken=frame` at this role: the bytes of a client that the target's
//! socket took, counted once each write ended, and the texts that say the
//! count.
//!
//! This role reads a frame of the client only once the write of the one
//! before it ended, so TCP makes the client wait, and no queue has a bound to
//! pass. The window that it says is thus larger than the one of a relay with
//! a queue ([`asked::WINDOW`]): it is more than the buffers of the two TCP
//! connections hold, so that it never slows a fast upload.

use std::convert::Infallible;
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use pod_relay_core::ssh::asked::taken as asked;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::Notify;
use tokio::time::Instant;

/// The window that this role says.
pub(super) const WINDOW: u64 = 16 * 1024 * 1024;
/// A count this old is said again before the next step, where it moved
/// enough ([`asked::LEAST`]).
const OLD: Duration = Duration::from_millis(250);

/// The count of one session.
#[derive(Debug, Default)]
pub(super) struct Count {
    taken: AtomicU64,
    more: Notify,
}

impl Count {
    /// A count that starts with the bytes that went before the pump.
    pub(super) fn from(taken: u64) -> Count {
        Count { taken: AtomicU64::new(taken), more: Notify::new() }
    }

    /// Write `bytes` to the target, and count them once it took them all.
    pub(super) async fn write<W: AsyncWrite + Unpin>(&self, target: &mut W, bytes: &[u8]) -> io::Result<()> {
        target.write_all(bytes).await?;
        self.taken.fetch_add(bytes.len() as u64, Ordering::SeqCst);
        self.more.notify_one();
        Ok(())
    }

    /// The next count to say after `said`, which went out at `at`: a step
    /// more, or [`asked::LEAST`] more once `said` is old.
    async fn next(&self, said: u64, at: Instant) -> u64 {
        loop {
            let taken = self.taken.load(Ordering::SeqCst);
            let fresh = taken - said;
            if fresh >= asked::step(WINDOW) || (fresh >= asked::LEAST && at.elapsed() >= OLD) {
                return taken;
            }
            tokio::select! {
                () = self.more.notified() => {}
                () = tokio::time::sleep_until(at + OLD), if fresh >= asked::LEAST => {}
            }
        }
    }

    /// Say the count to the client of `session` as it grows. It is a task
    /// beside the way up: a client that reads nothing holds back the text,
    /// and not the bytes to the target.
    pub(super) async fn say<S: AsyncRead + AsyncWrite>(&self, session: &RelaySession<S>) -> Infallible {
        let (mut said, mut at) = (0, Instant::now());
        loop {
            let taken = self.next(said, at).await;
            if session.send_text(&asked::text(taken)).await.is_err() {
                // The other ways of the session say how it ended.
                return std::future::pending().await;
            }
            (said, at) = (taken, Instant::now());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncReadExt;

    /// The name of the header and the least window are one in both crates.
    #[test]
    fn the_client_reads_the_header_and_the_window_of_this_role() {
        assert_eq!(asked::HEADER, pod_ws::taken::HEADER);
        assert_eq!(pod_relay_core::contract::ssh::SESSION_HEADER, pod_ws::taken::SESSION_HEADER);
        const { assert!(asked::WINDOW >= pod_ws::taken::LEAST_WINDOW && WINDOW >= asked::WINDOW) };
        const { assert!(pod_ws::taken::LEAST_WINDOW == 2 * asked::LEAST) };
    }

    /// A target that takes a part of a frame and then stops: no byte of the
    /// frame counts until its write ended.
    #[tokio::test(start_paused = true)]
    async fn a_byte_counts_once_its_write_ended() {
        let count = Count::from(0);
        let (mut near, mut far) = tokio::io::duplex(64 * 1024);
        let bytes = vec![7u8; 200 * 1024];
        let write = count.write(&mut near, &bytes);
        tokio::pin!(write);
        assert!(tokio::time::timeout(Duration::from_secs(60), &mut write).await.is_err(), "the target is full");
        assert_eq!(count.taken.load(Ordering::SeqCst), 0, "a write that did not end counts nothing");
        let mut got = vec![0u8; bytes.len()];
        let (wrote, read) = tokio::join!(write, far.read_exact(&mut got));
        wrote.unwrap();
        read.unwrap();
        assert_eq!(count.taken.load(Ordering::SeqCst), bytes.len() as u64);
    }

    /// One count for each step, and an old one again only after 64 KiB: a
    /// session of keystrokes gets none.
    #[tokio::test(start_paused = true)]
    async fn a_count_comes_after_a_step_or_when_the_last_is_old_and_never_for_less() {
        let count = Count::from(0);
        let start = Instant::now();
        let mut sink = tokio::io::sink();
        let small = vec![0u8; asked::LEAST as usize - 1];
        count.write(&mut sink, &small).await.unwrap();
        let wait = Duration::from_secs(3600);
        assert!(tokio::time::timeout(wait, count.next(0, start)).await.is_err(), "less than 64 KiB says nothing");
        count.write(&mut sink, b"x").await.unwrap();
        let at = Instant::now();
        assert_eq!(count.next(0, at).await, asked::LEAST);
        assert!(at.elapsed() >= OLD, "not before the last count is old: {:?}", at.elapsed());
        let step = vec![0u8; asked::step(WINDOW) as usize];
        count.write(&mut sink, &step).await.unwrap();
        let at = Instant::now();
        assert_eq!(count.next(asked::LEAST, at).await, asked::LEAST + step.len() as u64);
        assert_eq!(at.elapsed(), Duration::ZERO, "a step waits for nothing");
    }
}
