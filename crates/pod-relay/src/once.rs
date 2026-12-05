//! The record of credentials of one use in memory: a bearer of a grant and a
//! lease each take a key of 32 bytes once, until the end of its life. An
//! entry whose end passed goes before each new one, so the record holds the
//! live entries alone, and a full record refuses a new key: it never drops a
//! live one, which would give that key a second use.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};

/// Why a key was not recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NotTaken {
    /// The key is in the record: it was used.
    Used,
    /// The record holds its limit of live entries.
    Full,
}

/// The keys of one use, each with the end of its life.
pub(crate) struct Record {
    seen: Mutex<HashMap<[u8; 32], u64>>,
    limit: usize,
}

impl Record {
    /// A record of at most `limit` live entries.
    pub(crate) fn with_limit(limit: usize) -> Record {
        Record { seen: Mutex::default(), limit }
    }

    /// The count of live and ended entries, for a `Debug` that shows no key.
    pub(crate) fn held(&self) -> usize {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// The limit of live entries.
    pub(crate) fn limit(&self) -> usize {
        self.limit
    }

    /// Take `key` until `until`, at `now` (seconds since the epoch): `Ok`
    /// once for each key.
    pub(crate) fn take(&self, key: [u8; 32], until: u64, now: u64) -> Result<(), NotTaken> {
        let mut seen = self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        seen.retain(|_, end| *end > now);
        if seen.contains_key(&key) {
            return Err(NotTaken::Used);
        }
        if seen.len() >= self.limit {
            return Err(NotTaken::Full);
        }
        seen.insert(key, until);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A key goes once; after its end it goes from the record, and a full
    /// record refuses a new key but keeps each live one.
    #[test]
    fn a_key_goes_once_and_a_full_record_keeps_each_live_key() {
        let record = Record::with_limit(1);
        assert_eq!(record.take([1; 32], 100, 10), Ok(()));
        assert_eq!(record.take([1; 32], 100, 50), Err(NotTaken::Used));
        assert_eq!(record.take([2; 32], 100, 50), Err(NotTaken::Full));
        assert_eq!(record.take([2; 32], 200, 100), Ok(()), "the first key's end passed");
        assert_eq!(record.held(), 1);
    }
}
