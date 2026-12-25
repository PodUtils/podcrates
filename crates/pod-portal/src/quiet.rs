//! The watch of a client while its target takes no bytes.
//!
//! The copy does not read the client then, so the idle bound of a read does
//! not run, and the kernel of a stopped client still acknowledges each ping.
//! This watch reads what the client sent into memory, with no frame taken. A
//! client with nothing more to read that sends nothing for the time of a dead
//! client, no pong either, is dead.
//!
//! It does not judge a client that it cannot read to the end: one whose Close
//! or end came, which owes no pong, and one that sent more than the memory
//! for these bytes holds.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_ws::{ReadAhead, RelaySession};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{Instant, sleep};

use crate::conn::READ;
use crate::stall::Held;

/// The most bytes that all the connections of a server keep this way: the
/// buffers of the kernel of one client and of this host, at the usual sizes
/// of Linux.
pub(crate) const MOST: usize = 12 << 20;

/// The pause before the next read of a client that just sent bytes: its
/// kernel can hold more of them.
const AGAIN: Duration = Duration::from_millis(100);

/// The free bytes of the memory for the clients that nobody reads.
pub(crate) struct Room(AtomicUsize);

impl Room {
    pub(crate) fn new(bytes: usize) -> Room {
        Room(AtomicUsize::new(bytes))
    }
}

/// The bytes of a [`Room`] that one connection holds, until its drop.
struct Share<'a> {
    room: &'a Room,
    bytes: usize,
}

impl Share<'_> {
    /// Hold `bytes` in place of what it held: false, and no change, when the
    /// room has not so many.
    fn hold(&mut self, bytes: usize) -> bool {
        let Room(free) = self.room;
        let more = bytes.saturating_sub(self.bytes);
        if free.try_update(Ordering::SeqCst, Ordering::SeqCst, |free| free.checked_sub(more)).is_err() {
            return false;
        }
        free.fetch_add(self.bytes.saturating_sub(bytes), Ordering::SeqCst);
        self.bytes = bytes;
        true
    }
}

impl Drop for Share<'_> {
    fn drop(&mut self) {
        self.hold(0);
    }
}

/// Until the client of `session` sent nothing for `dead` while its target
/// took no bytes. The caller sends the pings.
pub(crate) async fn dead<S>(session: &RelaySession<S>, held: &Held, dead: Duration, room: &Room)
where
    S: AsyncRead + AsyncWrite,
{
    let mut share = Share { room, bytes: 0 };
    // The last time that nothing of the client was left to read.
    let mut empty: Option<Instant> = None;
    let mut pause = dead / 8;
    loop {
        sleep(pause).await;
        pause = dead / 8;
        // What the copy took since the last look is free again.
        share.hold(session.ahead());
        if !held.waits() {
            empty = None;
            continue;
        }
        if empty.is_none() && session.last_heard().elapsed() < dead {
            continue;
        }
        let mut came = false;
        let end = loop {
            // With no room for one more read, the client is not judged.
            if !share.hold(session.ahead() + READ) {
                break ReadAhead::InUse;
            }
            match session.read_ahead(share.bytes).await {
                ReadAhead::Bytes(_) => came = true,
                end => break end,
            }
            tokio::task::yield_now().await;
        };
        share.hold(session.ahead());
        empty = match (end, empty) {
            (ReadAhead::Nothing, Some(since)) if !came => {
                if since.elapsed() >= dead && session.last_heard().elapsed() >= dead {
                    return;
                }
                Some(since)
            }
            (ReadAhead::Nothing, _) => Some(Instant::now()),
            _ => None,
        };
        if came {
            pause = AGAIN;
        }
    }
}

/// The words of the failure.
pub(crate) fn words(dead: Duration) -> String {
    format!("the client sent nothing for {} s while its target took no bytes", dead.as_secs())
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
