//! The end of a kept session by the word of the far end's caller, as when
//! the node lets the key of its client in no more.

use super::*;

impl<A> Keeper<A>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
{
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
            let target = {
                let mut slots = lock(&self.slots);
                // A session with no slot whose id the handshake still knows is
                // one whose target opens.
                if !slots.contains_key(id) && !lock(&self.sessions).contains(id) {
                    return stopping;
                }
                match slots.remove(id) {
                    Some(Slot::Idle { app, until, .. }) => {
                        lock(&self.sessions).detach(id);
                        slots.insert(*id, Slot::Closed { until, reason: reason.to_string() });
                        Some(app)
                    }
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
                        None
                    }
                }
            };
            if let Some(mut target) = target {
                let _ = target.shutdown().await;
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(STOP_CHECK).await;
        }
    }
}
