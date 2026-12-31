//! The bytes in flight of one link, as its path takes them.
//!
//! A window that a relay allows can be far more than a path needs. The rest
//! waits before the slowest part of the path, and each later byte of the stream
//! waits behind it: 6 MiB are 5 s at 10 Mbit/s. So the sender keeps about what
//! the path delivers in one round trip, and a short queue, so that the path
//! always has work.
//!
//! The rule is of the sender alone. It asks with a `PING`, one at a time and
//! only while bytes are in flight. The far end reads the link in order and
//! answers at once, and the `PONG` has its received offset. So one answer gives
//! the round trip, with each queue before it, and the bytes delivered in it.
//!
//! * The window is `rate * (base + room) + lump`. `rate` is the larger one of
//!   the last two rounds. `base` is the smallest round trip. `room` is the
//!   queue that the rule allows: half of `base`, from [`ROOM_LEAST`] to
//!   [`ROOM_MOST`]. `lump` is what a far end can hold back: [`ACK_EVERY`]
//!   bytes, or those of [`ACK_DELAY`].
//! * It starts at [`START`], and stays there until a full window came back with
//!   no queue: before a slow path that window is a queue of its own. Then it
//!   doubles, and grows by each byte that is acknowledged, so it doubles in each
//!   round trip. An answer that is late ends that. After it, the window doubles
//!   for a round that filled it with no queue.
//! * It is never above the window of the road, and never below [`FLOOR`]. A
//!   late answer, or none, makes it smaller at most.
//! * The base is of use only while a round trip near it comes now and then.
//!   With none for [`CHECK_EVERY`], or with a queue that stays in
//!   [`SLOW_ROUNDS`] rounds, the sender lets the queue run empty for one round
//!   and measures. Only two such measures in a row make the base larger: one
//!   can hold the queue of another stream.
//! * A link that carried nothing for [`FORGET`] measures from the start, as
//!   each new link does. A link that takes the place of another one over the
//!   same relay goes on from there ([`Pace::moved`]).
//!
//! Sans-IO: the caller gives the time and the offsets. Each step is an event of
//! `tracing` at the level `TRACE` with the target [`TRACE`].

use std::time::Duration;

// tokio's clock, which a test can pause.
use tokio::time::Instant;

use super::link::ACK_EVERY;
use super::pump::ACK_DELAY;
use super::replay::PAIR_WINDOW;

/// The first window of a link: what each relay of the pair's road holds.
pub const START: usize = PAIR_WINDOW;
/// The smallest window, where the road allows as much.
pub const FLOOR: usize = 64 << 10;
/// The smallest window of the round that measures an empty path.
const DRAIN_FLOOR: usize = 16 << 10;
/// The bounds of the queue that the rule allows, as time.
pub const ROOM_LEAST: Duration = Duration::from_millis(40);
pub const ROOM_MOST: Duration = Duration::from_millis(75);
/// How long the base holds with no round trip near it.
pub const CHECK_EVERY: Duration = Duration::from_secs(5);
/// How soon a second measure follows one that found a longer round trip.
const CHECK_AGAIN: Duration = Duration::from_secs(1);
/// The rounds with a queue over twice the room after which the base is
/// measured at once.
pub const SLOW_ROUNDS: u32 = 4;
/// The least time between two questions, for a path with a short round trip.
const ASK_EVERY: Duration = Duration::from_millis(25);
/// After as long with no byte either way, or with no answer, the measure
/// starts again.
pub const FORGET: Duration = Duration::from_secs(10);

/// The target of the event of each step.
pub const TRACE: &str = "pod_session::pace";

/// One `PING` that waits for its `PONG`.
#[derive(Debug, Clone, Copy)]
struct Question {
    at: Instant,
    /// The offset after the last byte sent before it.
    sent: u64,
    /// The offset that the far end had acknowledged then.
    acked: u64,
    /// The window then.
    window: usize,
}

/// Where the measure of an empty path stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drain {
    /// None goes on.
    Off,
    /// The next answer shows that each byte of the queue arrived.
    Empties,
    /// The next answer is the round trip of the path with no queue.
    Measures,
}

/// Where the growth of the start stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Start {
    /// No full window came back yet: nothing grows.
    Waits,
    /// One came back with no queue: the window grows with the acknowledged
    /// bytes.
    Grows,
    /// A queue showed.
    Over,
}

/// The window of one link of a session, by what its path delivers.
#[derive(Debug)]
pub struct Pace {
    most: usize,
    window: usize,
    start: Start,
    base: Option<Duration>,
    /// When the base is measured again; `None`: at the next answer.
    check_at: Option<Instant>,
    /// The longer round trip of the last measure, which a second one confirms.
    longer: Option<Duration>,
    /// The rounds in a row whose queue was over twice the room.
    slow: u32,
    /// The bytes a second of the last round.
    rate: u64,
    drain: Drain,
    /// The window while the queue runs empty.
    drained: usize,
    question: Option<Question>,
    /// When the last question went, and when a byte last went or came.
    asked: Option<Instant>,
    moved: Option<Instant>,
    sent: u64,
    acked: u64,
}

/// `bytes` in `took`, as bytes a second.
fn per_second(bytes: u64, took: Duration) -> u64 {
    u64::try_from(u128::from(bytes) * 1_000_000 / took.as_micros().max(1)).unwrap_or(u64::MAX)
}

/// The bytes of `rate` a second in `time`.
fn bytes_in(rate: u64, time: Duration) -> usize {
    usize::try_from(u128::from(rate) * time.as_micros() / 1_000_000).unwrap_or(usize::MAX)
}

/// The queue that the rule allows on a path with the round trip `base`.
fn room(base: Duration) -> Duration {
    (base / 2).clamp(ROOM_LEAST, ROOM_MOST)
}

/// The window of a path that delivers `rate` bytes a second in `base`.
fn goal(rate: u64, base: Duration) -> usize {
    let lump = bytes_in(rate, ACK_DELAY).min(ACK_EVERY as usize);
    bytes_in(rate, base + room(base)).saturating_add(lump)
}

/// Whether the round trip `took` has a queue over twice the room, more than a
/// window of [`goal`] makes at `rate`.
fn is_slow(took: Duration, rate: u64, base: Duration) -> bool {
    let lump = Duration::from_micros(ACK_EVERY * 1_000_000 / rate.max(1));
    took > base + 2 * room(base) + lump
}

impl Pace {
    /// The window of a new link whose road allows `most` bytes in flight.
    pub fn new(most: usize) -> Pace {
        let most = most.max(1);
        Pace {
            most,
            window: most.min(START),
            start: Start::Waits,
            base: None,
            check_at: None,
            longer: None,
            slow: 0,
            rate: 0,
            drain: Drain::Off,
            drained: 0,
            question: None,
            asked: None,
            moved: None,
            sent: 0,
            acked: 0,
        }
    }

    /// The most bytes in flight now.
    pub fn window(&self) -> usize {
        if self.drain == Drain::Off { self.window } else { self.drained }
    }

    /// The smallest round trip, once one was measured.
    pub fn base(&self) -> Option<Duration> {
        self.base
    }

    fn floor(&self) -> usize {
        self.most.min(FLOOR)
    }

    /// Measure from the start, with a window of [`START`] at most: the host
    /// slept, or the link was quiet, so the path can be another one.
    pub fn restart(&mut self) {
        self.window = self.window.min(START);
        (self.base, self.check_at, self.longer) = (None, None, None);
        (self.slow, self.rate) = (0, 0);
        (self.drain, self.question) = (Drain::Off, None);
        self.start = Start::Waits;
        self.says("start again", None, Duration::ZERO);
    }

    /// This pace for a new link over the same relay, whose road allows `most`:
    /// the path is the same, and its base and rate hold. Three quarters of the
    /// window go first, as the new connection has no speed yet.
    pub fn moved(self, most: usize) -> Pace {
        let most = most.max(1);
        let window = (self.window / 4 * 3).max(FLOOR).min(most);
        let acked = self.acked;
        let next = Pace { most, window, slow: 0, longer: None, sent: acked, question: None, asked: None, ..self };
        let next = Pace { drain: Drain::Off, moved: None, ..next };
        next.says("moved", None, Duration::ZERO);
        next
    }

    /// The event of a step: why, the window in KiB, the round trip `took` and
    /// the base in ms, the rate in KB/s, and the KiB in flight at `question`.
    /// `link` tells the links of a process apart.
    fn says(&self, why: &str, question: Option<&Question>, took: Duration) {
        tracing::trace!(
            target: TRACE,
            why,
            link = std::ptr::from_ref(self) as usize as u64,
            window = (self.window() >> 10) as u64,
            took = took.as_millis() as u64,
            base = self.base.unwrap_or_default().as_millis() as u64,
            rate = self.rate / 1000,
            flight = question.map_or(0, |question| (question.sent - question.acked) >> 10),
        );
    }

    fn moves(&mut self, now: Instant) {
        if self.moved.is_some_and(|at| now.saturating_duration_since(at) >= FORGET) {
            self.restart();
        }
        self.moved = Some(now);
    }

    /// The bytes from `before` to `end` go out at `now`, and the far end
    /// acknowledged `acked`. `full`: the application gave a whole chunk, as a
    /// bulk copy does. Whether a `PING` goes before them.
    pub fn sending(&mut self, now: Instant, (before, end): (u64, u64), acked: u64, full: bool) -> bool {
        self.sending_with_flight(now, (before, end), acked, full, end.saturating_sub(acked.max(self.acked)))
    }

    pub(crate) fn sending_with_flight(
        &mut self,
        now: Instant,
        (before, end): (u64, u64),
        acked: u64,
        full: bool,
        flight: u64,
    ) -> bool {
        self.moves(now);
        self.acked = self.acked.max(acked);
        // A record that goes again can start below what the far end has.
        self.sent = self.sent.max(before).max(self.acked);
        let asks = self.asks(now, full, flight);
        self.sent = self.sent.max(end);
        asks
    }

    /// The far end acknowledged each byte below `acked`, as heard at `now`;
    /// `answered`: with the `PONG` of the last question. Whether a new `PING`
    /// goes now.
    pub fn acknowledged(&mut self, now: Instant, acked: u64, answered: bool) -> bool {
        self.acknowledged_with(now, acked, answered, |sent| sent.saturating_sub(acked))
    }

    pub(crate) fn acknowledged_with(
        &mut self,
        now: Instant,
        acked: u64,
        answered: bool,
        flight: impl FnOnce(u64) -> u64,
    ) -> bool {
        let progress = acked > self.acked;
        if progress {
            self.moves(now);
            self.grows(now, acked);
        }
        self.acked = self.acked.max(acked);
        self.sent = self.sent.max(acked);
        match self.question.take_if(|_| answered) {
            Some(question) => self.answered(question, now),
            None => self.waits(now),
        }
        // No question follows an answer that moved nothing: a far end whose
        // application stands still is asked again once it moves.
        progress && self.asks(now, false, flight(self.sent))
    }

    /// The growth of the start: each byte that the far end has makes room for
    /// two, while the bytes in flight use the window and no answer is late.
    fn grows(&mut self, now: Instant, acked: u64) {
        let Some(base) = self.base.filter(|_| self.start == Start::Grows && self.drain == Drain::Off) else { return };
        let waits = self.question.map(|question| now.saturating_duration_since(question.at));
        let used = self.sent.saturating_sub(self.acked).saturating_mul(2) >= self.window as u64;
        if used && waits.is_none_or(|waits| waits <= base + room(base) / 2) {
            self.window = self.window.saturating_add((acked - self.acked) as usize).min(self.most);
        }
    }

    /// Whether a question goes at `now`, which is then the one that waits. A
    /// stream with little in flight asks nothing.
    fn asks(&mut self, now: Instant, full: bool, flight: u64) -> bool {
        let enough = flight >= crate::link::ack_every(Some(self.window));
        let soon = self.asked.is_some_and(|at| now.saturating_duration_since(at) < ASK_EVERY);
        let due = match (self.drain, self.base) {
            (Drain::Empties | Drain::Measures, _) => true,
            (Drain::Off, None) => full || enough,
            (Drain::Off, Some(_)) => enough && !soon,
        };
        if self.question.is_some() || !due {
            return false;
        }
        self.question = Some(Question { at: now, sent: self.sent, acked: self.acked, window: self.window });
        self.asked = Some(now);
        true
    }

    /// An acknowledgement came while a question waits. When the question
    /// waits longer than the rule's own queue, the path became slower: the
    /// window falls now, to what the path delivered since.
    fn waits(&mut self, now: Instant) {
        let Some(question) = self.question else { return };
        let took = now.saturating_duration_since(question.at);
        let limit = if self.drain == Drain::Off { FORGET } else { CHECK_EVERY };
        if took >= limit {
            // An end that does not answer: the window of now stays.
            (self.question, self.drain) = (None, Drain::Off);
            self.check_at = Some(now + CHECK_EVERY);
            self.says("no answer", Some(&question), took);
            return;
        }
        let Some(base) = self.base.filter(|_| self.drain == Drain::Off) else { return };
        let rate = per_second(self.acked - question.acked, took);
        if is_slow(took, rate, base) {
            self.start = Start::Over;
            let window = self.window.min(goal(rate, base)).max(self.floor());
            if std::mem::replace(&mut self.window, window) > window {
                self.says("cut before the answer", Some(&question), took);
            }
        }
    }

    fn answered(&mut self, question: Question, now: Instant) {
        let took = now.saturating_duration_since(question.at);
        match (self.base, self.drain) {
            (None, _) => {
                self.base = Some(took);
                // Bytes before the question can have made it wait.
                let alone = question.sent - question.acked < ACK_EVERY;
                self.check_at = alone.then(|| now + CHECK_EVERY);
                self.says(if alone { "base" } else { "base behind bytes" }, Some(&question), took);
            }
            (Some(_), Drain::Empties) => {
                self.drain = Drain::Measures;
                self.says("drain: measures", Some(&question), took);
            }
            (Some(base), Drain::Measures) => {
                self.drain = Drain::Off;
                self.measured(base, took, now);
                self.says("drain: ends", Some(&question), took);
            }
            (Some(base), Drain::Off) => self.judge(question, base, took, now),
        }
    }

    /// The round trip of the path with no queue of this stream was `took`.
    fn measured(&mut self, base: Duration, took: Duration, now: Instant) {
        self.slow = 0;
        let mut next = CHECK_EVERY;
        if took <= base + room(base) {
            self.base = Some(base.min(took));
            self.longer = None;
        } else if let Some(longer) = self.longer.take() {
            self.base = Some(longer.min(took));
        } else {
            self.longer = Some(took);
            next = CHECK_AGAIN;
        }
        self.check_at = Some(now + next);
    }

    /// One round ended: the window for the next one.
    fn judge(&mut self, question: Question, before: Duration, took: Duration, now: Instant) {
        let allowed = room(before);
        let base = before.min(took);
        self.base = Some(base);
        if took <= base + allowed / 4 {
            self.check_at = Some(now + CHECK_EVERY);
        }
        let rate = per_second(self.acked - question.acked, took);
        // One round can hold a pause of the path: the one before it counts too.
        let best = rate.max(std::mem::replace(&mut self.rate, rate));
        let goal = goal(best, base).clamp(self.floor(), self.most);
        let twice = question.window.saturating_mul(2).min(self.most);
        // An application that sends little, and the round after a drain, say
        // nothing of a larger window.
        let filled = (question.sent - question.acked + ACK_EVERY) as usize >= question.window / 4 * 3;
        // The far end has each byte sent before the question, but for its last
        // reads: a slow application there holds the rest back.
        let taken = self.acked + 2 * ACK_EVERY >= question.sent;
        let quiet = took <= base + allowed / 2 && taken;
        let start = self.start;
        self.start = match start {
            Start::Waits if quiet && !filled => Start::Waits,
            Start::Waits | Start::Grows if quiet => Start::Grows,
            _ => Start::Over,
        };
        let (window, why) = match (quiet, filled) {
            (true, true) if start == Start::Waits => (twice, "start: the first full window"),
            (true, _) if start != Start::Over => (self.window, "start: no queue"),
            (false, _) if start != Start::Over => (goal.min(self.window), "start: a queue"),
            (true, true) if question.window == self.most => (twice, "no queue: the most"),
            (true, true) => (twice, "no queue: twice"),
            (true, false) => (question.window, "no queue: not filled"),
            (false, true) if goal >= question.window => (goal.min(twice), "queue: grows to the rate"),
            (false, _) if goal < question.window => (goal, "queue: falls to the rate"),
            (false, _) => (question.window, "queue: not filled"),
        };
        self.window = window;
        self.says(why, Some(&question), took);
        self.slow = if is_slow(took, rate, base) { self.slow + 1 } else { 0 };
        if self.slow >= SLOW_ROUNDS || self.check_at.is_none_or(|at| now >= at) {
            self.drain = Drain::Empties;
            self.drained = (bytes_in(best, base) / 4 * 3).max(DRAIN_FLOOR).min(self.window);
            self.says("drain: empties", Some(&question), took);
        }
    }
}

#[cfg(test)]
#[path = "pace_tests.rs"]
mod tests;
