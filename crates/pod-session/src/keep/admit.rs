//! The admission of a session's client by what runs above the layer, and the
//! count of what the sessions hold of the budget.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::{Keeper, Slot, lend, lock};
use crate::budget::Census;
use crate::pump::Carry;
use crate::secret::SessionId;

/// How long a session whose client was not let in yet waits for a resume:
/// the channel's handshake has as long for each step, and a session kept
/// longer would only hold a visitor's handshake.
pub const UNADMITTED_WAIT: Duration = Duration::from_secs(30);

/// How long a session waits whose client may not have its `ACCEPT`. A client that
/// has it, and whose own bytes do not go through, finds its dead link within 30 s
/// and comes back in this time.
pub const UNOPENED_WAIT: Duration = Duration::from_secs(120);

/// Whether what runs above the layer let a session's client in: the
/// end-to-end channel's admission of its key. A session counts
/// against the budget once it is admitted, and waits the whole deadline for
/// a resume only then: a visitor with no key, which can reach the layer of a
/// public name, takes nothing from the clients with one.
pub type Admitted = Arc<AtomicBool>;

/// An admission that holds from the start: a road that checks its client
/// before the layer, or has nothing above it that checks.
pub fn admitted_at_once() -> Admitted {
    Arc::new(AtomicBool::new(true))
}

/// [`Keeper::census`] of `slots`, for a caller that holds their lock.
pub(super) fn census_of<A>(slots: &HashMap<SessionId, Slot<A>>, each: usize) -> Census {
    let now = Instant::now();
    let mut census = Census::default();
    for slot in slots.values() {
        let charge = slot.charge(each);
        if charge == 0 {
            continue;
        }
        census.held = census.held.saturating_add(charge);
        match slot.until() {
            None => census.live += 1,
            Some(until) => {
                census.waiting += 1;
                let left = until.saturating_duration_since(now);
                census.first_free = Some(census.first_free.map_or(left, |first| first.min(left)));
            }
        }
    }
    census
}

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// How long a session with no link waits for a resume: the deadline, or
    /// less while its client was not let in.
    pub(super) fn wait(&self, admitted: &Admitted) -> Duration {
        if admitted.load(Ordering::SeqCst) { self.deadline } else { self.deadline.min(UNADMITTED_WAIT) }
    }

    /// [`Keeper::wait`], and less for a session whose client may not have the
    /// `ACCEPT`: with no secret it cannot come back, and its target would wait for
    /// nobody.
    pub(super) fn wait_of(&self, carry: &Carry, admitted: &Admitted) -> Duration {
        let opened = lock(&carry.state).opened();
        if opened { self.wait(admitted) } else { self.wait(admitted).min(UNOPENED_WAIT) }
    }

    /// What holds the budget, a session whose buffer can still fill
    /// charged `each`: the bytes charged, the sessions that a link carries,
    /// those that wait for their client, and when the first of those is
    /// forgotten. A session whose target is dialed now has its place already,
    /// and counts as one that a link carries. One still in its channel's
    /// handshake holds a few hundred bytes, and is not charged.
    pub fn census(&self, each: usize) -> Census {
        census_of(&lock(&self.slots), each)
    }

    /// Let a session's client in, marking `admitted`, when `budget` has room
    /// for one more session of `each` bytes; else `false`. The count and the
    /// mark are under one lock, so that two clients let in at once do not
    /// pass the budget together.
    pub fn admit(&self, admitted: &AtomicBool, each: usize, budget: usize) -> bool {
        let slots = lock(&self.slots);
        let held = slots.values().map(|slot| slot.charge(each)).fold(0, usize::saturating_add);
        if held.saturating_add(each) > budget {
            return false;
        }
        admitted.store(true, Ordering::SeqCst);
        lend::lend(&slots, each, budget);
        true
    }
}
