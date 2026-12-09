//! Why a name did not resolve, as kinds: each source that was asked, what
//! kind of failure it had and its own words. A consumer says each source in
//! its own words with no read of the line ([`Unresolved::causes`]); the line
//! of the dialer stays the [`Display`](std::fmt::Display) of the error.

use std::fmt;

use pod_proxy::Missed;

use crate::line::Phrase;
use crate::order::Source;

/// The kind of failure of one source of a name's addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// The source answered: the name has no address (NXDOMAIN, or an answer
    /// with no address record).
    NoAddress,
    /// The source answered with an error in its own words: the error of the
    /// system resolver, or a DNS status such as SERVFAIL.
    Said,
    /// No resolver of the source could be reached: the connection, TLS, or
    /// the HTTP status of a busy server failed.
    Unreachable,
    /// The source gave no answer in time.
    Timeout,
    /// The resolvers answered, but not in a form that the crate reads.
    Unreadable,
    /// The source was not asked: the resolver has no way to it, it has no
    /// resolver, or the name is not a DNS name.
    NotAsked,
}

impl Kind {
    /// The kind in one word, for a log line and a counter.
    pub fn name(self) -> &'static str {
        match self {
            Kind::NoAddress => "no-address",
            Kind::Said => "said",
            Kind::Unreachable => "unreachable",
            Kind::Timeout => "timeout",
            Kind::Unreadable => "unreadable",
            Kind::NotAsked => "not-asked",
        }
    }

    /// The kind of a source over the kinds of its resolvers: an answer
    /// comes before a way that failed. One resolver that says that the name
    /// has no address is an answer; a source whose resolvers all ran out of
    /// time timed out; another mix of failures of the way is `Unreachable`.
    pub(crate) fn over(kinds: &[Kind]) -> Kind {
        for kind in [Kind::NoAddress, Kind::Said, Kind::Unreadable] {
            if kinds.contains(&kind) {
                return kind;
            }
        }
        match kinds {
            [] => Kind::NotAsked,
            _ if kinds.iter().all(|k| *k == Kind::Timeout) => Kind::Timeout,
            _ => Kind::Unreachable,
        }
    }
}

/// The failure of one source: which source, the kind, and the words of the
/// source in full (no brief form of the line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Cause {
    pub source: Source,
    pub kind: Kind,
    pub words: String,
}

/// A thing that the caller can do for a name that did not resolve. A hint
/// names no option of a command line: a consumer maps it to its own option,
/// or uses [`Hint::words`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Hint {
    /// The caller can pin an address for the name ([`crate::Settings::pins`],
    /// [`crate::Resolver::set_pins`]).
    Pin,
    /// The caller can give the name in a hosts file: the resolver reads none
    /// ([`crate::Settings::hosts`] is `None`), or the file is absent.
    HostsFile,
}

impl Hint {
    /// The hint in words that name no option of a consumer.
    pub fn words(self) -> &'static str {
        match self {
            Hint::Pin => "a pinned address lets this run skip the resolver",
            Hint::HostsFile => "a line for this name in a hosts file lets this run skip the resolver",
        }
    }
}

/// A name that did not resolve: the failure of each source that was asked,
/// in the order asked, and the line of the dialer, in the bytes that the
/// dialer gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unresolved {
    pub causes: Vec<Cause>,
    line: String,
    hints: Vec<Hint>,
}

impl Unresolved {
    pub(crate) fn new(causes: Vec<Cause>, line: String, hints: Vec<Hint>) -> Unresolved {
        Unresolved { causes, line, hints }
    }

    /// What the caller can do about the name, in the order [`Hint`] lists:
    /// set when no source gave an address. The hints are not in the
    /// [`line`](Unresolved::line).
    pub fn hints(&self) -> &[Hint] {
        &self.hints
    }

    /// The line of the dialer: each source and its words, joined with `; `.
    pub fn line(&self) -> &str {
        &self.line
    }

    /// The failure of `source`, when it was asked.
    pub fn cause(&self, source: Source) -> Option<&Cause> {
        self.causes.iter().find(|c| c.source == source)
    }

    /// The kinds in the chain of causes of `error`: an `Unresolved` in the
    /// chain, or the typed cause of a [`pod_proxy::DialError`] of the chain
    /// (the failure of a dial, a `pod_ws::ConnectError`).
    pub fn of_error<'a>(error: &'a (dyn std::error::Error + 'static)) -> Option<&'a Unresolved> {
        let mut next = Some(error);
        while let Some(e) = next {
            if let Some(unresolved) = e.downcast_ref::<Unresolved>() {
                return Some(unresolved);
            }
            let dial = e.downcast_ref::<pod_proxy::DialError>();
            if let Some(unresolved) = dial.and_then(|d| d.cause()).and_then(|c| c.downcast_ref::<Unresolved>()) {
                return Some(unresolved);
            }
            next = e.source();
        }
        None
    }
}

impl fmt::Display for Unresolved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.line)
    }
}

impl std::error::Error for Unresolved {}

/// The line alone, for a caller that keeps a `String`.
impl From<Unresolved> for String {
    fn from(unresolved: Unresolved) -> String {
        unresolved.line
    }
}

/// Why one source gave no address: its kind, and its words in parts for
/// the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Why {
    pub kind: Kind,
    pub phrase: Phrase,
}

impl Why {
    pub(crate) fn new(kind: Kind, phrase: impl Into<Phrase>) -> Why {
        Why { kind, phrase: phrase.into() }
    }
}

/// Why one resolver of DNS over HTTPS gave no address: the words and the
/// cut of [`Missed`], and the kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Fault {
    pub missed: Missed,
    pub kind: Kind,
}

impl Fault {
    pub(crate) fn new(kind: Kind, missed: Missed) -> Fault {
        Fault { missed, kind }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An answer comes before a way that failed, and a source whose
    /// resolvers all ran out of time timed out.
    #[test]
    fn the_kind_of_a_source_comes_from_the_kinds_of_its_resolvers() {
        use Kind::*;
        assert_eq!(Kind::over(&[]), NotAsked);
        assert_eq!(Kind::over(&[Unreachable, NoAddress, Timeout]), NoAddress);
        assert_eq!(Kind::over(&[Unreachable, Said]), Said);
        assert_eq!(Kind::over(&[Unreadable, Unreachable]), Unreadable);
        assert_eq!(Kind::over(&[Timeout, Timeout]), Timeout);
        assert_eq!(Kind::over(&[Timeout, Unreachable]), Unreachable);
        let names: Vec<&str> =
            [NoAddress, Said, Unreachable, Timeout, Unreadable, NotAsked].iter().map(|k| k.name()).collect();
        assert_eq!(names, ["no-address", "said", "unreachable", "timeout", "unreadable", "not-asked"]);
    }
}
