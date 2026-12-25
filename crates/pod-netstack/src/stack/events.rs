use std::sync::Weak;

use super::*;

/// The stream of events of a stack, made when the caller takes it
/// ([`NetStack::take_events`]). A stack whose events nobody takes keeps none:
/// each connection has two events and each datagram has one, so a queue that
/// nobody reads grows for as long as the stack runs.
#[derive(Debug, Default)]
pub(super) struct Events(Arc<Slot>);

type Slot = OnceLock<mpsc::UnboundedSender<StackEvent>>;

impl Events {
    /// The place where the handle of the stack makes the stream. It is weak,
    /// so that the stream ends with the reactor.
    pub(super) fn door(&self) -> EventsDoor {
        EventsDoor(Arc::downgrade(&self.0))
    }

    pub(super) fn send(&self, event: StackEvent) {
        if let Some(tx) = self.0.get() {
            let _ = tx.send(event);
        }
    }
}

/// The side of [`Events`] at the handle of the stack.
#[derive(Debug)]
pub(super) struct EventsDoor(Weak<Slot>);

impl EventsDoor {
    /// The stream from now on: `None` for a second one, and when the reactor
    /// ended.
    pub(super) fn open(&self) -> Option<mpsc::UnboundedReceiver<StackEvent>> {
        let slot = self.0.upgrade()?;
        let (tx, rx) = mpsc::unbounded_channel();
        slot.set(tx).ok().map(|()| rx)
    }
}
