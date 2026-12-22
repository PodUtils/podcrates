//! The two legs of a session (PodUtils/podnet issues 76 and 126): the
//! direct path (the dial of [`crate::Way`]) and a relay of the caller (a
//! second dial, podnet's WebSocket relay of `pod-relay`). The direct path
//! starts first; the relay starts after a delay, or at once when the direct
//! path failed; the first session that opens wins
//! ([`crate::Warp::open_session`]). When the direct path failed because a
//! middlebox terminates TLS and the relay won, later sessions within
//! [`LEG_TTL`] skip the direct path and dial the relay at once.
//!
//! The leg that worked is a value of the caller: [`relay_first_from`] and
//! [`leg_state_from`] read the text of a leg file (podnet's `warp-leg.json`),
//! and [`leg_text`] and [`leg_text_with`] write it. The file is the caller's.

use std::sync::Arc;
use std::time::Duration;

use pod_core::Dial;
use serde::{Deserialize, Serialize};
use tokio::time::Instant;

use crate::session::Meter;

/// The delay of the relay after the start of the direct path.
pub const RELAY_DELAY: Duration = Duration::from_secs(3);

/// The delay of the relay when the relay worked last: a direct path that
/// works opens in less.
pub const RELAY_DELAY_KNOWN: Duration = Duration::from_millis(500);

/// A leg in a leg file is used for this time.
pub const LEG_TTL: Duration = Duration::from_secs(6 * 3600);

/// The value of `"direct"` in a leg file when the direct path is skipped.
pub const DIRECT_STOPPED: &str = "stopped";

/// The value of `"because"` in a leg file when a middlebox stopped the direct
/// path.
pub const DIRECT_STOPPED_MIDDLEBOX: &str = "middlebox";

/// The leg of a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leg {
    /// The dial of [`crate::Way`].
    Direct,
    /// The dial of [`Relay`].
    Relay,
}

impl Leg {
    /// The word of the leg in a leg file.
    pub fn as_str(self) -> &'static str {
        match self {
            Leg::Direct => "direct",
            Leg::Relay => "relay",
        }
    }
}

/// The state read from a leg file for one relay at one time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LegState {
    /// The relay worked recently: its delay is short.
    pub relay_first: bool,
    /// The direct path failed for a middlebox while the relay worked: skip the
    /// direct path for the remaining TTL.
    pub direct_stopped: bool,
    /// The remaining TTL of `direct_stopped`, when active.
    pub direct_stopped_remaining: Option<Duration>,
}

/// The relay leg of a session: the caller's dial through its relay.
#[derive(Clone)]
pub struct Relay {
    /// The dial through the relay. A session through it goes to the same
    /// front doors, with the TLS settings of [`crate::Way`].
    pub dial: Arc<dyn Dial>,
    /// The name of the relay in a leg file (podnet: the URL of the relay).
    pub name: String,
    /// The meter of a stream of the relay: its budget goes to the session
    /// ([`crate::MasqueSession::relay_budget`]) and to the
    /// [`crate::WarpNet`] over it ([`crate::WarpNet::renew_due`]). None:
    /// no budget.
    pub meter: Option<Meter>,
    /// The note of a stream of the relay ([`crate::session::Note`]): the
    /// session over the stream keeps it ([`crate::WarpNet::note`]).
    pub note: Option<crate::session::Note>,
    /// The delay of the relay after the start of the direct path.
    pub delay: Duration,
    /// The delay when the relay worked last ([`crate::Warp::relay_first`]).
    pub delay_known: Duration,
}

impl Relay {
    /// The relay of `dial` named `name`, with no meter, [`RELAY_DELAY`] and
    /// [`RELAY_DELAY_KNOWN`].
    pub fn new(dial: Arc<dyn Dial>, name: impl Into<String>) -> Relay {
        Relay { dial, name: name.into(), meter: None, note: None, delay: RELAY_DELAY, delay_known: RELAY_DELAY_KNOWN }
    }

    /// The delay of the relay: [`Relay::delay_known`] when the relay worked
    /// last, else [`Relay::delay`].
    pub fn delay_for(&self, relay_first: bool) -> Duration {
        if relay_first { self.delay_known } else { self.delay }
    }
}

impl std::fmt::Debug for Relay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Relay")
            .field("dial", &self.dial.label())
            .field("name", &self.name)
            .field("meter", &self.meter.is_some())
            .field("delay", &self.delay)
            .field("delay_known", &self.delay_known)
            .finish()
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LegDoc {
    leg: String,
    at: u64,
    relay: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    direct: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    because: Option<String>,
}

/// Read the leg state from `text` at `now` (Unix seconds) for `relay`.
/// An old entry (past [`LEG_TTL`]), another relay, an entry of the future or a
/// bad text gives [`LegState::default`]. Older files with no `direct` field
/// read with `direct_stopped: false`.
pub fn leg_state_from(text: &str, now: u64, relay: &str) -> LegState {
    let Ok(doc) = serde_json::from_str::<LegDoc>(text) else {
        return LegState::default();
    };
    if doc.leg != Leg::Relay.as_str() || doc.relay != relay || doc.at > now {
        return LegState::default();
    }
    let age = now - doc.at;
    let ttl = LEG_TTL.as_secs();
    if age >= ttl {
        return LegState::default();
    }
    let stopped = doc.direct.as_deref() == Some(DIRECT_STOPPED);
    let remaining = stopped.then(|| Duration::from_secs(ttl - age));
    LegState { relay_first: true, direct_stopped: stopped, direct_stopped_remaining: remaining }
}

/// True when the text of a leg file says that the relay `relay` worked
/// less than [`LEG_TTL`] before `now` (Unix seconds) (PodUtils/podnet issue
/// 126). An old entry, another relay, an entry of the future or a bad text
/// is false.
pub fn relay_first_from(text: &str, now: u64, relay: &str) -> bool {
    leg_state_from(text, now, relay).relay_first
}

/// True when the text of a leg file says that the direct path was stopped for
/// `relay` less than [`LEG_TTL`] before `now` (Unix seconds).
pub fn direct_stopped_from(text: &str, now: u64, relay: &str) -> bool {
    leg_state_from(text, now, relay).direct_stopped
}

/// The text of a leg file: `leg` worked at `now` (Unix seconds) with the
/// relay `relay` (podnet's `warp-leg.json`).
pub fn leg_text(leg: Leg, now: u64, relay: &str) -> String {
    leg_text_with(leg, now, relay, false)
}

/// [`leg_text`], marking the direct path stopped for a middlebox when
/// `direct_stopped` is true and `leg` is [`Leg::Relay`].
pub fn leg_text_with(leg: Leg, now: u64, relay: &str, direct_stopped: bool) -> String {
    let (direct, because) = if direct_stopped && leg == Leg::Relay {
        (Some(DIRECT_STOPPED.to_string()), Some(DIRECT_STOPPED_MIDDLEBOX.to_string()))
    } else {
        (None, None)
    };
    let doc = LegDoc { leg: leg.as_str().to_string(), at: now, relay: relay.to_string(), direct, because };
    serde_json::to_string(&doc).expect("LegDoc serializes")
}

/// The state of the legs of a [`crate::Warp`].
#[derive(Debug, Default)]
pub(crate) struct Legs {
    /// The relay worked last: its delay is short.
    pub(crate) relay_first: bool,
    /// When set and in the future, skip the direct path because a middlebox
    /// terminated TLS while the relay worked.
    pub(crate) direct_stopped_until: Option<Instant>,
    /// The leg of the last session.
    pub(crate) last: Option<Leg>,
    /// The leg for the leg file, after a session that changed the persisted
    /// leg state.
    pub(crate) change: Option<Leg>,
}

impl Legs {
    /// True when the direct path is currently skipped within [`LEG_TTL`].
    pub(crate) fn direct_stopped(&self) -> bool {
        self.direct_stopped_until.is_some_and(|until| Instant::now() < until)
    }

    /// Note that `leg` opened a session.
    pub(crate) fn won(&mut self, leg: Leg) {
        self.last = Some(leg);
        let relay_first = leg == Leg::Relay;
        let cleared_stop = !relay_first && self.direct_stopped_until.take().is_some();
        if relay_first != self.relay_first || cleared_stop {
            self.relay_first = relay_first;
            self.change = Some(leg);
        }
    }

    /// Note that the relay opened a session after the direct path failed due
    /// to a middlebox: stop trying the direct path for [`LEG_TTL`].
    pub(crate) fn won_relay_after_middlebox(&mut self) {
        let was_stopped = self.direct_stopped();
        self.last = Some(Leg::Relay);
        self.direct_stopped_until = Some(Instant::now() + LEG_TTL);
        if !self.relay_first || !was_stopped {
            self.relay_first = true;
            self.change = Some(Leg::Relay);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // PodUtils/podnet issue 126: a relay that worked in the last hours goes
    // first; an old entry, another relay or a bad file does not.
    #[test]
    fn the_leg_file_puts_a_recent_relay_first() {
        let relay = "https://relay.example";
        let doc = |leg: &str, at: u64, r: &str| serde_json::json!({"leg": leg, "at": at, "relay": r}).to_string();
        let now = 1_800_000_000;
        assert!(relay_first_from(&doc("relay", now - 60, relay), now, relay));
        assert!(!relay_first_from(&doc("direct", now - 60, relay), now, relay));
        assert!(!relay_first_from(&doc("relay", now - 7 * 3600, relay), now, relay));
        assert!(!relay_first_from(&doc("relay", now - 60, "https://other"), now, relay));
        assert!(!relay_first_from(&doc("relay", now + 60, relay), now, relay));
        assert!(!relay_first_from("not json", now, relay));
    }

    // The text that `leg_text` writes reads back, in podnet's form.
    #[test]
    fn the_leg_text_reads_back() {
        let relay = "https://relay.example";
        let now = 1_800_000_000;
        assert!(relay_first_from(&leg_text(Leg::Relay, now - 5, relay), now, relay));
        assert!(!direct_stopped_from(&leg_text(Leg::Relay, now - 5, relay), now, relay));
        assert!(!relay_first_from(&leg_text(Leg::Direct, now - 5, relay), now, relay));
        assert!(!relay_first_from(&leg_text(Leg::Relay, now - LEG_TTL.as_secs(), relay), now, relay));
        let doc: serde_json::Value = serde_json::from_str(&leg_text(Leg::Relay, now, relay)).unwrap();
        assert_eq!(doc, serde_json::json!({"leg": "relay", "at": now, "relay": relay}));
    }

    // A leg file with direct stopped reads back with remaining TTL, expires at
    // LEG_TTL, and legacy files without the direct field deserialize cleanly.
    #[test]
    fn the_leg_file_keeps_and_expires_direct_stopped_state() {
        let relay = "https://relay.example";
        let now = 1_800_000_000;
        let stopped = leg_text_with(Leg::Relay, now - 60, relay, true);
        let doc: serde_json::Value = serde_json::from_str(&stopped).unwrap();
        assert_eq!(
            doc,
            serde_json::json!({"leg": "relay", "at": now - 60, "relay": relay, "direct": "stopped", "because": "middlebox"})
        );
        let state = leg_state_from(&stopped, now, relay);
        assert!(state.relay_first);
        assert!(state.direct_stopped);
        assert_eq!(state.direct_stopped_remaining, Some(Duration::from_secs(LEG_TTL.as_secs() - 60)));
        assert!(direct_stopped_from(&stopped, now, relay));
        assert!(!direct_stopped_from(&stopped, now + LEG_TTL.as_secs(), relay));
        assert!(!direct_stopped_from(&stopped, now, "https://other"));
        // Legacy format without direct/because deserializes cleanly.
        let legacy = r#"{"leg":"relay","at":1799999940,"relay":"https://relay.example"}"#;
        let state = leg_state_from(legacy, now, relay);
        assert_eq!(state, LegState { relay_first: true, direct_stopped: false, direct_stopped_remaining: None });
        // Direct leg never writes direct: stopped.
        let direct = leg_text_with(Leg::Direct, now, relay, true);
        let doc: serde_json::Value = serde_json::from_str(&direct).unwrap();
        assert_eq!(doc, serde_json::json!({"leg": "direct", "at": now, "relay": relay}));
    }

    // The leg file changes only when the order of the legs changes, as
    // podnet writes it.
    #[test]
    fn a_change_of_the_order_is_kept_for_the_leg_file() {
        let mut legs = Legs::default();
        legs.won(Leg::Direct);
        assert_eq!((legs.last, legs.change, legs.relay_first), (Some(Leg::Direct), None, false));
        legs.won(Leg::Relay);
        assert_eq!((legs.change.take(), legs.relay_first), (Some(Leg::Relay), true));
        legs.won(Leg::Relay);
        assert_eq!(legs.change, None);
        legs.won(Leg::Direct);
        assert_eq!((legs.change, legs.relay_first), (Some(Leg::Direct), false));
    }

    #[tokio::test(start_paused = true)]
    async fn middlebox_stop_marks_change_and_expires_after_ttl() {
        let mut legs = Legs::default();
        legs.won(Leg::Relay);
        assert_eq!(legs.change.take(), Some(Leg::Relay));
        assert!(!legs.direct_stopped());
        legs.won_relay_after_middlebox();
        assert!(legs.direct_stopped());
        assert_eq!(legs.change.take(), Some(Leg::Relay), "transition to direct_stopped persists");
        legs.won_relay_after_middlebox();
        assert_eq!(legs.change, None, "already stopped");
        tokio::time::advance(LEG_TTL).await;
        assert!(!legs.direct_stopped(), "expires at LEG_TTL");
    }

    #[test]
    fn the_delays_of_the_relay() {
        assert_eq!((RELAY_DELAY, RELAY_DELAY_KNOWN), (Duration::from_secs(3), Duration::from_millis(500)));
    }
}
