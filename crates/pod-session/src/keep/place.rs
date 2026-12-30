//! The place of a session in the budget, from before its target is dialed.
//!
//! The count and the reservation are under one lock, so sessions whose
//! targets are dialed at one moment do not pass the budget together. The place
//! is a slot of the keeper, which the session's first link takes over under
//! that lock: the place counts one time, and a resume, whose session has its
//! slot, asks for none.

use std::sync::Arc;

use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;

use super::admit::census_of;
use super::{Admitted, Keeper, Slot, lock};
use crate::budget::Census;
use crate::secret::SessionId;

/// Gives the place of a session back when its future goes before the session
/// has an end of its own: at a dial that failed, and at each await of a caller
/// that drops the future. The session is then forgotten.
pub struct Place<'a, A> {
    keeper: &'a Keeper<A>,
    id: SessionId,
    /// The link that carries the session; `None` while the target is dialed.
    link: Option<Arc<Notify>>,
}

impl<'a, A> Place<'a, A> {
    /// The place of a session that the link of `done` carries.
    pub(super) fn carried(keeper: &'a Keeper<A>, id: SessionId, done: Arc<Notify>) -> Place<'a, A> {
        Place { keeper, id, link: Some(done) }
    }
}

impl<A> Drop for Place<'_, A> {
    fn drop(&mut self) {
        let left = {
            let mut slots = lock(&self.keeper.slots);
            let own = match (slots.get(&self.id), &self.link) {
                (Some(Slot::Opening { .. }), None) => true,
                (Some(Slot::Live { done, .. }), Some(link)) => Arc::ptr_eq(done, link),
                _ => false,
            };
            // The slot goes after the lock does.
            own.then(|| slots.remove(&self.id))
        };
        if left.is_some() {
            lock(&self.keeper.sessions).remove(&self.id);
            lock(&self.keeper.newest).remove(&self.id);
            lock(&self.keeper.ending).remove(&self.id);
            if let Some(link) = &self.link {
                link.notify_waiters();
            }
        }
    }
}

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// A place for the new session `id` when `budget` has room for one more of
    /// `each` bytes, with what the others hold; else what holds the budget.
    /// The place is charged once `admitted` is set, as the session is. It
    /// takes no loan back: the session has no buffer before its first link.
    /// Hold it across [`Keeper::run_new`], whose link takes the place over;
    /// a place dropped before that forgets the session.
    pub fn reserve(
        &self,
        id: SessionId,
        admitted: &Admitted,
        each: usize,
        budget: usize,
    ) -> Result<(Place<'_, A>, Census), Census> {
        let mut slots = lock(&self.slots);
        let census = census_of(&slots, each);
        if census.held.saturating_add(each) > budget {
            return Err(census);
        }
        slots.insert(id, Slot::Opening { admitted: admitted.clone() });
        Ok((Place { keeper: self, id, link: None }, census))
    }
}
