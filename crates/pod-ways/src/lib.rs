//! Client road selection and node door supervision for a resumable session.

use pod_core::{BoxFuture, BoxedIo};
use pod_session::Settings;

/// The caller supplies these facts once per road or door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub id: String,
    pub kind: String,
    /// Who runs the servers of the road, one name for each party: two roads
    /// with the same provider fall together.
    pub provider: String,
    pub cost: u32,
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

/// A failure of a road or a door. None takes it out for good.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Miss {
    /// Each failure that can pass: the default. A dial, a name, a clock, a
    /// certificate, a timeout, a relay that is full or restarts, and each
    /// HTTP status, 401, 403, 404 and 410 too: a proxy, a filter or a relay
    /// that starts gives those for a road that is good a minute later.
    Again(String),
    /// The far party said in words of its own protocol that this pair, key or
    /// ticket is over, or the configuration cannot work. The road or the door
    /// is asked again seldom, from 1 to 15 minutes apart.
    Over(String),
}

impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Again(reason) | Self::Over(reason) => f.write_str(reason),
        }
    }
}
impl std::error::Error for Miss {}

/// The link starts with the far end's greeting. Dropping the future or
/// stream must release the attempt and its carrier resources.
pub trait Road: Send + Sync {
    fn facts(&self) -> &Facts;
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
mod health;
mod leave;
mod stand;
mod ways;

pub use health::{Health, State};
pub use leave::Farewell;
pub use stand::{Admit, Door, DoorHealth, Open, Seen, Serving, Shared, Stand};
pub use ways::Ways;
