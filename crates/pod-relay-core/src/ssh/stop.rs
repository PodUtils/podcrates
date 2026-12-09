//! The planned stop of the relay role (SIGTERM of its unit, or the end of
//! its command): each WebSocket of the role gets one Close, RFC 6455's
//! "Service Restart", which its client tells apart from a lost link and
//! connects again after. The forward road, the resumable layer, the mailbox
//! and the reverse road close their sockets so; a reverse socket gets the
//! frames that wait for it first, for [`GRACE_MS`]. The stop waits
//! [`WAIT_MS`] at most for each socket to end at its peer's answer, well
//! within the `TimeoutStopSec` of a unit.

/// The code of the Close of a planned stop.
pub const CODE: u16 = 1012;
/// The reason of the Close of a planned stop.
pub const REASON: &str = "relay restarting";
/// How long a reverse socket's queued frames go out before its Close; past
/// it, the Close goes before them.
pub const GRACE_MS: u64 = 1_000;
/// The whole wait of a planned stop for its sockets to end.
pub const WAIT_MS: u64 = 3_000;

// The grace is a part of the wait, and the reason fits a Close.
const _: () = assert!(GRACE_MS < WAIT_MS);
const _: () = assert!(REASON.len() <= crate::contract::ssh::reverse::CLOSE_REASON_MAX_BYTES);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_stop_closes_with_the_service_restart_of_rfc_6455() {
        assert_eq!((CODE, REASON), (1012, "relay restarting"));
    }
}
