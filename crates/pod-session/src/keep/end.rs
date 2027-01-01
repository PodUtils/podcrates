//! The end of a kept session by the word of the far end's caller, as when
//! the node lets the key of its client in no more.

use super::*;

/// The most ids of ended sessions: logins that end in a row take no more memory.
const IDS: usize = 4096;

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
    /// The session after a resume that asked for bytes that this side does not keep. It
    /// waits for the next one where that one was `late`. An offset that this side
    /// never sent ends it: a client that leaves says so over any road.
    pub(super) async fn waits_or_ends(&self, id: SessionId, mut app: A, carry: Carry, admitted: Admitted, late: bool) {
        if late {
            return self.idle(id, app, carry, admitted);
        }
        lock(&self.slots).remove(&id);
        self.forget(&id);
        let _ = app.shutdown().await;
    }

    /// End the session `id`: its link stops as for a resume, its target is
    /// shut, and its buffer goes. From the call on, no resume takes the
    /// session. Its id stays until the deadline, so a resume hears the `CLOSE`
    /// with `reason`, and gets no byte. `false` when the session was gone, or
    /// when its link did not stop, or its target did not open, in 10 s: it
    /// then ends as soon as that comes.
    pub async fn end(&self, id: &SessionId, reason: &str) -> bool {
        let deadline = Instant::now() + STOP_WAIT;
        let mut stopping = false;
        loop {
            if let Some(mut target) = self.end_waiting(id, reason) {
                let _ = target.shutdown().await;
                return true;
            }
            {
                let mut slots = lock(&self.slots);
                // A session with no slot whose id the handshake still knows is
                // one whose target opens.
                if !slots.contains_key(id) && !lock(&self.sessions).contains(id) {
                    return stopping;
                }
                match slots.remove(id) {
                    Some(closed @ Slot::Closed { .. }) => {
                        slots.insert(*id, closed);
                        return stopping;
                    }
                    other => {
                        lock(&self.ending).insert(*id, reason.to_string());
                        if let Some(slot) = other {
                            if let Slot::Live { watch, .. } = &slot {
                                watch.stop.notify_one();
                                stopping = true;
                            }
                            slots.insert(*id, slot);
                        }
                    }
                }
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(STOP_CHECK).await;
        }
    }

    /// End the session `id` when no link carries it, and no other one: its target, for
    /// the caller to drop. `None` for a session whose client is back, which goes on.
    /// The id stays as after [`Keeper::end`].
    pub fn end_waiting(&self, id: &SessionId, reason: &str) -> Option<A> {
        self.room_for_an_id();
        let mut slots = lock(&self.slots);
        let (app, until) = match slots.remove(id)? {
            Slot::Idle { app, until, .. } => (app, until),
            other => {
                slots.insert(*id, other);
                return None;
            }
        };
        lock(&self.sessions).detach(id);
        slots.insert(*id, Slot::Closed { until, reason: reason.to_string() });
        Some(app)
    }

    /// Forget the id that waits for the shortest time yet, where there are [`IDS`].
    pub(super) fn room_for_an_id(&self) {
        let oldest = {
            let mut slots = lock(&self.slots);
            let closed = slots.iter().filter(|(_, slot)| matches!(slot, Slot::Closed { .. }));
            let ids: Vec<_> = closed.map(|(id, slot)| (slot.until(), *id)).collect();
            if ids.len() < IDS {
                return;
            }
            let oldest = ids.iter().min_by_key(|(until, _)| *until).map(|(_, id)| *id);
            oldest.inspect(|id| drop(slots.remove(id)))
        };
        if let Some(id) = oldest {
            self.forget(&id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Secret;

    /// The newest ones stay: a client comes back soon.
    #[tokio::test(start_paused = true)]
    async fn the_ids_of_ended_sessions_have_a_bound() {
        let keeper = Keeper::<tokio::io::DuplexStream>::new(Duration::from_secs(3600));
        let id = |n: usize| SessionId((n as u128).to_be_bytes());
        for n in 0..IDS + 10 {
            lock(&keeper.sessions).insert(id(n), Secret::from_bytes([7; 32]));
            keeper.keep_id_alone(id(n), tokio::io::duplex(1).0, admitted_at_once(), String::new()).await;
            tokio::time::advance(Duration::from_millis(1)).await;
        }
        assert_eq!((keeper.closed(), lock(&keeper.sessions).len()), (IDS, IDS));
        assert!(lock(&keeper.sessions).contains(&id(IDS + 9)) && !lock(&keeper.sessions).contains(&id(9)));
    }

    /// A session that waits for its client, as after a lost link.
    fn waits(keeper: &Keeper<tokio::io::DuplexStream>, id: SessionId) {
        lock(&keeper.sessions).insert(id, Secret::from_bytes([7; 32]));
        keeper.idle(id, tokio::io::duplex(1).0, Carry::new(Link::new(0, 0)), admitted_at_once());
    }

    /// Sessions that the caller ends leave no more ids than those that ended.
    #[tokio::test(start_paused = true)]
    async fn the_ids_of_sessions_that_the_caller_ends_have_the_same_bound() {
        let keeper = Keeper::new(Duration::from_secs(3600));
        for n in 0..IDS + 10 {
            let id = SessionId((n as u128).to_be_bytes());
            waits(&keeper, id);
            assert!(keeper.end(&id, "no more").await);
        }
        assert_eq!((keeper.closed(), lock(&keeper.sessions).len()), (IDS, IDS));
    }

    /// The client is back at the moment when its session would end: nothing stops its
    /// link, and no later end of the link is the end of the session.
    #[tokio::test]
    async fn a_session_whose_client_is_back_does_not_end_as_one_that_waits() {
        let (keeper, id) = (Keeper::new(Duration::from_secs(3600)), SessionId([1; 16]));
        waits(&keeper, id);
        let (watch, state) = (Arc::new(Watch::far_end()), Arc::new(Mutex::new(Link::new(0, 0))));
        let live =
            Slot::Live { watch: watch.clone(), done: Arc::default(), state, admitted: admitted_at_once(), number: 1 };
        let waited = lock(&keeper.slots).insert(id, live);
        assert!(keeper.end_waiting(&id, "no more").is_none() && lock(&keeper.ending).is_empty());
        assert!(tokio::time::timeout(Duration::ZERO, watch.stop.notified()).await.is_err(), "the link goes on");
        lock(&keeper.slots).extend(waited.map(|slot| (id, slot)));
        assert!(keeper.end_waiting(&id, "no more").is_some());
        assert_eq!((keeper.kept(), keeper.closed()), (0, 1));
    }
}
