//! What a far end's budget has left, lent to the sessions whose window is
//! larger than their replay buffer.
//!
//! The budget charges each session a whole buffer (`Slot::charge`), and that
//! rule alone says how many sessions the far end takes. The bytes that no
//! session is charged are of use to a session on a relay that holds much for
//! a slow receiver: its window needs a buffer as large. So they are lent, and
//! a loan is never a reason to refuse a session: it goes back when a new
//! session needs its bytes. The buffer then takes no new byte until what it
//! keeps fits again, which is one round trip; the sum of the capacities stays
//! within the budget at each moment, and the bytes kept pass it for that round
//! trip by the loans taken back.

use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use tokio::io::{AsyncRead, AsyncWrite};

use super::{Keeper, Slot, lock};
use crate::link::Link;
use crate::secret::SessionId;

impl<A> Slot<A> {
    /// The state of a session that a loan can go to: one whose client was let
    /// in, as the budget charges it.
    fn borrower(&self) -> Option<&Arc<Mutex<Link>>> {
        match self {
            Slot::Live { state, admitted, .. } if admitted.load(Ordering::SeqCst) => Some(state),
            Slot::Idle { carry, admitted, .. } if admitted.load(Ordering::SeqCst) => Some(&carry.state),
            _ => None,
        }
    }
}

/// Share out what `budget` has left once each session of `slots` is charged
/// `each` at most: first to the sessions that hold a loan, then to the others,
/// each one the whole of what it can use or nothing.
pub(super) fn lend<A>(slots: &HashMap<SessionId, Slot<A>>, each: usize, budget: usize) {
    let held = slots.values().map(|slot| slot.charge(each)).fold(0, usize::saturating_add);
    let mut left = budget.saturating_sub(held);
    let borrowers: Vec<&Arc<Mutex<Link>>> = slots.values().filter_map(Slot::borrower).collect();
    let (holding, others): (Vec<_>, Vec<_>) = borrowers.into_iter().partition(|state| lock(state).lent() > 0);
    for state in holding.into_iter().chain(others) {
        let mut link = lock(state);
        let loan = Some(link.wanted()).filter(|wanted| *wanted <= left).unwrap_or(0);
        link.lend(loan);
        left -= loan;
    }
}

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// Share out what `budget` has left; a budget of 0 is a caller that has
    /// none, and lends nothing.
    pub(super) fn lend(&self, each: usize, budget: usize) {
        if budget > 0 {
            lend(&lock(&self.slots), each, budget);
        }
    }

    /// The bytes lent now to the replay buffers of the sessions, past the
    /// capacity that the budget charges them.
    pub fn lent(&self) -> usize {
        lock(&self.slots).values().filter_map(Slot::borrower).map(|state| lock(state).lent()).sum()
    }
}
