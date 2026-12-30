//! What a search that found no node says: each server's own reason, and one
//! line with each reason once.

use std::time::Duration;

use pod_core::{Class, Failure, Stage};

use crate::link::OPEN_LIMIT;
use crate::servers::{Misses, Server, without_server};

/// The most reasons in the line of a failure. Each server's own reason is an
/// event ([`super::MISSED`]).
const REASONS: usize = 4;

/// Why a server did not give the node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Why {
    /// The server said that the node is not connected.
    NotHere,
    /// Nothing came for the whole limit of an `OPEN`. A public server says
    /// nothing of a node that it does not hold.
    Silent,
    /// The bound ended the wait for the node.
    Waiting,
    /// The bound ended the dial or the handshake.
    Dialing,
    /// No connection, or the connection or the link ended.
    Failed(String),
}

impl Why {
    /// The reason of `why`, without the name of `server`, so that servers
    /// with one cause make one group.
    pub fn failed(server: &Server, why: &str) -> Why {
        let why = without_server(server, why);
        Why::Failed(why.replace(&server.authority(), "the server").replace(&server.host, "the server"))
    }

    pub fn text(&self) -> String {
        match self {
            Why::NotHere => "the node is not connected there (NOT_HERE)".into(),
            Why::Silent => format!("the node did not answer in {}", secs(OPEN_LIMIT)),
            Why::Waiting => "the node did not answer before the bound".into(),
            Why::Dialing => "no connection before the bound".into(),
            Why::Failed(why) => why.clone(),
        }
    }

    /// Whether the server took this client, so that the node is what is missing.
    pub fn asked(&self) -> bool {
        matches!(self, Why::NotHere | Why::Silent | Why::Waiting)
    }
}

/// A duration for a line: `2 s`, or `0.5 s` when it is not whole.
fn secs(d: Duration) -> String {
    if d.subsec_nanos() == 0 { format!("{} s", d.as_secs()) } else { format!("{:.1} s", d.as_secs_f64()) }
}

/// The failure of a link that waited `bound` for another one of its dialer.
pub(super) fn busy(bound: Duration) -> Failure {
    let text = format!("the search of another link did not end in {}", secs(bound));
    Failure::new(Stage::Relay, Class::Timeout, text)
}

/// The failure of a search from `home` with its `misses`, which `bound` ended
/// or which asked each server. "it may be offline" is said only when a server
/// was there to be asked.
pub(super) fn failure(home: &Server, misses: &[(Server, Why)], bound: Option<Duration>) -> Failure {
    let mut reasons = Misses::default();
    for (server, why) in misses {
        reasons.add(server, why.text().into(), 0);
    }
    let within = bound.map(|d| format!(" in {}", secs(d))).unwrap_or_default();
    let asked = format!("asked {} DERP servers: {}", misses.len(), reasons.grouped_first(REASONS).join("; "));
    let absent = !misses.is_empty() && misses.iter().all(|(_, why)| *why == Why::NotHere);
    let text = if absent {
        format!("the node is not connected to its DERP server {home} or the others: it may be offline ({asked})")
    } else if misses.iter().any(|(_, why)| why.asked()) {
        format!("the node did not answer through {home} or the servers after it{within}: it may be offline ({asked})")
    } else {
        format!("no DERP server took a connection{within} ({asked})")
    };
    let class = match bound {
        Some(_) => Class::Timeout,
        None if absent => Class::NotFound,
        None => Class::Unavailable,
    };
    Failure::new(Stage::Relay, class, text)
}
