//! The pure part of the forward road in the resumable layer
//! (`/v1/layer/<host>/<port>`): the room of a new session within the budget
//! of replay buffers, the words of a refusal for the budget, and the offer
//! of the road in `forward` of `/relays.json`. The sessions, their links and
//! their targets are the caller's (`pod-relay-serve` keeps them with
//! `pod-session`).
//!
//! A new session is let in before its `ACCEPT`. The budget counts the
//! sessions that the caller keeps, and the sessions let in whose target is
//! not dialed yet ([`Admission`]), so that new sessions at once do not pass
//! the budget together.

use serde_json::{Value, json};

/// The replay memory of the road's sessions in all: 64 sessions of the
/// default buffer of 4 MiB at once, four times a node's, as a relay's host
/// serves more clients than a cage.
pub const BUDGET: usize = 256 << 20;

/// What changes the budget, at the end of each refusal.
pub const CHANGES: &str = "--resume-budget and --resume-deadline of podrelay serve change it";

/// The new sessions let in whose target is not dialed yet.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Admission {
    waiting: usize,
}

impl Admission {
    /// Room for one more new session of `each` bytes within `budget`, the
    /// sessions that the caller keeps holding `held` bytes: `Ok` counts it
    /// until [`Admission::release`]. `Err` holds the bytes that hold the
    /// budget, the sessions let in before counted; a refused session counts
    /// nothing.
    pub fn reserve(&mut self, held: usize, each: usize, budget: usize) -> Result<(), usize> {
        let held = held.saturating_add(self.waiting.saturating_mul(each));
        if held.saturating_add(each) <= budget {
            self.waiting += 1;
            return Ok(());
        }
        Err(held)
    }

    /// A session let in is kept by the caller, or ended: it counts no more.
    pub fn release(&mut self) {
        self.waiting = self.waiting.saturating_sub(1);
    }

    /// The sessions let in whose target is not dialed yet.
    pub fn waiting(&self) -> usize {
        self.waiting
    }
}

/// The refusal of a new session that `budget` has no room for: the
/// `sessions` that hold it, `holders` in the words of the layer (how many
/// have a link, how many wait for their client), and how its owner changes
/// it. A client then takes `/connect/`, with no resume.
pub fn refusal(sessions: usize, budget: usize, holders: &str) -> String {
    if budget == 0 {
        return format!("this relay keeps no resumable session (--resume-budget 0); {CHANGES}");
    }
    format!(
        "this relay keeps {sessions} resumable session{} ({} MiB of replay buffers): {holders}; {CHANGES}",
        if sessions == 1 { "" } else { "s" },
        budget >> 20,
    )
}

/// `forward` of `/relays.json`: `layer`, whether a new session of `each`
/// bytes can have room within `budget` at all; `host`, the name of this
/// process for each link of a session (`HOST` or `HOST:PORT`), or null; and
/// `quic`, the UDP port of the road's QUIC, where it serves QUIC.
pub fn offer(budget: usize, each: usize, host: Option<&str>, quic: Option<u16>) -> Value {
    let mut offer = json!({ "layer": budget >= each, "host": host });
    if let Some(port) = quic {
        offer["quic"] = port.into();
    }
    offer
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    #[test]
    fn a_refusal_for_the_budget_names_what_holds_it_and_how_its_owner_changes_it() {
        let holders = "60 with a link, 4 waiting for their client, the first of them for 1 min 30 s more";
        let words = refusal(64, BUDGET, holders);
        let head = "this relay keeps 64 resumable sessions (256 MiB of replay buffers): 60 with a link,";
        assert!(words.starts_with(head), "{words}");
        assert!(words.contains("4 waiting for their client, the first of them for 1 min 30 s more"), "{words}");
        assert!(words.ends_with("--resume-budget and --resume-deadline of podrelay serve change it"), "{words}");
        let one = refusal(1, 4 * MIB, "1 with a link, none waiting for its client");
        assert!(one.starts_with("this relay keeps 1 resumable session (4 MiB of replay buffers): 1 with"), "{one}");
        let none = refusal(0, 0, "");
        assert!(none.starts_with("this relay keeps no resumable session (--resume-budget 0);"), "{none}");
    }

    /// Two sessions let in at once do not pass the budget together: each
    /// counts until the caller keeps it, and a refused one counts nothing.
    #[test]
    fn a_new_session_counts_until_its_target_is_dialed() {
        let mut admission = Admission::default();
        assert_eq!(admission.reserve(0, 4 * MIB, 8 * MIB), Ok(()));
        assert_eq!(admission.reserve(0, 4 * MIB, 8 * MIB), Ok(()));
        assert_eq!(admission.reserve(0, 4 * MIB, 8 * MIB), Err(8 * MIB));
        assert_eq!(admission.waiting(), 2, "the refused one counts nothing");
        admission.release();
        assert_eq!(admission.waiting(), 1);
        assert_eq!(admission.reserve(0, 4 * MIB, 8 * MIB), Ok(()), "room again");
        let mut kept = Admission::default();
        assert_eq!(kept.reserve(8 * MIB, 4 * MIB, 8 * MIB), Err(8 * MIB), "the kept sessions hold it all");
        assert_eq!(Admission::default().reserve(0, 4 * MIB, 0), Err(0), "a budget of none");
    }

    /// The process names itself in the offer, where its owner gave a name;
    /// a budget with no room for one session offers no road.
    #[test]
    fn the_offer_names_this_process_and_a_budget_of_none_offers_nothing() {
        assert_eq!(offer(BUDGET, 4 * MIB, None, None), json!({ "layer": true, "host": null }));
        let named = offer(BUDGET, 4 * MIB, Some("relay-2.relay.example.org:8443"), Some(443));
        assert_eq!(named, json!({ "layer": true, "host": "relay-2.relay.example.org:8443", "quic": 443 }));
        assert_eq!(offer(0, 4 * MIB, None, None)["layer"], false);
        assert_eq!(offer(4 * MIB - 1, 4 * MIB, None, None)["layer"], false, "less than one buffer holds no session");
    }
}
