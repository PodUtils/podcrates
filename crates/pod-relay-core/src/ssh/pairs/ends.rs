//! The end of a pair, which closes its sockets, and the guard of a planned
//! stop.

use std::sync::atomic::{AtomicBool, Ordering};

use super::{Pair, Pairs, Sockets, lock};

impl<S: Sockets> Pair<S> {
    /// End the pair, which the table has no more: each of its sockets gets
    /// `code` and `why`, and none joins it again. Whether a node was joined,
    /// and the sessions that it had.
    pub(super) fn shut(&self, code: u16, why: &str) -> (bool, usize) {
        let mut state = self.lock();
        state.ended = true;
        let taken = state.sockets.take();
        drop(state);
        S::close(taken, code, why)
    }
}

impl<S: Sockets> Pairs<S> {
    /// End each pair that expired at `now_ms`, which makes its place free.
    pub(super) fn end_expired(&self, now_ms: u64) {
        let expired: Vec<_> = {
            let mut map = lock(&self.map);
            let names: Vec<_> = map.values().filter(|p| p.expires_ms() <= now_ms).map(|p| p.name.clone()).collect();
            names.iter().filter_map(|name| map.remove(name)).collect()
        };
        for pair in expired {
            pair.shut(1001, "pair expired");
        }
    }

    /// No socket joins until the guard ends: a planned stop's.
    pub fn hold_joins(&self) -> Stopping<'_> {
        self.stopping.store(true, Ordering::SeqCst);
        Stopping(&self.stopping)
    }

    /// Whether a planned stop runs, so that a socket must not join.
    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }
}

/// While it lives, no socket joins a pair of the role; its end lets them in
/// again, also when the stop that held it was dropped half way.
pub struct Stopping<'a>(&'a AtomicBool);

impl Drop for Stopping<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}
