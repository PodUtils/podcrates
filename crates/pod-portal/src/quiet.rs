//! The watch of a client that can be dead.
//!
//! While its target takes no bytes, the copy does not read the client, and the kernel of a stopped client still acknowledges each ping.
//! This watch reads what the client sent into memory, with no frame taken. A
//! client with nothing more to read that sends nothing for the time of a dead
//! client, no pong either, is dead.
//!
//! Each client is judged by itself. The memory for these bytes is one for all.
//! [`MOST`] of it is there for one client at a time ([`Room::turn`]): that one is
//! read to its end before the next one starts, so that some of them end and give
//! their share back, and not each one holds a part. The other clients share what
//! the host has to spare ([`MORE`]), so that all of them are read at one time
//! there. A look at a client needs no share: with no memory left, a client with
//! nothing more to read is still found.
//!
//! It does not judge a client that it cannot read to the end: one whose Close
//! or end came, which owes no pong, and one that has more to read than the
//! memory for these bytes holds.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use pod_ws::{ReadAhead, RelaySession};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::{Instant, sleep_until};

use crate::conn::READ;
use crate::stall::Held;

/// The bytes that the connections of a server keep this way on each host: the
/// buffers of the kernel of one client and of this host, at the usual sizes
/// of Linux.
pub(crate) const MOST: usize = 12 << 20;

/// The most bytes that they keep past [`MOST`], for the buffers of 32 clients.
const MORE: usize = 32 * MOST;

/// The part of the free memory of the host that they can have past [`MOST`]: a
/// quarter.
const PART: u64 = 4;

/// The most bytes of one client past the turn: larger buffers of the kernel.
const EACH: usize = 4 * MOST;

/// How long the free memory of the host is remembered.
const KNOWN: Duration = Duration::from_secs(1);

/// The pause before the next read of a client that just sent bytes: its
/// kernel can hold more of them.
const AGAIN: Duration = Duration::from_millis(100);

/// The most bytes of one look at a client with no share for it: some pongs.
const LOOK: usize = 64;

/// The most bytes that the looks at one client keep past its share.
const LOOKS: usize = 64 << 10;

/// The longest time of one turn: a client that sends some bytes all the time
/// has no end.
const TURN: Duration = Duration::from_secs(2);

/// A look that comes later than this found a program that stood still.
const STILL: Duration = Duration::from_secs(1);

/// The memory for the clients that nobody reads.
pub(crate) struct Room {
    size: usize,
    free: AtomicUsize,
    /// A client is being read to its end.
    taken: AtomicBool,
    /// The free memory of the host, and when it was read.
    host: Mutex<Option<(Instant, u64)>>,
}

/// The free memory of this host for this process.
fn host_left() -> u64 {
    #[cfg(target_os = "linux")]
    return pod_hostprobe::memory::left().unwrap_or(0);
    #[cfg(not(target_os = "linux"))]
    0
}

/// The turn of one client to take a share, until its drop.
struct Turn<'a>(&'a Room, Instant);

impl Room {
    pub(crate) fn new(bytes: usize) -> Room {
        Room { size: bytes, free: AtomicUsize::new(bytes), taken: AtomicBool::new(false), host: Mutex::default() }
    }

    /// The room of a server: [`MOST`], and more where the host has it.
    pub(crate) fn of_host() -> Room {
        Room::new(MOST + MORE)
    }

    /// Whether the host has `more` bytes to spare. The first [`MOST`] bytes are
    /// there in each case.
    fn spares(&self, more: usize, left: impl Fn() -> u64) -> bool {
        let used = self.size.saturating_sub(self.free.load(Ordering::SeqCst));
        let past = (used + more).saturating_sub(MOST) as u64;
        if past == 0 {
            return true;
        }
        let mut host = self.host.lock().unwrap_or_else(PoisonError::into_inner);
        let known = host.filter(|(at, _)| at.elapsed() < KNOWN);
        // What the clients have already is not free any more.
        let (_, spare) = *host.insert(known.unwrap_or_else(|| (Instant::now(), left() + used as u64)));
        past <= spare / PART
    }

    /// The turn, when no other client has it.
    fn turn(&self) -> Option<Turn<'_>> {
        (!self.taken.swap(true, Ordering::SeqCst)).then(|| Turn(self, Instant::now()))
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.0.taken.store(false, Ordering::SeqCst);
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
        self.hold_past(bytes, 0)
    }

    /// [`Share::hold`] of a client that leaves `rest` bytes for others.
    fn hold_past(&mut self, bytes: usize, rest: usize) -> bool {
        let free = &self.room.free;
        let more = bytes.saturating_sub(self.bytes);
        let taken = |free: usize| free.checked_sub(more).filter(|left| *left >= rest);
        if more > 0 && free.try_update(Ordering::SeqCst, Ordering::SeqCst, taken).is_err() {
            return false;
        }
        free.fetch_add(self.bytes.saturating_sub(bytes), Ordering::SeqCst);
        self.bytes = bytes;
        true
    }

    /// Hold `bytes` to read a client: all that is free with the turn, else what
    /// the host has to spare past the part of the turn.
    fn hold_to_read(&mut self, bytes: usize, turn: bool) -> bool {
        let more = bytes.saturating_sub(self.bytes);
        if !turn && bytes > EACH || !self.room.spares(more, host_left) {
            return false;
        }
        self.hold_past(bytes, if turn { 0 } else { MOST.min(self.room.size) })
    }
}

impl Drop for Share<'_> {
    fn drop(&mut self) {
        self.hold(0);
    }
}

/// Until the client of `session` is dead: it sent nothing for `dead`, no pong
/// either. The caller sends the pings, and the session has no idle bound of its
/// own. True when the target took no bytes in that time.
///
/// The time of a client starts again when this program itself stood still, as
/// on a machine that was paused: the client could not be heard. It starts at the
/// end of a wait for the target too, as nobody read the client before.
///
/// The reads start when the client was silent for a quarter of `dead`: its first
/// pong comes behind the bytes that wait, and the time counts from the last byte.
pub(crate) async fn dead<S>(session: &RelaySession<S>, held: &Held, dead: Duration, room: &Room) -> bool
where
    S: AsyncRead + AsyncWrite,
{
    let every = dead / 8;
    let mut share = Share { room, bytes: 0 };
    let mut turn: Option<Turn<'_>> = None;
    // Whether this watch reads the client, and the last time that nothing of
    // the client was left to read.
    let (mut reads, mut empty): (bool, Option<Instant>) = (false, None);
    // The end of the last wait for the target, and of the last time that this
    // program stood still.
    let (mut read_since, mut awake) = (Instant::now(), Instant::now());
    let mut waited = held.waited();
    let mut pause = every;
    loop {
        let due = Instant::now() + pause;
        sleep_until(due).await;
        let now = Instant::now();
        if now.duration_since(due) > every.max(STILL) {
            awake = now;
            empty = empty.map(|_| now);
        }
        pause = every;
        // What the copy took since the last look is free again.
        share.hold(session.ahead());
        if held.waits() || held.waited() != waited {
            (waited, read_since) = (held.waited(), now);
        }
        let heard = session.last_heard().max(awake);
        if !held.waits() {
            (turn, empty, reads) = (None, None, false);
            let over = heard.max(read_since) + dead;
            if over <= now {
                return false;
            }
            pause = every.min(over - now);
            continue;
        }
        reads |= heard + dead / 4 <= now;
        if !reads {
            continue;
        }
        // A turn that is over goes to another client first.
        turn = match turn {
            Some(turn) => Some(turn).filter(|turn| turn.1.elapsed() < TURN),
            None => room.turn(),
        };
        let (mut came, mut looked) = (false, 0);
        let end = loop {
            let kept = session.ahead();
            let (most, look) = if share.hold_to_read(kept + READ, turn.is_some()) {
                (share.bytes, false)
            } else if looked < LOOK && kept < share.bytes + LOOKS {
                (kept + LOOK - looked, true)
            } else {
                break ReadAhead::Full;
            };
            match session.read_ahead(most).await {
                ReadAhead::Bytes(bytes) => {
                    came = true;
                    looked += if look { bytes } else { 0 };
                }
                end => break end,
            }
            tokio::task::yield_now().await;
        };
        share.hold(session.ahead());
        empty = match (end, empty) {
            (ReadAhead::Nothing, Some(since)) if !came => {
                if since.elapsed() >= dead && session.last_heard().elapsed() >= dead {
                    return true;
                }
                Some(since)
            }
            (ReadAhead::Nothing, _) => Some(Instant::now()),
            _ => None,
        };
        if end == ReadAhead::Nothing && came {
            pause = AGAIN;
        } else if end == ReadAhead::Full && turn.is_none() {
            // Another client is read to its end first.
            pause = AGAIN;
        } else {
            // Read to its end, or the room is full: the next one can start.
            turn = None;
        }
    }
}

/// The words of the failure; `stalled` is what [`dead`] gave.
pub(crate) fn words(dead: Duration, stalled: bool) -> String {
    let more = if stalled { " while its target took no bytes" } else { "" };
    format!("the client sent nothing for {} s{more}", dead.as_secs())
}

#[cfg(test)]
#[path = "quiet_tests.rs"]
mod tests;
