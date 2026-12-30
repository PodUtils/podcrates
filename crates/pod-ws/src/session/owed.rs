//! The Pong and the Ping of this side, which wait for no writer and stop none.
//!
//! The reader of a session never waits for its writer. Two ends that both
//! wait so, each behind a write that waits for the reader of the other one,
//! stop each other: no byte goes any more, either way. And a caller can hold a
//! Ping and not poll it, as a watch in a `select!` whose other arm sends: a
//! Ping that had the way out, or a place in the line for it, then stops that
//! send for ever.
//!
//! So a Pong and a Ping wait here, and go in polls that do not wait. Each poll
//! has the way out for its own time only, and it looks for it with no place in
//! the line. These polls come from:
//!
//! * the reader, at a Ping of the far end, before each read of the socket, and
//!   while a read waits ([`RelaySession::fill`]);
//! * the one that sends a Ping, until it went;
//! * each writer, before its own frame, and after it.
//!
//! The place in a frame that went in part is kept here and not in a future: a
//! future that is dropped cuts no frame, and the next poll goes on. The socket
//! wakes each of those that wait, as one of them may not be polled.
//!
//! Only the newest Ping of the far end has its answer (RFC 6455, section
//! 5.5.3), and a Ping of this side takes the place of one that still waits. So
//! one frame of each kind waits, and one is on its way.

use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::sync::atomic::Ordering;
use std::sync::{Arc, MutexGuard};
use std::task::{Context, Poll, Wake, Waker, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, WriteHalf};
use tokio::sync::Notify;
use tokio::task::coop::unconstrained;
use tokio::time::{Instant, sleep_until};

use super::RelaySession;
use super::reader::Reader;
use crate::error::SessionError;
use crate::frame;
use crate::wire::frame_as;

/// What waits to go beside the frames of the writers.
#[derive(Default)]
pub(super) struct Owed {
    state: std::sync::Mutex<State>,
    /// When a byte last went, or a writer last had its turn.
    moved: std::sync::Mutex<Option<Instant>>,
    wakes: Arc<Wakes>,
    /// What another thread does just before a poll takes the way out.
    #[cfg(test)]
    gap: std::sync::Mutex<Option<Box<dyn FnOnce() + Send>>>,
}

/// A look at a bound that comes so long after it is one of a program that
/// stood still, or of a caller that polled nothing: the wait starts again.
const LATE: Duration = Duration::from_secs(5);

/// Wakes each one that waits for a frame to go: the socket has room, the way
/// out is free, or a frame went.
#[derive(Default)]
struct Wakes(Notify);

impl Wake for Wakes {
    fn wake(self: Arc<Self>) {
        self.0.notify_waiters();
    }
}

#[derive(Default)]
struct State {
    /// The payload of the far end's newest Ping with no answer.
    pong: Option<Vec<u8>>,
    /// The payload of this side's newest Ping.
    ping: Option<Vec<u8>>,
    /// How many Pings this side asked for, and the newest one that went.
    asked: u64,
    went: u64,
    going: Option<Going>,
    /// Since when a frame waits, or the next one after a frame that went.
    since: Option<Instant>,
    /// Why a Pong could not go, for the reader.
    failed: Option<SessionError>,
    /// Why the Pings up to this one could not go.
    lost: Option<(u64, SessionError)>,
}

/// A frame of which a byte went.
struct Going {
    frame: Vec<u8>,
    sent: usize,
    /// The number of a Ping; none for a Pong.
    ping: Option<u64>,
}

impl State {
    fn any(&self) -> bool {
        self.pong.is_some() || self.ping.is_some() || self.going.is_some()
    }

    /// Nothing goes any more, for `why`.
    fn fail(&mut self, why: SessionError) {
        let pong = self.pong.take();
        let going = self.going.take();
        if pong.is_some() || going.is_some_and(|going| going.ping.is_none()) {
            self.failed = Some(why.clone());
        }
        (self.ping, self.since) = (None, None);
        self.lost = Some((self.asked, why));
    }
}

impl Owed {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A byte went, or a writer has its turn.
    pub(super) fn moves(&self) {
        *self.moved.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }

    /// The end of a wait of `bound` that began at `since`, or at the last move
    /// after it; `None` once it is over ([`LATE`]).
    fn until(&self, since: &mut Instant, bound: Duration) -> Option<Instant> {
        let moved = *self.moved.lock().unwrap_or_else(|e| e.into_inner());
        let (now, until) = (Instant::now(), moved.map_or(*since, |moved| moved.max(*since)) + bound);
        if now > until + LATE {
            *since = now;
            return Some(now + bound);
        }
        (now < until).then_some(until)
    }
}

/// The turn of one writer. Its end, a drop at any await too, wakes those that
/// wait for a frame to go.
pub(super) struct Turn<'a, S> {
    session: &'a RelaySession<S>,
    half: Option<tokio::sync::MutexGuard<'a, WriteHalf<S>>>,
}

impl<'a, S> Turn<'a, S> {
    pub(super) fn of(session: &'a RelaySession<S>) -> Turn<'a, S> {
        Turn { session, half: None }
    }

    /// The way out, once it is this writer's. A line of writers on a slow link
    /// has no bound while bytes go. Where nothing moved for the bound of a
    /// write, the one that has the way out is not polled, or the far end takes
    /// nothing: the session sends no more, and each later frame hears it at
    /// once.
    pub(super) async fn half(&mut self) -> Result<&mut WriteHalf<S>, SessionError> {
        let (session, mut started) = (self.session, Instant::now());
        let line = session.writer.lock();
        tokio::pin!(line);
        let half = loop {
            if session.cut.load(Ordering::SeqCst) {
                return Err(session.was_cut());
            }
            let Some(until) = session.owed.until(&mut started, session.write_timeout) else {
                return Err(session.stalled());
            };
            tokio::select! {
                biased;
                half = &mut line => break half,
                () = sleep_until(until) => {}
            }
        };
        session.owed.moves();
        Ok(self.half.insert(half))
    }
}

impl<S> Drop for Turn<'_, S> {
    fn drop(&mut self) {
        // The way out is free before the others look at it.
        self.half = None;
        if self.session.owed.state().any() {
            self.session.owed.wakes.0.notify_waiters();
        }
    }
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// Send a Ping, and wait until it went; its Pong is counted by
    /// [`RelaySession::read_frame`], which must be running for liveness to be
    /// seen. A future of this that is held and not polled stops no writer, and
    /// a Ping whose future is dropped still goes. A newer Ping takes the place
    /// of one that waits for room.
    pub async fn send_ping(&self, payload: &[u8]) -> Result<(), SessionError> {
        let number = {
            let mut state = self.owed.state();
            state.asked += 1;
            state.since.get_or_insert_with(Instant::now);
            state.ping = Some(payload.to_vec());
            state.asked
        };
        let done = |state: &mut State| {
            let lost = state.lost.as_ref().filter(|(last, _)| *last >= number);
            if state.went >= number { Some(Ok(())) } else { lost.map(|(_, why)| Err(why.clone())) }
        };
        self.pay_until(done).await
    }

    /// A Ping of `payload` came: its Pong goes now where there is room, and
    /// else as the module says. It does not wait.
    pub(super) async fn owe(&self, payload: &[u8]) {
        {
            let mut state = self.owed.state();
            state.pong = Some(payload.to_vec());
            state.since.get_or_insert_with(Instant::now);
        }
        self.pay().await;
    }

    /// The far end's Close came: a Ping before it needs no answer. A Pong that
    /// went in part goes on, before the answer to the Close.
    pub(super) fn owe_nothing(&self) {
        let mut state = self.owed.state();
        state.pong = None;
        // The clock of what waited goes with the last of it.
        state.since = state.since.filter(|_| state.any());
    }

    /// One read of the socket, and what waits to go beside it. A drop of its
    /// future loses no byte, either way.
    pub(super) async fn fill(&self, reader: &mut Reader<S>) -> Result<(), SessionError> {
        // A socket that always has bytes gives the branch below no turn.
        self.pay().await;
        tokio::select! {
            biased;
            filled = self.read_some(reader) => filled,
            // What came before the failure was read first.
            failed = self.pay_until(|state| state.failed.take()) => Err(failed),
        }
    }

    /// Send what waits, until `done` gives a value.
    async fn pay_until<T>(&self, done: impl Fn(&mut State) -> Option<T>) -> T {
        loop {
            // Listed before the look, so that no wake between them is lost.
            let woken = self.owed.wakes.0.notified();
            tokio::pin!(woken);
            woken.as_mut().enable();
            self.pay().await;
            let until = {
                let mut state = self.owed.state();
                let until = state.since.as_mut().map(|since| self.owed.until(since, self.write_timeout));
                if until == Some(None) {
                    state.fail(self.stalled());
                }
                if let Some(value) = done(&mut state) {
                    return value;
                }
                until.flatten()
            };
            tokio::select! {
                () = woken => {}
                () = sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => {}
            }
        }
    }

    /// Send what waits as far as it goes now. It never waits.
    pub(super) async fn pay(&self) {
        // Out of the budget of the task: a spent budget is not a full socket.
        unconstrained(poll_fn(|_| {
            self.pay_now();
            Poll::Ready(())
        }))
        .await;
    }

    fn pay_now(&self) {
        let waker = Waker::from(self.owed.wakes.clone());
        // Looked at again after the way out is given back: a frame that came
        // meanwhile found it taken.
        while self.owed.state().any() {
            let cut = || self.cut.load(Ordering::SeqCst);
            // A session that is cut says so though its way out is held.
            let way = if cut() { None } else { self.way() };
            // Read with the way out in hand: a send that was dropped in its
            // middle on another thread cuts the session, then gives the way
            // back. A look before that alone would send this frame as the rest
            // of that one.
            if cut() {
                self.owed.state().fail(self.was_cut());
                self.owed.wakes.0.notify_waiters();
                return;
            }
            let Some(mut half) = way else { return };
            if !matches!(self.poll_owed(&mut half, &mut Context::from_waker(&waker)), Poll::Ready(Ok(()))) {
                return;
            }
        }
    }

    /// The way out, where no writer has it.
    fn way(&self) -> Option<tokio::sync::MutexGuard<'_, WriteHalf<S>>> {
        #[cfg(test)]
        if let Some(meanwhile) = self.owed.gap.lock().unwrap().take() {
            meanwhile();
        }
        self.writer.try_lock().ok()
    }

    /// What waits, out, for the one that has the way out. `Pending`: there is
    /// no room.
    pub(super) fn poll_owed(&self, half: &mut WriteHalf<S>, cx: &mut Context<'_>) -> Poll<Result<(), SessionError>> {
        let mut state = self.owed.state();
        if !state.any() {
            return Poll::Ready(Ok(()));
        }
        let went = ready!(self.poll_state(&mut state, half, cx));
        if let Err(e) = &went {
            state.fail(e.clone());
            // As each write that fails: a sender that waits for its window ends.
            self.no_more_counts();
        }
        drop(state);
        self.owed.wakes.0.notify_waiters();
        Poll::Ready(went)
    }

    fn poll_state(
        &self,
        state: &mut State,
        half: &mut WriteHalf<S>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), SessionError>> {
        loop {
            // A frame leaves its place at its first byte, so that a newer one
            // takes the place of a frame that did not start.
            let (mut going, fresh) = match state.going.take() {
                Some(going) => (going, false),
                None => {
                    let (opcode, payload, ping) = match (&state.pong, &state.ping) {
                        (Some(payload), _) => (frame::OPCODE_PONG, payload, None),
                        (None, Some(payload)) => (frame::OPCODE_PING, payload, Some(state.asked)),
                        (None, None) => return Poll::Ready(Ok(())),
                    };
                    let frame = frame_as(self.role, self.zero_mask, opcode, payload)?;
                    (Going { frame, sent: 0, ping }, true)
                }
            };
            let before = going.sent;
            let went = going.poll_out(half, cx);
            if going.sent > before {
                self.owed.moves();
            }
            let ping = going.ping;
            if fresh && going.sent > 0 {
                if ping.is_some() { state.ping = None } else { state.pong = None }
            }
            if went.is_pending() {
                state.going = Some(going).filter(|going| going.sent > 0);
                return Poll::Pending;
            }
            if let Poll::Ready(Err(e)) = went {
                // Kept, so that its failure goes to the one that waits for it.
                state.going = Some(going);
                return Poll::Ready(Err(SessionError::io(&e)));
            }
            state.since = state.any().then(Instant::now);
            state.went = ping.unwrap_or(state.went);
        }
    }
}

impl Going {
    fn poll_out<W: AsyncWrite + Unpin>(&mut self, half: &mut W, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        while self.sent < self.frame.len() {
            match ready!(Pin::new(&mut *half).poll_write(cx, &self.frame[self.sent..]))? {
                0 => return Poll::Ready(Err(io::ErrorKind::WriteZero.into())),
                n => self.sent += n,
            }
        }
        Pin::new(half).poll_flush(cx)
    }
}

#[cfg(test)]
#[path = "owed_tests.rs"]
mod tests;
