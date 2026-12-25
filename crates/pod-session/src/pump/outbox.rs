//! The link's one writer, and the records that wait for it.
//!
//! The reader and the heartbeat never write: they leave an `ACK`, a `PONG`
//! or a `PING` here, and the writer sends it before the next `DATA`. A
//! reader that waited for the writer, stalled on a full link, would stop
//! reading; the peer would then stall in the same way, and neither link
//! would move again. `DATA` comes from the application's side through a
//! channel that holds one batch, so that side waits while the link is full,
//! and holds nothing that the reader needs.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use tokio::io::{AsyncWrite, AsyncWriteExt};
use tokio::sync::{Notify, mpsc};
use tokio::time::Instant;

use super::super::hearing::Hearing;
use super::super::link::Link;
use super::super::record::Record;
use super::super::round_trip::{Timing, data_end};
use super::{Hold, Watch, lock};
use pod_ws::Body;

/// The last record that the pump asks the writer for, at a record boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Finish {
    /// `CLOSE`: the session ends at this side, and the peer learns it.
    Close,
    /// `RETIRE`: this link ends, and the session goes on over another.
    Retire,
}

/// How the writer stopped.
#[derive(Debug)]
pub(super) enum Written {
    /// The application ended its bytes, and `CLOSE` went out after the last
    /// of them, or after `END` once the peer's own came. The link
    /// stays open for the peer's answer.
    Closed,
    /// The pump's last record went out, and the write side is shut.
    Finished,
    /// A write failed: the link carries nothing more from this side.
    Failed(std::io::Error),
}

/// What waits for the writer, and when it last wrote.
pub(super) struct Outbox {
    /// When the writer last wrote a record.
    sent: Mutex<Instant>,
    /// When the heartbeat last asked for a `PING`.
    pinged: Mutex<Instant>,
    /// The bytes received are due for an `ACK`; the writer takes the offset
    /// when it writes it, so the newest goes out.
    ack: AtomicBool,
    /// The `PONG` that answers the last `PING`.
    pong: Mutex<Option<Record>>,
    /// The value of a `PING` to send; 0 is none.
    ping: AtomicU64,
    /// The values of the `PING`s asked for so far.
    pings: AtomicU64,
    /// The oldest `PING` that waits for its `PONG`: its value, and when the
    /// heartbeat asked for it.
    unanswered: Mutex<Option<(u64, Instant)>>,
    finish: Mutex<Option<Finish>>,
    /// Whether this side's `CLOSE` went out on this link.
    closed: AtomicBool,
    /// The peer's `END` came after this side's: `CLOSE` is due.
    close_due: AtomicBool,
    /// Wakes the writer for each of the above.
    wake: Notify,
    /// The questions of this link that are timed, for its round trip.
    timing: Mutex<Timing>,
}

impl Outbox {
    pub(super) fn new() -> Outbox {
        let now = Instant::now();
        Outbox {
            sent: Mutex::new(now),
            pinged: Mutex::new(now),
            ack: AtomicBool::new(false),
            pong: Mutex::new(None),
            ping: AtomicU64::new(0),
            pings: AtomicU64::new(0),
            unanswered: Mutex::new(None),
            finish: Mutex::new(None),
            closed: AtomicBool::new(false),
            close_due: AtomicBool::new(false),
            wake: Notify::new(),
            timing: Mutex::new(Timing::default()),
        }
    }

    /// The samples of the round trip that the far end's `record` gives,
    /// as it came now.
    pub(super) fn answered(&self, record: &Record) -> [Option<Duration>; 2] {
        lock(&self.timing).answered(record, Instant::now())
    }

    /// When the writer last wrote, or the heartbeat last asked for a `PING`:
    /// the start of the quiet that the next `PING` waits for.
    pub(super) fn quiet_since(&self) -> Instant {
        (*lock(&self.sent)).max(*lock(&self.pinged))
    }

    /// An `ACK` of each byte received, at the writer's next turn.
    pub(super) fn ack(&self) {
        self.ack.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// Whether an `ACK` waits for the writer.
    pub(super) fn acking(&self) -> bool {
        self.ack.load(Ordering::SeqCst)
    }

    /// A `PONG` to send; a newer one replaces one that still waits.
    pub(super) fn reply(&self, record: Record) {
        *lock(&self.pong) = Some(record);
        self.wake.notify_one();
    }

    /// A `PING`, with the next value.
    pub(super) fn ping(&self) {
        self.ask();
    }

    /// [`Outbox::ping`], and the value that its `PONG` has.
    pub(super) fn ask(&self) -> u64 {
        let value = self.pings.fetch_add(1, Ordering::SeqCst) + 1;
        self.ping.store(value, Ordering::SeqCst);
        let now = Instant::now();
        *lock(&self.pinged) = now;
        lock(&self.unanswered).get_or_insert((value, now));
        self.wake.notify_one();
        value
    }

    /// The far end's `PONG` of `value` came: it answers each `PING` up to it.
    pub(super) fn ponged(&self, value: u64) {
        let mut unanswered = lock(&self.unanswered);
        if unanswered.is_some_and(|(oldest, _)| value >= oldest) {
            *unanswered = None;
        }
    }

    /// When the heartbeat asked for the oldest `PING` that waits for its
    /// `PONG`; `None` while each is answered.
    pub(super) fn unanswered_since(&self) -> Option<Instant> {
        lock(&self.unanswered).map(|(_, asked)| asked)
    }

    /// Stop at the next record boundary, after `last`.
    pub(super) fn finish(&self, last: Finish) {
        *lock(&self.finish) = Some(last);
        self.wake.notify_one();
    }

    /// Whether this side's `CLOSE` went out on this link.
    pub(super) fn closed(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }

    /// The peer's `END` came after this side's own: `CLOSE` goes once this
    /// link's writer sent its `END`, never before bytes that a resume sends
    /// again on it.
    pub(super) fn close_after_end(&self) {
        self.close_due.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// The next small record that waits: a `PONG` first, as the peer's
    /// heartbeat waits for it, then an `ACK`, then a `PING`. A held link
    /// sends no `ACK`: the one that waits goes when the hold lifts.
    fn next(&self, state: &Mutex<Link>, hold: &Hold) -> Option<Record> {
        if let Some(pong) = lock(&self.pong).take() {
            return Some(pong);
        }
        if self.ack.load(Ordering::SeqCst) {
            let mut state = lock(state);
            // The hold is read under the lock: the reader starts it before
            // it takes the bytes of its read into the state, so no `ACK`
            // covers a byte read after the mark, and the far end sends one
            // window at most past it (PodUtils/podnet#756).
            if !hold.on() && self.ack.swap(false, Ordering::SeqCst) && state.ack_pending() {
                return Some(state.ack());
            }
        }
        match self.ping.swap(0, Ordering::SeqCst) {
            0 => None,
            value => Some(Record::Ping { value }),
        }
    }
}

/// Write one record's bytes, and note when, and how many.
async fn put<W: AsyncWrite + Unpin>(link: &mut W, bytes: &[u8], outbox: &Outbox, watch: &Watch) -> std::io::Result<()> {
    link.write_all(bytes).await?;
    *lock(&outbox.sent) = Instant::now();
    watch.count(bytes.len() as u64);
    Ok(())
}

fn bytes_of(record: &Record) -> Vec<u8> {
    // The records that the writer makes have small bodies, which always fit.
    record.to_bytes().unwrap_or_default()
}

/// This side's `CLOSE`, after its last bytes: the session ends at this side
/// once the peer answers it. It says why when the application failed.
async fn close<W: AsyncWrite + Unpin>(link: &mut W, outbox: &Outbox, watch: &Watch, state: &Mutex<Link>) -> Written {
    outbox.closed.store(true, Ordering::SeqCst);
    let record = Record::Close { reason: lock(state).close_reason() };
    match put(link, &bytes_of(&record), outbox, watch).await {
        Ok(()) => Written::Closed,
        Err(e) => Written::Failed(e),
    }
}

/// The writer: the pump's last record when it asks for one, else the small
/// records that wait, else the application's next `DATA`; at the end of the
/// application's bytes, `CLOSE`, or `END` where the session goes on for the
/// peer's bytes, and `CLOSE` once the peer's own `END` came. A
/// `PING`, and `DATA` that the peer acknowledges, are questions that the far
/// end answers at once, and their answers time the link's round trip. While
/// the hold of a move is on, no `DATA` and no `ACK` go: the `DATA` is in the
/// replay buffer, and the new link sends it again.
pub(super) async fn write<W>(
    link: &mut W,
    data: &mut mpsc::Receiver<Body>,
    outbox: &Outbox,
    state: &Mutex<Link>,
    watch: &Watch,
    hearing: &Hearing,
) -> Written
where
    W: AsyncWrite + Unpin,
{
    // This link's `END` went: no `DATA` follows it.
    let mut ended = false;
    loop {
        // Asked for before the checks, so that a record left between the
        // two wakes the writer.
        let woken = outbox.wake.notified();
        let last = lock(&outbox.finish).take();
        if let Some(last) = last {
            let record = match last {
                Finish::Close => Record::Close { reason: lock(state).close_reason() },
                Finish::Retire => Record::Retire,
            };
            if last == Finish::Close {
                outbox.closed.store(true, Ordering::SeqCst);
            }
            // After `CLOSE` this side is done with the link; after
            // `RETIRE` the pump decides who ends it (`Watch::ends_links`).
            let closes = last == Finish::Close;
            let written = async {
                put(link, &bytes_of(&record), outbox, watch).await?;
                if closes { link.shutdown().await } else { link.flush().await }
            };
            return match written.await {
                Ok(()) => Written::Finished,
                Err(e) => Written::Failed(e),
            };
        }
        if ended && outbox.close_due.load(Ordering::SeqCst) {
            return close(link, outbox, watch, state).await;
        }
        let held = watch.hold.on();
        if let Some(record) = outbox.next(state, &watch.hold) {
            if let Err(e) = put(link, &bytes_of(&record), outbox, watch).await {
                return Written::Failed(e);
            }
            if let Record::Ping { value } = record {
                hearing.asked();
                lock(&outbox.timing).pinged(value, Instant::now());
            }
            continue;
        }
        tokio::select! {
            biased;
            _ = woken => {}
            () = watch.hold.until(!held) => {}
            batch = data.recv(), if !ended && !held => match batch {
                Some(bytes) => {
                    if let Err(e) = put(link, &bytes, outbox, watch).await {
                        return Written::Failed(e);
                    }
                    if lock(state).acknowledges() {
                        hearing.asked();
                        if let Some(end) = data_end(&bytes) {
                            lock(&outbox.timing).sent(end, Instant::now());
                        }
                    }
                }
                // The application ended its bytes: `END` after the last, where
                // the session goes on for the peer's, else `CLOSE`.
                None => {
                    let end = lock(state).end();
                    let Some(end) = end else { return close(link, outbox, watch, state).await };
                    if let Err(e) = put(link, &bytes_of(&end), outbox, watch).await {
                        return Written::Failed(e);
                    }
                    ended = true;
                }
            },
        }
    }
}
