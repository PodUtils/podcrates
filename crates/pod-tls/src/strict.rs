//! The typed cause of a refusal under strict ECH: no plain hello went, so
//! the connection failed. A caller that reads the cause never reads the
//! words, and never takes the failure for a fault of TLS that a plain road
//! can pass (a cleartext road would send what ECH hides).

use std::fmt;

use pod_core::{Class, Failure, Stage};

/// Why strict ECH ended a connection to `name`: `why` is the reason that no
/// sealed hello went (no list, a refused hello), and the display is the
/// whole line, with the word that the user gave for strict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrictRefused {
    pub name: String,
    pub why: String,
    words: String,
}

impl StrictRefused {
    /// The refusal of `name` for `why`, in the `words` of the line (the
    /// failure of a road is made here; a consumer makes one for its tests).
    pub fn new(name: &str, why: String, words: String) -> StrictRefused {
        StrictRefused { name: name.to_string(), why, words }
    }

    /// The failure of this refusal: at the TLS stage, with this cause kept
    /// for [`StrictRefused::of`].
    pub fn failure(self) -> Failure {
        let words = self.words.clone();
        Failure::said(Stage::Tls, Class::Unavailable, words, self)
    }

    /// The refusal in the causes of `failure`, when it is one.
    pub fn of(failure: &Failure) -> Option<&StrictRefused> {
        let mut next = std::error::Error::source(failure);
        while let Some(e) = next {
            if let Some(strict) = e.downcast_ref::<StrictRefused>() {
                return Some(strict);
            }
            next = e.source();
        }
        None
    }
}

impl fmt::Display for StrictRefused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.words)
    }
}

impl std::error::Error for StrictRefused {}
