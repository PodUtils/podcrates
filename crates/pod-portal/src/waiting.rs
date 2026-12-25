//! The connections that have not shown a token: a line of its own, so that
//! they take no slot of the open connections. A full line cuts its oldest
//! connection for a new one: a flood of silent connections does not keep a
//! client out, as a client sends its request at once.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::oneshot;

pub(crate) struct Waiting {
    most: usize,
    line: Mutex<Line>,
}

#[derive(Default)]
struct Line {
    next: u64,
    cuts: BTreeMap<u64, oneshot::Sender<()>>,
}

/// The place of one connection in the line, until its drop.
pub(crate) struct Ticket {
    waiting: Arc<Waiting>,
    id: u64,
}

impl Waiting {
    pub(crate) fn new(most: usize) -> Arc<Waiting> {
        Arc::new(Waiting { most: most.max(1), line: Mutex::default() })
    }

    fn line(&self) -> MutexGuard<'_, Line> {
        self.line.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A place at the end of the line, and the signal that cuts it.
    pub(crate) fn enter(self: &Arc<Waiting>) -> (Ticket, oneshot::Receiver<()>) {
        let (cut, cuts) = oneshot::channel();
        let mut line = self.line();
        let id = line.next;
        line.next += 1;
        line.cuts.insert(id, cut);
        while line.cuts.len() > self.most
            && let Some((_, oldest)) = line.cuts.pop_first()
        {
            let _ = oldest.send(());
        }
        (Ticket { waiting: self.clone(), id }, cuts)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        self.waiting.line().cuts.remove(&self.id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_line_cuts_its_oldest_connection() {
        let waiting = Waiting::new(2);
        let (first, mut cut_first) = waiting.enter();
        let (second, mut cut_second) = waiting.enter();
        assert!(cut_first.try_recv().is_err(), "the line has room");
        let (_third, mut cut_third) = waiting.enter();
        assert_eq!(cut_first.try_recv(), Ok(()));
        drop(first);
        drop(second);
        let (_fourth, _cut) = waiting.enter();
        assert_ne!(cut_second.try_recv(), Ok(()), "a place that was given back is not cut");
        assert_ne!(cut_third.try_recv(), Ok(()));
        assert_eq!(waiting.line().cuts.len(), 2);
    }
}
