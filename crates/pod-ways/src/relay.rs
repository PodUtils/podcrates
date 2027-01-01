//! A pair of the reverse road at one relay, as a road of a client
//! ([`RelayRoad`]) and as a door of a node ([`RelayDoor`]): the feature
//! `relay`. Each relay is a road of its own, so a session over several relays
//! is the choice of [`crate::Ways`].

use std::sync::{Arc, Mutex};

use pod_core::{BoxFuture, BoxedIo};
use pod_relay::pair::OperatorPart;
use pod_relay::relay::{Relay, UNLIMITED, is_unlimited, session_byte_cap};
use pod_relay::reverse::several::Miss as Missed;
use pod_relay::reverse::several::leg::{self, With};
use pod_relay::reverse::{PairEnd, Said};
use pod_relay::way_refusal::upgrade_refused;
use pod_ws::client::relay_words;
use pod_ws::{ConnectError, DialError};

use crate::health::lock;
use crate::tail::Tails;
use crate::{Cause, Facts, Limits, Miss, Road};

mod door;
pub use door::{NodeWith, RelayDoor};

/// The cost of a relay: under that of a server of a third party.
pub const COST: u32 = 10;

/// The facts of the road and of the door at `relay`. The host is the
/// provider: give two relays of one owner the same name there, as they fall
/// together. The relay reads what the layer carries, so the road takes only a
/// session that is sealed above it; a caller whose session has no seal says so
/// with [`Facts::sealed_only`].
pub fn facts(relay: &Relay) -> Facts {
    Facts {
        id: format!("relay:{}", relay.name()),
        kind: "relay".into(),
        provider: relay.host.clone(),
        cost: COST,
        rescue_only: false,
        sealed_only: true,
        data_limit: None,
        session_bytes: None,
        greeting_limit: None,
        public: true,
    }
}

/// What a connection to a relay that failed is of.
fn cause_of(e: &ConnectError) -> Cause {
    match e {
        ConnectError::Config(_) | ConnectError::Roots(_) => Cause::Config,
        ConnectError::Dial(DialError::BadProxy(_) | DialError::InvalidTarget(_)) => Cause::Config,
        // The proxy lives, and the relay behind it does not answer it.
        ConnectError::Dial(DialError::ProxyRefused { status: 500..=599, .. }) => Cause::Away,
        ConnectError::Dial(DialError::ProxyRefused { .. }) => Cause::Proxy,
        ConnectError::Dial(e) if e.at_proxy() => Cause::Proxy,
        ConnectError::Tls(failure) if failure.cut.is_none() && pod_tls::clock_refused(&failure.why) => Cause::Clock,
        ConnectError::Refused { status: 407, .. } => Cause::Proxy,
        ConnectError::Refused { status: 429, .. } => Cause::Busy,
        // A page of a proxy or a filter on the way says nothing of the pair.
        // `upgrade_refused` leaves 401 out.
        ConnectError::Refused { status: 401, relay: false, body } if !relay_words(body) => Cause::Proxy,
        ConnectError::Refused { status: 403, .. } if upgrade_refused(e) => Cause::Proxy,
        ConnectError::Refused { status: 401 | 403, .. } => Cause::Refused,
        ConnectError::Refused { status: 503, relay, body } if has_no_node(body, *relay) => Cause::Offline,
        _ => Cause::Away,
    }
}

/// The miss of a connection to a relay that failed and that can work later, in the
/// words `why`.
fn again(e: &ConnectError, why: String) -> Miss {
    match cause_of(e) {
        Cause::Busy => Miss::Busy(e.retry_after(), why),
        cause => Miss::Again(cause, why),
    }
}

/// Whether the 503 of a relay with `body` says that it has no socket of the
/// node. A gateway gives a 503 too, and a relay gives one for other reasons.
/// `marked`: the answer has the mark of the relay.
fn has_no_node(body: &str, marked: bool) -> bool {
    let words = body.trim();
    let of_relay = words.strip_prefix("reverse: ").or(marked.then_some(words));
    of_relay.is_some_and(|words| ["node offline", "node unavailable"].iter().any(|known| words.starts_with(known)))
}

/// What the end of a pair is of.
fn cause_of_end(end: PairEnd) -> Cause {
    match end {
        PairEnd::Stopped => Cause::Stopped,
        PairEnd::Expired => Cause::Expired,
        PairEnd::LeftNet => Cause::Refused,
    }
}

/// The node's pair at one relay, for the links of a client.
pub struct RelayRoad {
    facts: Facts,
    with: With,
    state: Mutex<State>,
    tails: Tails,
}

struct State {
    part: Arc<OperatorPart>,
    /// What the relay said of its limits on its last leg.
    said: Said,
}

impl RelayRoad {
    /// `Err` for a pair whose connect token takes one upgrade alone, as a
    /// session opens more links than one.
    pub fn new(facts: Facts, part: OperatorPart, with: With) -> Result<RelayRoad, String> {
        if let Some(why) = leg::asked_once(&part) {
            return Err(why);
        }
        let state = Mutex::new(State { part: Arc::new(part), said: Said::default() });
        Ok(RelayRoad { facts, with, state, tails: Tails::default() })
    }

    /// Take `part`, a new pair of the node at the same relay, for each link
    /// from now on. Then call [`crate::Ways::renew`], which ends the rest of
    /// a road whose pair was over.
    pub fn replace(&self, part: OperatorPart) -> Result<(), String> {
        if let Some(why) = leg::asked_once(&part) {
            return Err(why);
        }
        let mut state = lock(&self.state);
        same_relay(&state.part.relay, &part.relay)?;
        state.part = Arc::new(part);
        Ok(())
    }
}

/// Whether a new pair is of the relay of the old one.
fn same_relay(old: &Relay, new: &Relay) -> Result<(), String> {
    if old == new {
        return Ok(());
    }
    Err(format!("the pair is of {}, and the new one is of {}", old.name(), new.name()))
}

impl Road for RelayRoad {
    fn facts(&self) -> &Facts {
        &self.facts
    }

    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>> {
        Box::pin(async {
            let part = lock(&self.state).part.clone();
            let (link, mut leg, said) = leg::open(&part, &self.with).await.map_err(|miss| {
                let words = miss.to_string();
                match &miss {
                    Missed::Connect(e) if miss.is_over() => Miss::Over(cause_of(e), words),
                    Missed::Connect(e) => again(e, words),
                    Missed::Unheard { over: Some(end), .. } => Miss::Over(cause_of_end(*end), words),
                    Missed::Unheard { over: None, .. } => Miss::Again(Cause::Offline, words),
                }
            })?;
            if let Some(said) = said {
                lock(&self.state).said = said;
            }
            let last = move |link, spoke: bool| -> BoxFuture<'static, ()> {
                Box::pin(async move {
                    drop(link);
                    // The node closes a leg once it has the last bytes. It waits
                    // 30 s for the first ones of a link that lost its race, and
                    // has no byte on its way there: that one goes at once.
                    if !spoke {
                        leg.abort();
                    }
                    leg.ended().await;
                })
            };
            Ok(Box::new(self.tails.link(link, last)) as BoxedIo)
        })
    }

    /// What the relay said on its last leg, else its kept page. A relay that
    /// says no cap can have the cap of the contract.
    fn limits(&self) -> Limits {
        let (relay, said) = {
            let state = lock(&self.state);
            (state.part.relay.clone(), state.said)
        };
        let given = Said { queue_bytes: None, session_bytes: self.facts.data_limit };
        let now = said.over(given, Said::kept(&self.with.ctx, &relay));
        let cap = now.session_bytes.unwrap_or_else(session_byte_cap);
        let cap = if is_unlimited(cap) { UNLIMITED } else { cap };
        Limits { link_bytes: (cap != UNLIMITED).then_some(cap), window: Some(now.window()) }
    }

    fn settle(&self) -> BoxFuture<'_, ()> {
        Box::pin(self.tails.settle())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What an answer to the upgrade is of: the words and the mark of the
    /// relay tell its own answer from a page or a gateway on the way.
    #[test]
    fn an_answer_of_the_relay_is_no_answer_of_the_way() {
        const PAGE: &str = "<html><title>Blocked</title>reverse: node offline</html>";
        for (status, relay, body, want) in [
            (503, false, "reverse: node offline\n", Cause::Offline),
            (503, false, "reverse: node unavailable", Cause::Offline),
            (503, true, "node unavailable", Cause::Offline),
            (503, false, "node offline", Cause::Away),
            (503, false, "reverse: relay restarting", Cause::Away),
            (503, true, "overload", Cause::Away),
            (503, false, PAGE, Cause::Away),
            (503, false, "", Cause::Away),
            (502, false, "reverse: node offline", Cause::Away),
            (403, false, "blocked", Cause::Proxy),
            (403, false, PAGE, Cause::Proxy),
            (401, false, "Sign in", Cause::Proxy),
            (407, false, "", Cause::Proxy),
            (403, false, "reverse: forbidden\n", Cause::Refused),
            (401, false, "reverse: forbidden", Cause::Refused),
            (403, true, "Forbidden", Cause::Refused),
            (401, true, "", Cause::Refused),
            (429, false, "too many requests", Cause::Busy),
            (429, true, "", Cause::Busy),
        ] {
            let answer = ConnectError::Refused { status, body: body.into(), relay };
            assert_eq!(cause_of(&answer), want, "{status}, the relay's mark {relay}: {body:?}");
        }
    }

    /// A 429 is a busy relay, with the wait of its `Retry-After`.
    #[test]
    fn a_429_gives_the_wait_that_the_relay_asked_for() {
        for (body, wait) in [("reverse: too many (Retry-After: 7 s)", Some(7)), ("reverse: too many", None)] {
            let answer = ConnectError::Refused { status: 429, body: body.into(), relay: true };
            let miss = again(&answer, answer.to_string());
            assert_eq!((miss.cause(), miss.retry_after()), (Cause::Busy, wait.map(std::time::Duration::from_secs)));
            assert!(miss.to_string().contains("429"), "{miss}");
        }
    }
}
