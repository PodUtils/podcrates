//! The server road of DERP (the feature `server`): a DERP server as
//! Tailscale's derper serves it with `--verify-clients`, for the node keys
//! that a list admits. It takes both of derper's forms of a connection: the
//! HTTP upgrade `Upgrade: DERP`, which tailscaled dials, and a WebSocket of
//! the subprotocol `derp`, which a client of this crate and a browser dial.
//! It answers derper's probes (`/derp/probe`, `/derp/latency-check`,
//! `/generate_204`). The paths and the closes are the contract's
//! (`pod_relay_core::contract::ts`).
//!
//! The parts:
//!
//! - [`hub`]: sans-IO. The clients that are up, one for each key; where a
//!   packet goes; the frames of the handshake; the rate of the lines of a
//!   refused key. The caller gives the time.
//! - [`http`]: sans-IO. What a request asks for, and each answer before the
//!   frames: the probes, the two forms of the 101, the refusals.
//! - [`keys`]: the list of node keys (a file, one key a line), what it
//!   admits, and the copy that a feed keeps on disk.
//! - [`feed`]: sans-IO. The rules of a feed of the list from a URL: what
//!   each answer does to the copy, what to say, when to ask again.
//! - [`feed_task`]: the feed on tokio, with the caller's HTTP fetch.
//! - [`serve`]: the road on tokio: one request, then the frames of a node
//!   until its end or a planned stop ([`DerpServer::stop`]): the restart
//!   frame, then the close `1012 relay restarting`.
//!
//! The packets are WireGuard's, sealed end to end: the server sees keys,
//! sizes and times, never a byte of a session.

pub mod feed;
pub mod feed_task;
pub mod http;
pub mod hub;
pub mod keys;
pub mod serve;

pub use feed::Feed;
pub use keys::Admission;
pub use serve::DerpServer;

/// The paths of DERP and its probes.
pub use pod_relay_core::contract::ts::path;

/// The close of a node key that the list does not admit.
pub const REFUSED_CODE: u16 = 1008;
pub const REFUSED_REASON: &str = "not authorized";
/// The close of a client's info that does not open.
pub const BAD_INFO_REASON: &str = "bad client info";
/// The close of an older connection of a key that a newer one took.
pub const DUPLICATE_REASON: &str = "duplicate login";
/// The close of a frame of DERP past its largest.
pub const TOO_LARGE_CODE: u16 = 1009;
pub const TOO_LARGE_REASON: &str = "frame too large";
/// The close of a message of text.
pub const BINARY_ONLY_CODE: u16 = 1003;
pub const BINARY_ONLY_REASON: &str = "binary frames only";
/// The close of a planned stop, after DERP's restart frame
/// ([`DerpServer::stop`]).
pub use pod_relay_core::stop::{CODE as RESTART_CODE, REASON as RESTART_REASON};

/// The kinds of the events of the server road.
pub mod event {
    /// A node key that the list does not admit.
    pub const REFUSED: &str = "derp.refused";
    /// A node key is up, or down.
    pub const UP: &str = "derp.up";
    pub const DOWN: &str = "derp.down";
    /// A new list from the feed, or a failure of the feed.
    pub const LIST: &str = "derp.list";
}

/// Whether `path` (with no query) is one that the server road serves.
pub fn serves(path: &str) -> bool {
    [path::DERP, path::PROBE, path::LATENCY_CHECK, path::GENERATE_204].contains(&path)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The closes are the contract's, so that a client reads the same words
    /// from a middleware and from the Worker.
    #[test]
    fn the_closes_are_the_contract_s() {
        let has = |code: u16, reason: &str| {
            pod_relay_core::contract::ts::CLOSES.iter().any(|c| c.code == code && c.reason == reason)
        };
        assert!(has(REFUSED_CODE, REFUSED_REASON));
        assert!(has(REFUSED_CODE, BAD_INFO_REASON));
        assert!(has(REFUSED_CODE, DUPLICATE_REASON));
        assert!(has(TOO_LARGE_CODE, TOO_LARGE_REASON));
        assert!(has(BINARY_ONLY_CODE, BINARY_ONLY_REASON));
    }

    #[test]
    fn the_road_serves_derp_and_its_three_probes_alone() {
        for path in ["/derp", "/derp/probe", "/derp/latency-check", "/generate_204"] {
            assert!(serves(path), "{path}");
        }
        for path in ["/", "/derp/", "/health", "/derpmap.json", "/relay"] {
            assert!(!serves(path), "{path}");
        }
    }
}
