//! The planned stop of a middleware's daemon (SIGTERM of its unit, or the
//! end of its command): each session of each road hears of the stop in the
//! words of its road, which its client tells apart from a lost link, and
//! connects again after. A WebSocket gets one Close, RFC 6455's "Service
//! Restart"; a DERP client gets DERP's restart frame first; a session of the
//! HTTP road answers its next request with the same close (`410`,
//! `X-Close`). The stop waits [`WAIT_MS`] at most for each session to end,
//! well within the `TimeoutStopSec` of a unit.

/// The code of the Close of a planned stop.
pub const CODE: u16 = 1012;
/// The reason of the Close of a planned stop.
pub const REASON: &str = "relay restarting";
/// The whole wait of a planned stop for its sessions to end.
pub const WAIT_MS: u64 = 3_000;

/// DERP's restart frame (`FrameRestarting`, `0x15`): when a client connects
/// again, and how long it tries. derper sends no such frame; these values
/// cover the wait of the old process and the start of the new one.
pub mod derp {
    /// How long a client waits before it connects again.
    pub const RECONNECT_MS: u32 = 1_000;
    /// How long a client tries to connect again before it takes the stop
    /// as a failure: "a few seconds" at most, as DERP's protocol asks.
    pub const TRY_MS: u32 = 5_000;
}

// The reason fits a Close, and a client tries past the end of the old process.
const _: () = assert!(REASON.len() <= crate::contract::ssh::reverse::CLOSE_REASON_MAX_BYTES);
const _: () = assert!((derp::RECONNECT_MS + derp::TRY_MS) as u64 > WAIT_MS);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_planned_stop_closes_with_the_service_restart_of_rfc_6455() {
        assert_eq!((CODE, REASON), (1012, "relay restarting"));
    }
}
