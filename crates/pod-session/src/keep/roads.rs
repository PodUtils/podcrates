//! The numbers of the relays that the links of a keeper's sessions go over
//! ([`crate::Settings::road`]). The count is the keeper's, as a session goes
//! from one of its relays to another: no two of them have one number.

use std::sync::atomic::{AtomicU64, Ordering};

use super::Keeper;

/// The numbers given so far.
#[derive(Debug, Default)]
pub(super) struct Roads(AtomicU64);

impl<A> Keeper<A> {
    /// A number that no relay of this keeper has yet, from 1.
    pub fn next_road(&self) -> u64 {
        self.roads.0.fetch_add(1, Ordering::Relaxed) + 1
    }
}
