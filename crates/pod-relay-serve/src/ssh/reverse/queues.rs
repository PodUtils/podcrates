//! The memory of the queues to the operators of the reverse road. A node's
//! socket carries all its sessions, so the road never waits with a read of it:
//! what an operator does not read waits here, and past a bound the road ends
//! that operator's session with `1011 relay backpressure`.
//!
//! The bound of one operator is [`QUEUE`], which `/relays.json` publishes as
//! `limits.reverse_queue_bytes`. The sum of all queues has two marks, both from
//! the memory ceiling of the daemon:
//!
//! * While the queues hold little, each one may grow to its bound. An operator
//!   may hold as much as all queues leave free under the first mark, half of
//!   the ceiling. So the bound falls as the sum rises, and the operator with
//!   the most bytes meets it first, at its next frame. One slow reader holds
//!   half of the first mark at most, and leaves the rest for the others.
//! * An operator with [`BOUND`] or less, 1 MiB, is not ended by the first
//!   mark. That is what each relay holds, and what a client counts on after it
//!   met the bound.
//! * At the second mark, three quarters of the ceiling, a frame that would wait
//!   behind another one ends its session. An operator with an empty queue still
//!   takes one frame.
//!
//! No queue is taken from its operator: a session that reads goes on.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use super::outbox::BOUND;
use crate::budget::MEMORY;

/// The bytes that wait for one operator at most, by default.
pub const QUEUE: usize = 8 << 20;

/// The first mark under a ceiling of `memory` bytes: from here down, the
/// bound of one operator falls.
pub const fn shared(memory: u64) -> u64 {
    memory / 2
}

/// The second mark: the sum of the queues, but for one frame of each operator.
pub const fn most(memory: u64) -> u64 {
    memory / 4 * 3
}

/// The queues of the operators of one road.
#[derive(Debug)]
pub struct Queues {
    one: usize,
    shared: usize,
    most: usize,
    held: AtomicUsize,
}

impl Default for Queues {
    /// [`QUEUE`] for each operator, under the default ceiling.
    fn default() -> Queues {
        Queues::new(QUEUE, Some(MEMORY))
    }
}

impl Queues {
    /// Queues of `one` bytes for each operator, under a memory ceiling; with
    /// no ceiling, the sum has no bound. `one` is [`BOUND`] at least, and the
    /// first mark at most.
    pub fn new(one: usize, memory: Option<u64>) -> Queues {
        let mark = |of: fn(u64) -> u64| memory.map_or(usize::MAX, |m| usize::try_from(of(m)).unwrap_or(usize::MAX));
        let (shared, most) = (mark(shared), mark(most));
        Queues { one: one.min(shared).max(BOUND), shared, most, held: AtomicUsize::new(0) }
    }

    /// The bytes that wait for one operator at most.
    pub fn one(&self) -> usize {
        self.one
    }

    /// The bytes that wait for all operators now.
    pub fn held(&self) -> usize {
        self.held.load(Ordering::SeqCst)
    }

    /// Room for `cost` bytes behind the `waiting` ones of an operator, until
    /// the [`Room`] drops; `None` where a bound refuses it.
    pub fn take(self: &Arc<Self>, waiting: usize, cost: usize) -> Option<Room> {
        let fits = |held: usize| {
            if waiting == 0 {
                return true;
            }
            let bound = self.shared.saturating_sub(held).clamp(BOUND, self.one);
            waiting.saturating_add(cost) <= bound && held.saturating_add(cost) <= self.most
        };
        let taken = self
            .held
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |held| fits(held).then(|| held.saturating_add(cost)));
        taken.ok().map(|_| Room { queues: self.clone(), cost })
    }
}

/// The room of one frame in the queues of the road, which it gives back once
/// the frame is written or dropped.
#[derive(Debug)]
pub struct Room {
    queues: Arc<Queues>,
    cost: usize,
}

impl Drop for Room {
    fn drop(&mut self) {
        self.queues.held.fetch_sub(self.cost, Ordering::SeqCst);
    }
}

#[cfg(test)]
#[path = "queues_tests.rs"]
mod tests;
