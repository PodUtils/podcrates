//! What a relay says of its limits on the connection itself (T-4576,
//! `docs/wire.md`, "Control messages"): the members `queueBytes` and
//! `sessionBytes` of the `hello` to a node and of the `ready` to an operator.
//! An end that hears them needs no read of `/relays.json`, and no kept page.
//!
//! The order of what an end goes by, for each of the two numbers
//! ([`Said::over`]):
//!
//! 1. what the relay said on this connection, under the number of the caller
//!    where the caller gave one, which is a limit;
//! 2. the caller's number;
//! 3. the page of the relay that the cache keeps;
//! 4. the defaults: 768 KiB in flight, and a move after 48 MiB.
//!
//! Neither number is believed without a bound of this end's own: the window is
//! `pod_session::replay::PAIR_WINDOW_MAX` at most, whatever the queue. A value
//! that is no whole number over 0 is as if it were not there.

use pod_relay_core::contract::ssh::NO_BYTE_CAP;
use pod_relay_core::contract::ssh::reverse::{QUEUE_MEMBER, SESSION_MEMBER};
use serde_json::{Map, Value};

use super::control::Hello;
use crate::context::Context;
use crate::relay::{Relay, reverse_cap, reverse_queue, reverse_window};

/// The limits of a relay as one source gives them; `None` where it does not.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Said {
    /// The bytes that wait at the relay for one receiver, at most.
    pub queue_bytes: Option<u64>,
    /// The bytes of one session, both ways together, at most.
    pub session_bytes: Option<u64>,
}

impl Said {
    /// The members of a `hello`.
    pub fn in_hello(hello: &Hello) -> Said {
        Said::in_members(&hello.extra)
    }

    /// The members of the text of a control frame, such as `ready`.
    pub fn in_frame(frame: &[u8]) -> Said {
        serde_json::from_slice::<Map<String, Value>>(frame)
            .map_or(Said::default(), |members| Said::in_members(&members))
    }

    fn in_members(members: &Map<String, Value>) -> Said {
        // A negative, a fraction, an exponent, text and null are no `u64`.
        let whole = |name: &str| members.get(name).and_then(Value::as_u64).filter(|bytes| *bytes > 0);
        Said { queue_bytes: whole(QUEUE_MEMBER), session_bytes: whole(SESSION_MEMBER) }
    }

    /// The limits of the kept page of `relay`, with no read of it.
    pub fn kept(ctx: &Context, relay: &Relay) -> Said {
        Said { queue_bytes: reverse_queue(ctx, relay), session_bytes: reverse_cap(ctx, relay) }
    }

    /// The limits to go by, for each number: this one, which the relay said,
    /// under the one that the caller `given`; else the caller's; else the
    /// `kept` one.
    pub fn over(self, given: Said, kept: Said) -> Said {
        let one = |said: Option<u64>, given: Option<u64>, kept: Option<u64>| {
            let given = given.filter(|bytes| *bytes > 0);
            match (said, given) {
                (Some(said), Some(given)) => Some(said.min(given)),
                (said, given) => said.or(given).or(kept),
            }
        };
        Said {
            queue_bytes: one(self.queue_bytes, given.queue_bytes, kept.queue_bytes),
            session_bytes: one(self.session_bytes, given.session_bytes, kept.session_bytes),
        }
    }

    /// The window of a link of the layer under these limits
    /// ([`reverse_window`]): the queue's three quarters, 6 MiB at most, and an
    /// eighth of the cap. With no number it is 768 KiB.
    pub fn window(self) -> usize {
        reverse_window(self.queue_bytes, self.session_bytes)
    }

    /// The most that the cap alone leaves of a window: an eighth of it, and no
    /// bound with no cap.
    pub(super) fn under_cap(self) -> usize {
        let cap = self.session_bytes.filter(|cap| !crate::relay::is_unlimited(*cap));
        cap.map_or(usize::MAX, crate::forward_layer::offer::window_under)
    }

    /// Whether the source gave neither number.
    pub fn is_empty(self) -> bool {
        self == Said::default()
    }

    /// `frame`, a control frame of the relay with no such member, with both
    /// numbers of a relay that says them; no cap is the contract's number.
    pub fn told(self, frame: Value) -> Value {
        let mut frame = frame;
        if let Some(bytes) = self.queue_bytes {
            frame[QUEUE_MEMBER] = Value::from(bytes);
        }
        if let Some(bytes) = self.session_bytes {
            frame[SESSION_MEMBER] = Value::from(bytes.min(NO_BYTE_CAP));
        }
        frame
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const MIB: u64 = 1 << 20;

    fn queue(bytes: u64) -> Said {
        Said { queue_bytes: Some(bytes), session_bytes: None }
    }

    #[test]
    fn what_the_relay_says_here_goes_first_under_the_limit_of_the_caller() {
        let none = Said::default();
        let rows = [
            // (said, given, kept, the queue to go by)
            (queue(8 * MIB), none, queue(MIB), Some(8 * MIB)),
            (queue(MIB / 2), none, queue(8 * MIB), Some(MIB / 2)),
            (queue(8 * MIB), queue(2 * MIB), queue(4 * MIB), Some(2 * MIB)),
            (queue(MIB), queue(2 * MIB), none, Some(MIB)),
            (none, queue(2 * MIB), queue(8 * MIB), Some(2 * MIB)),
            (none, none, queue(8 * MIB), Some(8 * MIB)),
            (none, queue(0), queue(8 * MIB), Some(8 * MIB)),
            (none, none, none, None),
        ];
        for (said, given, kept, want) in rows {
            assert_eq!(said.over(given, kept).queue_bytes, want, "{said:?}, {given:?}, {kept:?}");
        }
        // Each number by itself.
        let said = Said { queue_bytes: None, session_bytes: Some(64 * MIB) };
        assert_eq!(said.over(none, queue(MIB)), Said { queue_bytes: Some(MIB), session_bytes: Some(64 * MIB) });
    }

    #[test]
    fn a_relay_writes_both_numbers_and_an_end_reads_them() {
        let said = Said { queue_bytes: Some(8 * MIB), session_bytes: Some(u64::MAX) };
        let frame = said.told(json!({ "type": "ready", "id": "x" }));
        assert_eq!((&frame["queueBytes"], &frame["sessionBytes"]), (&json!(8_388_608), &json!(NO_BYTE_CAP)));
        let heard = Said::in_frame(frame.to_string().as_bytes());
        assert_eq!(heard, Said { queue_bytes: Some(8 * MIB), session_bytes: Some(NO_BYTE_CAP) });
        assert_eq!(Said::default().told(json!({ "type": "ready" })), json!({ "type": "ready" }));
        assert!(Said::in_frame(b"no JSON").is_empty() && Said::in_frame(b"[]").is_empty());
    }
}
