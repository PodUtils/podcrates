//! The Pong that this side owes, which goes out beside the reads.
//!
//! The reader of a session never waits for its writer. Two ends that both
//! wait so, each behind a write that waits for the reader of the other one,
//! stop each other: no byte goes any more, either way. So a Ping leaves its
//! answer here, and the answer goes in polls that do not wait:
//!
//! * the reader tries at the Ping, before each read of the socket, and
//!   while a read waits ([`RelaySession::fill`]). It has the way out for the
//!   time of one poll only, so a read that its caller holds and does not
//!   poll stops no writer;
//! * each writer sends what is owed before its own frame, and tries again
//!   after it.
//!
//! The place in a Pong that went in part is kept here and not in a future: a
//! read or a write that is dropped cuts no frame, and the next one goes on.
//! Only the newest Ping has its answer (RFC 6455, section 5.5.3): one Pong
//! waits, and one is on its way, for any number of Pings.

use std::future::poll_fn;
use std::io;
use std::pin::Pin;
use std::sync::MutexGuard;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll, ready};

use tokio::io::{AsyncRead, AsyncWrite, WriteHalf};
use tokio::sync::Notify;
use tokio::time::{Instant, sleep_until};

use super::RelaySession;
use super::reader::Reader;
use crate::error::SessionError;
use crate::frame;
use crate::wire::frame_as;

/// What a session owes.
#[derive(Default)]
pub(super) struct Owed {
    state: std::sync::Mutex<State>,
    /// Wakes the reader: the way out is free, or a writer left a Pong whose
    /// socket is full.
    wake: Notify,
}

#[derive(Default)]
struct State {
    /// The payload of the newest Ping with no answer.
    next: Option<Vec<u8>>,
    /// The Pong that has the way out.
    going: Option<Going>,
    /// Why a Pong could not go, for the reader.
    failed: Option<SessionError>,
}

struct Going {
    frame: Vec<u8>,
    sent: usize,
    /// The bound of its write.
    until: Instant,
}

impl Owed {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Whether a Pong waits, or is on its way.
    fn any(&self) -> bool {
        let state = self.state();
        state.next.is_some() || state.going.is_some()
    }
}

/// The turn of one writer. Its end, a drop at any await too, wakes the reader
/// while a Pong is owed.
pub(super) struct Turn<'a, S> {
    session: &'a RelaySession<S>,
    half: Option<tokio::sync::MutexGuard<'a, WriteHalf<S>>>,
}

impl<'a, S> Turn<'a, S> {
    pub(super) fn of(session: &'a RelaySession<S>) -> Turn<'a, S> {
        Turn { session, half: None }
    }

    /// The way out, once it is this writer's.
    pub(super) async fn half(&mut self) -> &mut WriteHalf<S> {
        let session = self.session;
        self.half.insert(session.writer.lock().await)
    }
}

impl<S> Drop for Turn<'_, S> {
    fn drop(&mut self) {
        // The way out is free before the reader looks at it.
        self.half = None;
        if self.session.owed.any() {
            self.session.owed.wake.notify_one();
        }
    }
}

impl<S: AsyncRead + AsyncWrite> RelaySession<S> {
    /// A Ping of `payload` came: its Pong goes now where there is room, and
    /// else as the module says. It does not wait.
    pub(super) async fn owe(&self, payload: &[u8]) {
        self.owed.state().next = Some(payload.to_vec());
        self.try_to_pay().await;
    }

    /// The far end's Close came: a Ping before it needs no answer. A Pong that
    /// went in part goes on, before the answer to the Close.
    pub(super) fn owe_nothing(&self) {
        let mut state = self.owed.state();
        state.next = None;
        let _ = state.going.take_if(|going| going.sent == 0);
    }

    /// One read of the socket, and what is owed beside it. A drop of its
    /// future loses no byte, either way.
    pub(super) async fn fill(&self, reader: &mut Reader<S>) -> Result<(), SessionError> {
        // A socket that always has bytes gives the branch below no turn.
        self.try_to_pay().await;
        tokio::select! {
            biased;
            filled = self.read_some(reader) => filled,
            // What came before the failure was read first.
            failed = self.pay() => Err(failed),
        }
    }

    /// Send what is owed as far as it goes with no wait. The rest is the
    /// reader's.
    pub(super) async fn try_to_pay(&self) {
        let went = poll_fn(|cx| Poll::Ready(self.poll_pay(cx))).await;
        match went {
            Poll::Ready(Ok(())) => return,
            Poll::Ready(Err(e)) => self.owed.state().failed = Some(e),
            Poll::Pending => {}
        }
        self.owed.wake.notify_one();
    }

    /// Send what is owed while the caller reads. It ends only with the failure
    /// of a Pong.
    async fn pay(&self) -> SessionError {
        loop {
            // First, so that a Pong that starts here has its bound below.
            if let Poll::Ready(Err(e)) = poll_fn(|cx| Poll::Ready(self.poll_pay(cx))).await {
                return e;
            }
            let until = {
                let mut state = self.owed.state();
                if let Some(e) = state.failed.take() {
                    return e;
                }
                // A bound that passed is looked at when the way out is free.
                state.going.as_ref().map(|going| going.until).filter(|until| *until > Instant::now())
            };
            tokio::select! {
                biased;
                went = poll_fn(|cx| self.poll_pay(cx)), if self.owed.any() => {
                    if let Err(e) = went {
                        return e;
                    }
                }
                () = self.owed.wake.notified() => {}
                () = sleep_until(until.unwrap_or_else(Instant::now)), if until.is_some() => {}
            }
        }
    }

    /// What is owed, out, until nothing is. `Pending`: another writer has the
    /// way out, or the socket is full.
    fn poll_pay(&self, cx: &mut Context<'_>) -> Poll<Result<(), SessionError>> {
        // Looked at again after the way out is given back: a Ping that came
        // meanwhile found it taken.
        while self.owed.any() {
            if self.cut.load(Ordering::SeqCst) {
                *self.owed.state() = State::default();
                return Poll::Ready(Err(self.was_cut()));
            }
            let Ok(mut half) = self.writer.try_lock() else { return Poll::Pending };
            let went = self.poll_owed(&mut half, cx);
            drop(half);
            ready!(went)?;
        }
        Poll::Ready(Ok(()))
    }

    /// [`RelaySession::poll_pay`] for the one that has the way out.
    pub(super) fn poll_owed(&self, half: &mut WriteHalf<S>, cx: &mut Context<'_>) -> Poll<Result<(), SessionError>> {
        let mut state = self.owed.state();
        let went = ready!(self.poll_state(&mut state, half, cx));
        if went.is_err() {
            (state.next, state.going) = (None, None);
        }
        Poll::Ready(went)
    }

    fn poll_state(
        &self,
        state: &mut State,
        half: &mut WriteHalf<S>,
        cx: &mut Context<'_>,
    ) -> Poll<Result<(), SessionError>> {
        loop {
            // A newer Ping takes the place of one whose Pong did not start.
            let started = state.going.as_ref().is_some_and(|going| going.sent > 0);
            if !started && let Some(payload) = state.next.take() {
                let frame = frame_as(self.role, self.zero_mask, frame::OPCODE_PONG, &payload)?;
                let until = state.going.as_ref().map_or_else(|| Instant::now() + self.write_timeout, |g| g.until);
                state.going = Some(Going { frame, sent: 0, until });
            }
            let Some(going) = &mut state.going else { return Poll::Ready(Ok(())) };
            let went = going.poll_out(half, cx);
            if went.is_pending() && Instant::now() >= going.until {
                return Poll::Ready(Err(self.stalled()));
            }
            ready!(went).map_err(|e| SessionError::io(&e))?;
            state.going = None;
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
