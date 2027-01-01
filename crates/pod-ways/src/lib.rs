#![cfg_attr(doctest, doc = include_str!("../README.md"))]

//! Select a stream for a resumable session. On the node, run one worker per door.
//!
//! On the client, build one [`Ways`] per session. Call [`Ways::link`], then
//! [`pod_session::client::start`] with [`Ways::settings`]. Pass the client
//! and the application stream to [`Ways::carry`]. For a public relay or
//! DERP, protect the application bytes before you call [`Ways::sealed`].
//!
//! On the node, give [`Stand::start`] one [`Shared`] for all doors.
//! Check the client in the opener. Call [`Admit`] before you open the target.
//! Wait for [`Stand::ready`]. Call [`Stand::stop`] at shutdown.
//!
//! The features `relay`, `derp` and `iroh` each add a road and a door.
//! All are off by default. Use [`file::Rules`] to apply the caller's policy.

use pod_core::{BoxFuture, BoxedIo};
use pod_session::Settings;

/// The caller supplies these facts once per road or door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    /// Unique name in the inventory and the order of roads.
    pub id: String,
    /// Carrier name for the server list in [`file::Rules`].
    pub kind: String,
    /// Who runs the servers of the road, one name for each party: two roads
    /// with the same provider fall together.
    pub provider: String,
    /// Lower values go first within a group and order position.
    pub cost: u32,
    /// The road can use a server of another party.
    pub public: bool,
    /// Total session stream bytes on this road, across links in both directions.
    /// Give [`file::LEAST_BYTES`] or more: with less, a session can carry nothing.
    /// Zero turns the road off.
    pub session_bytes: Option<u64>,
    /// Upper bound on a dial through the greeting.
    pub greeting_limit: Option<std::time::Duration>,
    /// Start in the rescue group, after the ordinary roads.
    pub rescue_only: bool,
    /// The road takes only a session that is sealed end to end above the
    /// layer ([`Ways::sealed`]): a third party reads what it carries.
    pub sealed_only: bool,
    /// The most bytes of ONE link, both ways, before the carrier ends it, as
    /// configured or published. [`Road::limits`] can say more later.
    pub data_limit: Option<u64>,
}

/// What the carrier of one link holds and takes now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// The most bytes of one link, both ways. The session moves to a new
    /// link at three quarters. `None`: no limit.
    pub link_bytes: Option<u64>,
    /// The most bytes in flight, under what the carrier holds for a slow
    /// reader (`pod_session::replay::pair_window`). `None`: no such bound.
    pub window: Option<usize>,
}

impl Limits {
    /// `given` for a link with these limits. A window that the user set
    /// stays, under what the carrier holds.
    pub fn settings(self, given: Settings) -> Settings {
        let move_bytes = self.link_bytes.map_or(0, |bytes| (bytes / 4 * 3).max(1));
        let settings = Settings { move_bytes, ..given };
        match self.window {
            held if given.has_own_window() => {
                Settings { window: given.window.map(|own| own.min(held.unwrap_or(own))), ..settings }
            }
            Some(held) => Settings { pair_window: held, window: Some(held), ..settings },
            None => settings.off_the_pair(),
        }
    }
}

/// What a failure is of, for the exit code and the words of a program. It
/// changes no retry. In the order in which one road speaks for all of them:
/// the last one goes first ([`Ways::link`]), as a refusal by one server says
/// more than the silence of the others. A server that is busy, or that has no
/// node for a good credential, says more than a refusal, which a filter can give
/// too: the road can be good soon.
/// A stop ends the node on each road and has priority over these causes.
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Cause {
    /// The road does not answer: a dial, a name, a timeout, a server that is
    /// down or restarts, a link that broke. The default.
    Away,
    /// The configuration of the road cannot work.
    Config,
    /// Each eligible road reached its session byte limit.
    ByteLimit,
    /// The proxy on the way out refused, or it is not there.
    Proxy,
    /// The clock of this host is wrong, by a certificate or an answer.
    Clock,
    /// The pair or the ticket passed its end.
    Expired,
    /// The server refused the token or the key.
    Refused,
    /// The server takes no more requests of this client for now (429): a program
    /// ends with 75, not with 69.
    Busy,
    /// The server answers, and the node is not there or does not answer.
    Offline,
    /// The owner stopped the pair. A door with it ends the node on each door
    /// ([`Stand::stopped`]).
    Stopped,
}

/// A failure of a road or a door: when it is tried again, what it is of, and
/// the words. None takes a road out for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Miss {
    /// Each failure that can pass: the default. A dial, a name, a clock, a
    /// certificate, a timeout, a relay that is full or restarts, and each
    /// HTTP status, 401, 403, 404 and 410 too: a proxy, a filter or a relay
    /// that starts gives those for a road that is good a minute later. The one
    /// `403` that is not is the word of a relay to the node of a stopped pair.
    Again(Cause, String),
    /// The server is busy ([`Cause::Busy`]), with the wait that it asked for, if it
    /// named one. The road or the door is not asked before it, a minute at most.
    Busy(Option<std::time::Duration>, String),
    /// The far party said in words of its own protocol that this pair, key or
    /// ticket is over, or the configuration cannot work. The road or the door
    /// is asked again seldom, from 1 to 15 minutes apart.
    Over(Cause, String),
}

impl Miss {
    pub fn cause(&self) -> Cause {
        match self {
            Self::Again(cause, _) | Self::Over(cause, _) => *cause,
            Self::Busy(..) => Cause::Busy,
        }
    }

    /// The wait that a busy server asked for, for the words of a program.
    pub fn retry_after(&self) -> Option<std::time::Duration> {
        if let Self::Busy(wait, _) = self { *wait } else { None }
    }

    /// How long a busy server is left alone.
    pub(crate) fn wait(&self) -> std::time::Duration {
        self.retry_after().unwrap_or_default().min(BUSY_MOST)
    }
}

/// The most of a wait that a server asks for.
const BUSY_MOST: std::time::Duration = std::time::Duration::from_secs(60);

impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Again(_, reason) | Self::Busy(_, reason) | Self::Over(_, reason) => f.write_str(reason),
        }
    }
}
impl std::error::Error for Miss {}

/// The link starts with the far end's greeting. Dropping the future or
/// stream must release the attempt and its carrier resources.
pub trait Road: Send + Sync {
    fn facts(&self) -> &Facts;
    /// Open one stream. Leave the session greeting for the caller.
    /// Return [`Miss::Again`] for a temporary failure.
    fn link(&self) -> BoxFuture<'_, Result<BoxedIo, Miss>>;

    /// The limits of a link that starts now, with what the carrier said on
    /// an earlier one. By default those of the facts, with no window.
    fn limits(&self) -> Limits {
        Limits { link_bytes: self.facts().data_limit, window: None }
    }

    /// The session ended: wait until the last bytes of its dropped link went
    /// out. A program exits after it, so a road whose link writes in a task
    /// of its own must wait here. The caller waits 2 s at most.
    fn settle(&self) -> BoxFuture<'_, ()> {
        Box::pin(std::future::ready(()))
    }
}

mod better;
mod carry;
#[cfg(feature = "derp")]
pub mod derp;
pub mod file;
mod health;
#[cfg(feature = "iroh")]
pub mod iroh;
mod leave;
mod limit;
pub mod measure;
#[cfg(feature = "relay")]
pub mod relay;
mod stand;
#[cfg(any(feature = "relay", feature = "derp", feature = "iroh"))]
mod tail;
mod ways;

pub use health::{Health, State};
pub use leave::Farewell;
pub use stand::{Admit, Door, DoorHealth, Open, Seen, Serving, Shared, Stand};
pub use ways::Ways;
