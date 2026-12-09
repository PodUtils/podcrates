//! A store behind the [`super::Cache`], so that a consumer keeps the lists
//! and the misses with their time to live across processes. The store
//! gives and takes the time that is left, never an instant; a consumer that
//! writes a file turns it into a wall-clock expiry with [`expires_at`] and
//! back with [`left_until`], which refuses a time too far ahead.

use std::time::Duration;

use base64::Engine as _;

use super::cache::{CEILING, Lookup, Why};

/// Where a consumer keeps what the cache read. Each call is best effort: a
/// failed load is no entry, and a failed save is lost without a word.
pub trait Store: Send + Sync {
    /// What is stored for the key `name` and the time that is left for it.
    fn load(&self, name: &str) -> Option<(Lookup, Duration)>;
    /// Store `found` for `name` for `ttl`.
    fn save(&self, name: &str, found: &Lookup, ttl: Duration);
    /// Drop what is stored for `name`: its sealed hello failed.
    fn forget(&self, _name: &str) {}
}

impl Lookup {
    /// The text form of a list or of a name with no list, one line with no
    /// space inside the list: `list BASE64` or `none`. A failed read and a
    /// cooled name are not stored: they give `None`.
    pub fn to_text(&self) -> Option<String> {
        match self {
            Lookup::List(list) => Some(format!("list {}", base64::engine::general_purpose::STANDARD.encode(list))),
            Lookup::None(Why::NotPublished) => Some("none".to_string()),
            Lookup::None(Why::ReadFailed(_) | Why::Cooled) => None,
        }
    }

    /// The value of [`Lookup::to_text`], or `None` for any other text.
    pub fn from_text(text: &str) -> Option<Lookup> {
        let text = text.trim();
        if text == "none" {
            return Some(Lookup::None(Why::NotPublished));
        }
        let list = base64::engine::general_purpose::STANDARD.decode(text.strip_prefix("list ")?.trim()).ok()?;
        (!list.is_empty()).then_some(Lookup::List(list))
    }
}

/// The wall-clock second at which an entry of `ttl` ends, from `now` in
/// seconds since the epoch.
pub fn expires_at(now: u64, ttl: Duration) -> u64 {
    now.saturating_add(ttl.as_secs())
}

/// The time left until `expires` from `now` (both in seconds since the
/// epoch), or `None` when it has passed or is more than [`CEILING`] ahead: a
/// stored time that a user or a clock set far ahead must not hold a list.
pub fn left_until(expires: u64, now: u64) -> Option<Duration> {
    let left = Duration::from_secs(expires.checked_sub(now)?);
    (!left.is_zero() && left <= CEILING).then_some(left)
}
