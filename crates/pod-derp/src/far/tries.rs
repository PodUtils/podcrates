//! The tries of a node to connect to its home, with no I/O. A failed try
//! counts toward a move ([`super::MOVE_AFTER`]), and the wait before the
//! next try grows by the backoff (`pod_core::backoff`). After DERP's restart
//! frame, the node waits the time that the server names, then tries again
//! each [`RESTART_STEP`], and no failed try counts, until the server's time
//! to try ends: a home that restarts comes back, and its node stays.

use std::time::Duration;

use tokio::time::Instant;

use super::MOVE_AFTER;
use crate::conn::Restart;

/// The wait between two tries within the server's time to try, which DERP
/// leaves open.
pub const RESTART_STEP: Duration = Duration::from_millis(250);
/// The most of each value of a restart frame that a node takes: a server
/// that names more holds its nodes no longer than this.
pub const RESTART_MOST: Duration = Duration::from_secs(30);

/// The count of a node's failed tries, and its waits.
#[derive(Debug, Default)]
pub struct Tries {
    /// The tries of the backoff since the last connection.
    retry: u32,
    /// The failed tries that count toward a move, in a row.
    failed: u32,
    /// The end of the server's time to try, after its restart frame.
    until: Option<Instant>,
}

impl Tries {
    /// A connection is up: no count, no restart.
    pub fn online(&mut self) {
        *self = Tries::default();
    }

    /// The connection ended at `now`, of `restart` when the server sent its
    /// restart frame: then the wait before the next try.
    pub fn ended(&mut self, restart: Option<Restart>, now: Instant) -> Option<Duration> {
        let restart = restart?;
        let wait = restart.reconnect.min(RESTART_MOST);
        self.until = Some(now + wait + restart.try_for.min(RESTART_MOST));
        Some(wait)
    }

    /// A try that started at `at` failed. Whether it counts toward a move:
    /// not within the server's time to try.
    pub fn failed(&mut self, at: Instant) -> bool {
        if self.restarting(at) {
            return false;
        }
        self.until = None;
        self.failed = self.failed.saturating_add(1);
        true
    }

    /// Whether the node moves to another server of its list.
    pub fn must_move(&self) -> bool {
        self.failed >= MOVE_AFTER
    }

    /// The wait at `now` before the next try: [`RESTART_STEP`] within the
    /// server's time to try, else the next wait of the backoff.
    pub fn wait(&mut self, now: Instant) -> Duration {
        if self.restarting(now) {
            return RESTART_STEP;
        }
        self.retry = self.retry.saturating_add(1);
        pod_core::backoff::backoff(self.retry)
    }

    /// Whether `at` is within the server's time to try.
    pub fn restarting(&self, at: Instant) -> bool {
        self.until.is_some_and(|until| at < until)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SECOND: Duration = Duration::from_secs(1);

    fn restart(reconnect: u64, try_for: u64) -> Option<Restart> {
        Some(Restart { reconnect: SECOND * reconnect as u32, try_for: SECOND * try_for as u32 })
    }

    #[test]
    fn a_lost_link_counts_each_failed_try_and_backs_off() {
        let (mut tries, now) = (Tries::default(), Instant::now());
        assert_eq!(tries.ended(None, now), None, "no restart frame, no wait of the server's");
        for _ in 0..MOVE_AFTER {
            assert!(!tries.must_move());
            assert!(tries.failed(now));
            let wait = tries.wait(now);
            assert!(wait >= SECOND / 2, "the backoff, not the step of a restart: {wait:?}");
        }
        assert!(tries.must_move());
    }

    #[test]
    fn after_the_restart_frame_no_try_counts_until_the_server_s_time_to_try_ends() {
        let (mut tries, now) = (Tries::default(), Instant::now());
        assert_eq!(tries.ended(restart(1, 5), now), Some(SECOND), "the wait that the server names");
        let mut at = now + SECOND;
        while at < now + SECOND * 6 {
            assert!(!tries.failed(at), "a try within the server's time does not count");
            assert_eq!(tries.wait(at), RESTART_STEP);
            at += RESTART_STEP;
        }
        assert!(!tries.must_move(), "a home that restarts keeps its node");
        for _ in 0..MOVE_AFTER {
            assert!(tries.failed(at), "past the server's time, each failure counts");
            assert!(tries.wait(at) >= SECOND / 2, "and the backoff runs again from its first wait");
        }
        assert!(tries.must_move());
        tries.online();
        assert!(!tries.must_move(), "a connection clears the count");
        assert!(tries.failed(at) && !tries.must_move(), "and the server's time to try");
    }

    #[test]
    fn a_server_s_values_are_taken_up_to_their_limit() {
        let (mut tries, now) = (Tries::default(), Instant::now());
        let wait = tries.ended(restart(3600, 3600), now);
        assert_eq!(wait, Some(RESTART_MOST));
        assert!(!tries.failed(now + RESTART_MOST * 2 - SECOND));
        assert!(tries.failed(now + RESTART_MOST * 2), "the server's time to try ends at its limit");
    }
}
