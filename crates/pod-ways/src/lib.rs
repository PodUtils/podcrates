//! Client road selection and node door supervision for a resumable session.

use pod_core::{BoxFuture, BoxedIo};

/// The caller supplies these facts once per road or door.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Facts {
    pub id: String,
    pub kind: String,
    pub provider: String,
    pub cost: u32,
    pub rescue_only: bool,
    /// The carrier's data limit in bytes, if known.
    pub data_limit: Option<u64>,
}

/// A failure to get a link. A permanent failure applies to this road alone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Miss {
    Again(String),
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
}

mod health;
mod stand;
mod ways;

pub use health::{Health, State};
pub use stand::{Door, Serving, Shared, Stand};
pub use ways::Ways;
