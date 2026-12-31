//! One leg of an operator to the node's pair at one relay, for a caller that
//! has its own order of the relays: it opens, the node behind it greets, and
//! its end says what it says of the pair.

use std::time::Duration;

use pod_session::client::{self, Rewound};
use pod_session::pipe::Pipe;
use pod_ws::Trust;
use tokio::task::JoinHandle;

use super::super::closes::{self, PairEnd, RelayClose};
use super::super::operator::{self, OperatorConfig, OperatorLimits, Outcome};
use super::super::said::Said;
use super::super::wire::Wire;
use super::{Miss, NODE_ENDS};
use crate::context::Context;
use crate::pair::OperatorPart;

/// A leg's end of the layer, with the node's greeting still to read.
pub type Link = Rewound<Pipe>;

/// Each direction of the pipe between a leg and the layer.
const PIPE: usize = 256 * 1024;
/// How long a lost leg may take to say how it ended; past it, the leg is
/// dropped, and its relay is asked again.
pub(super) const SAYS_WITHIN: Duration = Duration::from_secs(1);

/// Why `part` cannot carry a session, when its connect token takes one
/// upgrade alone.
pub fn asked_once(part: &OperatorPart) -> Option<String> {
    part.once.then(|| {
        format!(
            "the pair at {} has a connect token of one use, and a session over several relays opens more legs than \
             one: make the pair with no \"once\"",
            part.relay.name()
        )
    })
}

/// What each leg opens with.
#[derive(Clone)]
pub struct With {
    pub trust: Trust,
    /// The way out, the cache and the settings.
    pub ctx: Context,
    /// Bound on connecting.
    pub timeout: Duration,
    /// The limits of each leg. The node ends a leg of the layer, so
    /// `node_ends` is [`NODE_ENDS`] where it is `None`.
    pub limits: OperatorLimits,
    /// TLS, except in the tests of an embedder.
    pub wire: Wire,
}

/// How a leg ended: the words of it, when it gave any, and the end of the
/// pair of its relay, when it said one.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Ended {
    pub words: Option<String>,
    pub over: Option<PairEnd>,
}

/// A stop, expiry or departure from a net can end the pair ([`closes::pair_end`]).
pub(super) fn said_of(outcome: Outcome) -> Ended {
    let (code, reason) = match outcome {
        Outcome::Ended { code, reason } | Outcome::Interrupted { code, reason } => (Some(code), reason),
        Outcome::NeverReady { code, reason } => (code, reason),
        Outcome::LocalEnd => return Ended::default(),
    };
    let line = pod_core::text::one_line(&reason);
    let Some(code) = code else { return Ended { words: Some(line), over: None } };
    let over = closes::pair_end(&RelayClose { code, reason, clean: true });
    Ended { words: Some(format!("relay close {code}: {line}")), over }
}

/// A leg that opened. It goes on in a task, also after a drop of this value
/// and of its link, until the node closed it: an operator that leaves under
/// the node's data can end the node's whole socket.
pub struct Leg(JoinHandle<Outcome>);

impl Leg {
    /// Wait once for the end of the leg. A failed task gives the default
    /// result with no words and no pair end.
    pub async fn ended(&mut self) -> Ended {
        (&mut self.0).await.map(said_of).unwrap_or_default()
    }

    /// Close its socket at once, so that a silent relay frees its place.
    pub fn abort(&self) {
        self.0.abort();
    }
}

/// One leg to the relay of `part`, once the node behind it greets: its link,
/// and what the relay said of its limits before that. A drop of this future
/// ends a leg that opened as the layer ends one: its link ends.
/// Pass the link to the session client. Keep the [`Leg`] to learn why
/// the connection ended. Check [`asked_once`] first for a resumable session.
pub async fn open(part: &OperatorPart, with: &With) -> Result<(Link, Leg, Option<Said>), Miss> {
    let mut limits = with.limits;
    limits.node_ends.get_or_insert(NODE_ENDS);
    let config = OperatorConfig {
        relay: &part.relay,
        name: &part.name,
        connect_token: part.connect_token(),
        trust: &with.trust,
        ctx: &with.ctx,
        timeout: with.timeout,
        limits,
        wire: with.wire,
    };
    let (link, end) = pod_session::pipe::pair(PIPE);
    let (task, mut heard) = operator::start_hearing(&config, end).await.map_err(Miss::Connect)?;
    let mut leg = Leg(task);
    let why = match client::greeted(link).await {
        // The limits come through before the greeting does.
        Ok(greeted) => match greeted.unheard() {
            None => return Ok((greeted.rewound(), leg, heard.try_recv().ok())),
            Some(why) => why.to_string(),
        },
        Err(e) => e.to_string(),
    };
    let said = tokio::time::timeout(SAYS_WITHIN, leg.ended()).await.unwrap_or_default();
    Err(Miss::Unheard { why: said.words.unwrap_or(why), over: said.over })
}
