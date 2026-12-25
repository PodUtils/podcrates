//! What a node says of a relay that refuses it for good: another dialect of
//! the reverse road, no such road, and a lost socket that the relay holds.

use std::time::Duration;

/// What a `426` with no words says for the relay.
const UNSAID_426: &str = "the relay refused this node's upgrade (426) and said no more: it may read another \
                          dialect of the reverse road; update this node or the relay";

/// The words of a `426` to this node's upgrade (podssh T-643): the relay's own
/// sentence, which podssh's relay role makes name both dialects and whom to
/// update; a relay that gave none gets that said for it.
pub fn refused_upgrade(body: &str) -> String {
    match pod_core::text::one_line(body) {
        said if said.is_empty() => UNSAID_426.to_string(),
        said => format!("the relay refused this node's upgrade (426): {said}"),
    }
}

/// Whether a `503` says that the relay's reverse road is off.
pub fn is_no_road(status: u16, body: &str) -> bool {
    status == 503 && body.to_ascii_lowercase().contains("reverse: unavailable")
}

/// The line of a node that ends with [`Exit::NoReverseRoad`].
pub fn no_road_line() -> String {
    "the relay answered 503 (reverse: unavailable): it has no reverse road; use another relay whose /health says \
     reverse is on"
        .to_string()
}

/// The line of a node that ends with [`Exit::NameInUse`] at
/// `Settings::lost_hold`, after `held` of `409`.
pub fn held_line(held: Duration) -> String {
    format!(
        "the relay still holds the node's lost socket after {} s of 409: an operator's connection reaches that \
         socket and stops; the node stops on this route (take a new pair, or another relay)",
        held.as_secs()
    )
}
