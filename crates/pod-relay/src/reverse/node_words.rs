//! What a node says of a relay that refuses it for good: another dialect of
//! the reverse road, no such road, and a lost socket that the relay holds.

use std::time::Duration;

use pod_ws::ConnectError;

use super::node::{Next, RESTART, after_close};
use super::serve::End;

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

/// The words of `Exit::Forbidden`: the refusal of the node's token with what
/// the relay said, and how the socket before it `ended`. A relay says why it
/// ended a pair in the Close (`1008 not a member of the net`), and its `403`
/// after that says `reverse: forbidden` alone.
pub fn refused_token(status: u16, body: &str, ended: Option<&str>) -> String {
    let said: String = pod_core::text::one_line(body).chars().take(200).collect();
    let said = if said.is_empty() { said } else { format!(": {said}") };
    let before = ended.map(|ended| format!("; before that, {ended}")).unwrap_or_default();
    format!("the relay refused the node's token ({status}{said}){before}")
}

/// The line of a connect of the node that failed and is tried again: on
/// one line, with no "(os error N)" of the system (PodUtils/podssh#389).
pub(super) fn unreached(e: &ConnectError) -> String {
    format!(
        "the node could not connect to the relay ({})",
        pod_core::text::plain(&pod_core::text::one_line(&e.to_string()))
    )
}

/// Whether a `503` says that the relay's reverse road is off.
pub fn is_no_road(status: u16, body: &str) -> bool {
    status == 503 && body.to_ascii_lowercase().contains("reverse: unavailable")
}

/// The line of a node that ends with `Exit::NoReverseRoad`.
pub fn no_road_line() -> String {
    "the relay answered 503 (reverse: unavailable): it has no reverse road; use another relay whose /health says \
     reverse is on"
        .to_string()
}

/// The line of a node that ends with `Exit::NameInUse` at
/// `Settings::lost_hold`, after `held` of `409`.
pub fn held_line(held: Duration) -> String {
    format!(
        "the relay still holds the node's lost socket after {} s of 409: an operator's connection reaches that \
         socket and stops; the node stops on this route (take a new pair, or another relay)",
        held.as_secs()
    )
}

/// The words of a stop's `reject` of each session: whether `node` stops for
/// the binary that takes its place (podssh T-668,
/// `NodeState::set_upgrading`). Either way a client of the resumable layer
/// resumes, as a node's `reject` is no `CLOSE` of the layer; the words tell
/// its user which.
pub fn stopping_words(node: &super::state::NodeState) -> &'static str {
    match node.upgrading() {
        true => super::control::UPGRADING,
        false => super::control::STOPPING,
    }
}

/// How a socket that served ended, in the words of the node's line: the
/// relay's restart, a fault of this node's bytes, another Close, or a link
/// that ended with no Close. `None` for a stop of the caller's.
pub fn ended_words(end: &End) -> Option<String> {
    let reason = |text: &str| match pod_core::text::one_line(text) {
        shown if shown.is_empty() => "no reason".to_string(),
        shown => shown,
    };
    Some(match end {
        // The node ends on these: no line of a next try.
        End::Stopped | End::Unread(_) => return None,
        End::Closed(close) if close.code == RESTART => {
            format!("the relay is restarting (relay close {RESTART}: {})", reason(&close.reason))
        }
        End::Closed(close) if matches!(after_close(close), Next::Exit("fault")) => {
            format!("the relay closed the node for a fault of this node: {} {}", close.code, reason(&close.reason))
        }
        End::Closed(close) => {
            format!("the relay closed the node's socket (relay close {}: {})", close.code, reason(&close.reason))
        }
        End::Failed(e) => {
            format!("the link to the relay ended with no Close ({})", pod_core::text::plain(&reason(&e.to_string())))
        }
    })
}
