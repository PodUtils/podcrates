//! The word of a node's caller that its admission can give other answers now,
//! as when the owner removes a member of the net. What serves the open
//! sessions listens to it and asks the admission again: the end-to-end
//! channel for its session (`pod_e2e::ends::Node::door`), and a road with an
//! admission of its own for its connections and its sessions
//! (`pod_iroh::far::serve_kept`).

use std::sync::Arc;

use tokio::sync::watch;

/// The door of a process, which each of its nodes and roads shares: what has
/// a door of its own hears nothing of a change. So the type has no default,
/// and each caller must name its door.
pub struct Door {
    changes: watch::Sender<()>,
}

impl Door {
    /// The one door of a process.
    pub fn new() -> Arc<Door> {
        Arc::new(Door { changes: watch::channel(()).0 })
    }

    /// Each listener asks its admission again, on its own task: the call
    /// waits for nothing, and it can come from each thread. Changes that come
    /// together can give one question. Call it once the admission gives the
    /// new answer, and never from inside the admission.
    ///
    /// The result is how many listen: each open session of a node is one, and
    /// a road of its own admission has more. A count below the open sessions
    /// of the process shows a node that has another door; a higher one does
    /// not prove that each node shares this one.
    pub fn changed(&self) -> usize {
        let listening = self.changes.receiver_count();
        self.changes.send_replace(());
        listening
    }

    /// The changes from now on. Take them before the first question to the
    /// admission, so that a change that comes after the answer is not lost.
    pub fn changes(&self) -> Changes {
        Changes(self.changes.subscribe())
    }
}

/// The changes of a [`Door`] that a listener did not hear yet.
pub struct Changes(watch::Receiver<()>);

impl Changes {
    /// Wait for the next change; one that came since the last call counts.
    /// It never ends when the door is gone, as no change can come then. A
    /// call that is dropped takes no change.
    pub async fn next(&mut self) {
        if self.0.changed().await.is_err() {
            std::future::pending().await
        }
    }

    /// Whether a change came that [`Changes::next`] did not give yet.
    pub fn came(&self) -> bool {
        self.0.has_changed().unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_change_that_came_before_the_wait_is_heard_once() {
        let door = Door::new();
        let (mut first, second) = (door.changes(), door.changes());
        assert!(!first.came());
        assert_eq!(door.changed(), 2, "both listen");
        door.changed();
        assert!(first.came() && second.came());
        first.next().await;
        assert!(!first.came(), "two changes together are one");
        assert!(!door.changes().came(), "a change from before the listener");
        drop((second, door));
        let none = tokio::time::timeout(std::time::Duration::from_millis(1), first.next()).await;
        assert!(none.is_err(), "a door that is gone gave a change");
    }
}
