//! What a node does, as values for the program that runs it, beside the lines
//! for its user: whether operators reach the node now, and whether its pair
//! is renewed.

use std::sync::Arc;

use pod_ws::ConnectError;

use super::closes::{PairEnd, SessionAction, classify, pair_end};
use super::serve::End;

/// A step of a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// The relay took a socket: operators reach the node.
    Up,
    /// No operator reaches the node, for this reason: a socket ended, or a try
    /// gave none. The node tries again, or ends with its
    /// [`Exit`](super::Exit) next.
    Down { why: String, by: By },
    /// The pair has this new end, in milliseconds since the epoch.
    Renewed(i64),
    /// The pair is not renewed, for this reason: said at each failure. The node
    /// tries again.
    NotRenewed(String),
}

/// What took a node from its operators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    /// The link broke, or the relay closed the socket and takes the next one.
    Link,
    /// The relay said that the pair is over.
    Pair(PairEnd),
    /// Another node of the pair took the name.
    Replaced,
    /// The relay still holds a socket of the name (409).
    Held,
    /// No socket opened.
    Connect(ConnectError),
}

impl By {
    /// What the end of a socket that served says.
    pub(super) fn of(end: &End) -> By {
        let End::Closed(close) = end else { return By::Link };
        match pair_end(close) {
            Some(end) => By::Pair(end),
            None if classify(close).session == SessionAction::StandBack => By::Replaced,
            None => By::Link,
        }
    }
}

/// Where the steps of a node go; by default nowhere.
#[derive(Clone, Default)]
pub struct Steps(Option<Arc<dyn Fn(Step) + Send + Sync>>);

impl Steps {
    pub fn new(to: impl Fn(Step) + Send + Sync + 'static) -> Steps {
        Steps(Some(Arc::new(to)))
    }

    pub fn tell(&self, step: Step) {
        if let Some(to) = &self.0 {
            to(step);
        }
    }
}

impl std::fmt::Debug for Steps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Steps({})", if self.0.is_some() { "told" } else { "none" })
    }
}
