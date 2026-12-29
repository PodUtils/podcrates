//! The logins that wait for a slot, in the order of their arrival.
//!
//! A slot that comes back goes to the oldest login in the line, and a new login
//! takes no free slot while others wait. A login that ends its wait leaves the
//! line, and a slot that it got in that moment goes to the next one.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::oneshot;
use tokio::time::timeout;

use crate::state::{Slot, State};

/// The line of a server.
#[derive(Default)]
pub(crate) struct Line {
    next: u64,
    /// The logins that waited since the start.
    pub(crate) total: u64,
    /// The target of each login, and what tells it that it has a slot.
    waits: BTreeMap<u64, (usize, oneshot::Sender<Slot>)>,
}

impl Line {
    /// The logins that wait now.
    pub(crate) fn len(&self) -> usize {
        self.waits.len()
    }

    fn enter(&mut self, target: usize) -> (u64, oneshot::Receiver<Slot>) {
        let (give, given) = oneshot::channel();
        self.next += 1;
        self.total += 1;
        self.waits.insert(self.next, (target, give));
        (self.next, given)
    }

    /// The oldest login, which leaves the line for its slot.
    pub(crate) fn oldest(&mut self) -> Option<(usize, oneshot::Sender<Slot>)> {
        self.waits.pop_first().map(|(_, wait)| wait)
    }
}

/// The place of one login in the line, until its drop.
struct Ticket<'a>(&'a State, u64);

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.0.with_line(|line| line.waits.remove(&self.1));
    }
}

/// A slot for a connection to the target at `target`, after at most `limit` in
/// the line; else the count of the slots in use. With `most` logins in the line,
/// one more does not wait.
pub(crate) async fn wait(state: &Arc<State>, target: usize, limit: Duration, most: usize) -> Result<Slot, usize> {
    let open = match state.take(target) {
        Err(open) if !limit.is_zero() => open,
        taken => return taken,
    };
    let entered = state.with_line(|line| (line.len() < most).then(|| line.enter(target)));
    let (id, mut given) = entered.ok_or(open)?;
    let ticket = Ticket(state, id);
    // A slot that came back between the two looks has nobody to take it.
    state.fill();
    if let Ok(Ok(slot)) = timeout(limit, &mut given).await {
        return Ok(slot);
    }
    drop(ticket);
    // The slot can come at the end of the time.
    given.try_recv().map_err(|_| open)
}

#[cfg(test)]
mod tests {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use super::*;
    use crate::target::Target;

    const LIMIT: Duration = Duration::from_secs(3);

    fn state(limit: usize) -> Arc<State> {
        State::new(limit, 1, 8, &[Target::parse("vm=127.0.0.1:2022", false).unwrap()])
    }

    fn polled<F: Future>(future: std::pin::Pin<&mut F>) -> Option<F::Output> {
        match future.poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(done) => Some(done),
            Poll::Pending => None,
        }
    }

    /// The slots go to the logins in the order of their arrival, and a new login
    /// does not go in front of them.
    #[tokio::test(start_paused = true)]
    async fn a_slot_goes_to_the_oldest_login() {
        let state = state(2);
        let held = [0, 1].map(|_| state.take(0).unwrap());
        let mut first = pin!(wait(&state, 0, LIMIT, 8));
        let mut second = pin!(wait(&state, 0, LIMIT, 8));
        assert!(polled(first.as_mut()).is_none() && polled(second.as_mut()).is_none());
        assert_eq!((state.status().queued, state.status().open), (2, 2));
        let [one, other] = held;
        drop(one);
        assert!(polled(second.as_mut()).is_none(), "the older one is first");
        assert_eq!((state.status().queued, state.status().open), (1, 2), "the slot is in use at once");
        let mut third = pin!(wait(&state, 0, LIMIT, 8));
        assert!(polled(third.as_mut()).is_none());
        let first = polled(first.as_mut()).expect("the first one has the slot").unwrap();
        drop(other);
        assert!(polled(third.as_mut()).is_none());
        let second = polled(second.as_mut()).expect("the second one is next").unwrap();
        drop((first, second));
        assert!(polled(third.as_mut()).expect("a free slot").is_ok());
        let status = state.status();
        assert_eq!((status.queued, status.open, status.queued_total), (0, 0, 3));
    }

    /// The time, the length of the line and the end of a login that left each
    /// hold, and no slot is lost.
    #[tokio::test(start_paused = true)]
    async fn a_login_that_ends_its_wait_leaves_the_line() {
        let state = state(1);
        let held = state.take(0).unwrap();
        let start = tokio::time::Instant::now();
        assert_eq!(wait(&state, 0, LIMIT, 8).await.err(), Some(1));
        assert_eq!((start.elapsed(), state.status().queued), (LIMIT, 0));
        assert_eq!(wait(&state, 0, Duration::ZERO, 8).await.err(), Some(1), "no wait at all");
        assert_eq!(wait(&state, 0, LIMIT, 0).await.err(), Some(1), "a full line");
        assert_eq!(start.elapsed(), LIMIT);
        let mut stays = Box::pin(wait(&state, 0, LIMIT, 2));
        let mut leaves = Box::pin(wait(&state, 0, LIMIT, 2));
        assert!(polled(leaves.as_mut()).is_none() && polled(stays.as_mut()).is_none());
        assert_eq!(wait(&state, 0, LIMIT, 2).await.err(), Some(1), "one more than the line has");
        // It leaves with the slot in its hands, and the next one has it.
        drop(held);
        assert_eq!(state.status().queued, 1);
        drop(leaves);
        assert!(polled(stays.as_mut()).expect("the slot of the one that left").is_ok());
        assert_eq!((state.status().open, state.status().queued), (0, 0));
    }
}
