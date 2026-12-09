//! The order in which a [`crate::Resolver`] asks the sources of a name's
//! addresses, as the crate's comment gives it, apart from the asking of the
//! two sources that need the network, so that a test stands in for them.

use std::future::Future;
use std::net::{IpAddr, SocketAddr};

use crate::cause::{Cause, Hint, Kind, Unresolved, Why};
use crate::line::{Phrase, fit};

/// Where an address came from, in the order that a resolver asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// The name is an IP address.
    Literal,
    /// An address pinned for the name ([`crate::Settings::pins`]).
    Pin,
    /// An address of the name in the hosts file ([`crate::Settings::hosts`]).
    Hosts,
    /// The system resolver.
    System,
    /// An address that carried a session, younger than [`crate::FRESH`].
    Cache,
    /// DNS over HTTPS.
    Doh,
    /// An address that carried a session, older than [`crate::FRESH`].
    OldCache,
}

impl Source {
    /// The sources, in the order asked.
    pub const ORDER: [Source; 7] =
        [Source::Literal, Source::Pin, Source::Hosts, Source::System, Source::Cache, Source::Doh, Source::OldCache];

    /// The sources by their rank in `pod-core` ([`Source::core`]): the
    /// first three are those of `pod-proxy`'s system resolver, and a source
    /// added to the order takes the next free rank.
    const RANKS: [Source; 7] =
        [Source::Literal, Source::Pin, Source::System, Source::Cache, Source::Doh, Source::OldCache, Source::Hosts];

    /// The source in a few words, as a doctor names it.
    pub fn words(self) -> &'static str {
        match self {
            Source::Literal => "an IP address in place of the name",
            Source::Pin => "a pinned address",
            Source::Hosts => "the hosts file",
            Source::System => "the system resolver",
            Source::Cache => "the cache of addresses that carried a session",
            Source::Doh => "DNS over HTTPS",
            Source::OldCache => "an old address of the cache, tried last",
        }
    }

    /// The source in one word, for a log line and a counter (podnet's words
    /// of its steps: `pin`, `system`, `doh`).
    pub fn name(self) -> &'static str {
        match self {
            Source::Literal => "literal",
            Source::Pin => "pin",
            Source::Hosts => "hosts",
            Source::System => "system",
            Source::Cache => "cache",
            Source::Doh => "doh",
            Source::OldCache => "old-cache",
        }
    }

    /// Whether a dial asks the sources after this one when none of its
    /// addresses connects: the cache's may be stale, and DNS over HTTPS
    /// leaves the old addresses their turn. The system resolver's answer is
    /// the system's, and a pin, an IP address or a line of the hosts file is
    /// the user's.
    pub fn falls_back(self) -> bool {
        matches!(self, Source::Cache | Source::Doh)
    }

    /// The source as `pod-core` names it: its rank, and its
    /// [`Source::name`]. The ranks of the first three are those of
    /// `pod-proxy`'s system resolver (literal 0, pin 1, system 2); the
    /// hosts file is 6.
    pub fn core(self) -> pod_core::Source {
        let rank = Source::RANKS.iter().position(|s| *s == self).unwrap_or_default() as u8;
        pod_core::Source { rank, name: self.name() }
    }

    /// The source of a `pod-core` source, by its rank.
    pub fn of(source: pod_core::Source) -> Option<Source> {
        Source::RANKS.get(usize::from(source.rank)).copied()
    }
}

/// The addresses of one source, and whether a source after it may give
/// more when none of them connects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub addrs: Vec<SocketAddr>,
    pub source: Source,
    pub more: bool,
}

/// What is known of a name before the network is asked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Known {
    pub literal: Option<IpAddr>,
    pub pins: Vec<IpAddr>,
    /// The addresses of the name in the hosts file.
    pub hosts: Vec<IpAddr>,
    pub fresh: Vec<IpAddr>,
    pub old: Vec<IpAddr>,
    /// Whether DNS over HTTPS may be asked: the name is safe in a query.
    pub asks: bool,
    /// What the caller can do when no source gives an address.
    pub hints: Vec<Hint>,
}

impl Known {
    fn has(&self, source: Source) -> bool {
        match source {
            Source::Literal => self.literal.is_some(),
            Source::Pin => !self.pins.is_empty(),
            Source::Hosts => !self.hosts.is_empty(),
            Source::System => true,
            Source::Cache => !self.fresh.is_empty(),
            Source::Doh => self.asks,
            Source::OldCache => !self.old.is_empty(),
        }
    }
}

/// The first source after `after` (from the start with none) that has
/// something to give. An IP address, a pin and the hosts file end the
/// order: nothing is asked after them.
pub(crate) fn next(after: Option<Source>, known: &Known) -> Option<Source> {
    if matches!(after, Some(Source::Literal | Source::Pin | Source::Hosts)) {
        return None;
    }
    let start = after.and_then(|s| Source::ORDER.iter().position(|o| *o == s)).map_or(0, |i| i + 1);
    Source::ORDER[start..].iter().copied().find(|s| known.has(*s))
}

/// The addresses of the first source after `after` over what is `known`,
/// with the asking of the system resolver and of DNS over HTTPS given: each
/// is awaited at most once, and only when the order reaches it. The caller
/// names the host ("could not resolve HOST: ..."), so the line of the error
/// says only what each source answered, in the bytes that [`most`] gives
/// for `host`; the error keeps the kind and the whole words of each source.
pub(crate) async fn resolve_in<S, D>(
    known: &Known,
    host: &str,
    port: u16,
    after: Option<Source>,
    system: S,
    doh: D,
) -> Result<Found, Unresolved>
where
    S: Future<Output = Result<Vec<SocketAddr>, Why>>,
    D: Future<Output = Result<Vec<IpAddr>, Why>>,
{
    let (mut system, mut doh) = (Some(system), Some(doh));
    let at = |ips: &[IpAddr]| ips.iter().map(|ip| SocketAddr::new(*ip, port)).collect::<Vec<_>>();
    let mut reasons: Vec<Phrase> = Vec::new();
    let mut causes: Vec<Cause> = Vec::new();
    let mut source = after;
    while let Some(asked) = next(source, known) {
        source = Some(asked);
        let got = match asked {
            Source::Literal => Ok(at(known.literal.as_slice())),
            Source::Pin => Ok(at(&known.pins)),
            Source::Hosts => Ok(at(&known.hosts)),
            Source::Cache => Ok(at(&known.fresh)),
            Source::OldCache => Ok(at(&known.old)),
            Source::System => match system.take() {
                Some(ask) => ask.await,
                None => continue,
            },
            Source::Doh => match doh.take() {
                Some(ask) => ask.await.map(|ips| at(&ips)),
                None => continue,
            },
        };
        let why = match got {
            Ok(addrs) if !addrs.is_empty() => {
                let more = asked.falls_back() && next(Some(asked), known).is_some();
                return Ok(Found { addrs, source: asked, more });
            }
            Ok(_) => Why::new(Kind::NoAddress, format!("{}: no addresses", asked.words())),
            Err(why) => why,
        };
        causes.push(Cause { source: asked, kind: why.kind, words: why.phrase.to_string() });
        reasons.push(match asked {
            Source::System => why.phrase.led("system resolver: "),
            Source::Doh => why.phrase.led("DNS over HTTPS: "),
            _ => why.phrase,
        });
    }
    let line = if reasons.is_empty() { "no source gave an address".into() } else { fit(reasons, most(host)) };
    Err(Unresolved::new(causes, line, known.hints.clone()))
}

/// The most bytes of the line of the dialer, `could not resolve HOST: ` and
/// the failures of the sources (`pod_proxy::DialError::Resolve`). The
/// failures of a long name get fewer bytes, so that podnet's line of a name
/// of 63 bytes (`podnet: connecting to HOST:PORT: ` and this line) stays
/// under its 300 bytes; a name of 15 bytes keeps the two causes of
/// PodUtils/podnet#753 whole.
pub(crate) const LINE: usize = 206;

/// The fewest bytes of the failures, for a name too long for [`LINE`]: the
/// leads of each source and the class of each cause fit.
pub(crate) const LEAST: usize = 112;

/// The words of the dialer before the name.
const DIALER: &str = "could not resolve ";

/// The most bytes of the failures of the sources for `host`: [`LINE`] less
/// the words of the dialer, at least [`LEAST`].
pub(crate) fn most(host: &str) -> usize {
    LINE.saturating_sub(DIALER.len() + host.len() + ": ".len()).max(LEAST)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn ips(list: &[&str]) -> Vec<IpAddr> {
        list.iter().map(|s| s.parse().unwrap()).collect()
    }

    fn at(list: &[&str]) -> Vec<SocketAddr> {
        ips(list).into_iter().map(|ip| SocketAddr::new(ip, 443)).collect()
    }

    /// The order over `known`, with the answers of the system resolver and
    /// of DNS over HTTPS given; and the sources of the network that it asked,
    /// in turn.
    async fn run(
        known: &Known,
        after: Option<Source>,
        system: Result<Vec<SocketAddr>, String>,
        doh: Result<Vec<IpAddr>, String>,
    ) -> (Result<Found, Unresolved>, Vec<&'static str>) {
        let asked = RefCell::new(Vec::new());
        let found = resolve_in(
            known,
            "example.com",
            443,
            after,
            async {
                asked.borrow_mut().push("system");
                system.map_err(|e| Why::new(Kind::Said, e))
            },
            async {
                asked.borrow_mut().push("doh");
                doh.map_err(|e| Why::new(Kind::Unreachable, e))
            },
        )
        .await;
        (found, asked.into_inner())
    }

    /// Each source of the order keeps its place through `pod-core`
    /// (podssh's glue of pod-proxy, `podssh-ws/src/dial.rs`).
    #[test]
    fn each_source_of_the_order_comes_back_as_it_went() {
        for source in Source::ORDER {
            assert_eq!(Source::of(source.core()), Some(source), "{source:?}");
        }
        assert_eq!(Source::of(pod_core::Source { rank: 7, name: "other" }), None);
        // The first three are those of pod-proxy's system resolver.
        assert_eq!(Source::Literal.core(), pod_proxy::resolve::LITERAL);
        assert_eq!(Source::Pin.core(), pod_proxy::resolve::PIN);
        assert_eq!(Source::System.core(), pod_proxy::resolve::SYSTEM);
    }

    fn cached() -> Known {
        Known { fresh: ips(&["192.0.2.7"]), old: ips(&["192.0.2.8"]), asks: true, ..Known::default() }
    }

    /// The system resolver first; after its failure the cache's fresh
    /// addresses, before DNS over HTTPS, which is not asked then.
    #[tokio::test]
    async fn the_cache_comes_after_the_system_resolver_and_before_dns_over_https() {
        let (found, asked) = run(&cached(), None, Ok(at(&["198.51.100.1"])), Ok(ips(&["203.0.113.1"]))).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more), (Source::System, at(&["198.51.100.1"]), false));
        assert_eq!(asked, ["system"], "the system's answer ends the order");
        let (found, asked) = run(&cached(), None, Err("no such host".into()), Ok(ips(&["203.0.113.1"]))).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more), (Source::Cache, at(&["192.0.2.7"]), true));
        assert_eq!(asked, ["system"], "DNS over HTTPS is not asked before the cache");
    }

    /// When the cache's addresses did not connect: DNS over HTTPS, then the
    /// old addresses when it fails; and with nothing fresh, DNS over HTTPS
    /// right after the system resolver.
    #[tokio::test]
    async fn dns_over_https_comes_next_and_the_old_addresses_last() {
        let (found, asked) = run(&cached(), Some(Source::Cache), Err("x".into()), Ok(ips(&["203.0.113.1"]))).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more), (Source::Doh, at(&["203.0.113.1"]), true));
        assert_eq!(asked, ["doh"]);
        let (found, asked) = run(&cached(), Some(Source::Cache), Err("x".into()), Err("timed out".into())).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more), (Source::OldCache, at(&["192.0.2.8"]), false));
        assert_eq!(asked, ["doh"]);
        let stale = Known { old: ips(&["192.0.2.8"]), asks: true, ..Known::default() };
        let (found, asked) = run(&stale, None, Err("x".into()), Ok(ips(&["203.0.113.1"]))).await;
        assert_eq!(found.unwrap().source, Source::Doh);
        assert_eq!(asked, ["system", "doh"]);
        let (found, _) = run(&stale, Some(Source::OldCache), Err("x".into()), Err("y".into())).await;
        let unresolved = found.unwrap_err();
        assert_eq!(unresolved.line(), "no source gave an address", "nothing after the last");
        assert!(unresolved.causes.is_empty());
    }

    /// An IP address, a pin and the hosts file ask nothing; a failure names each source in
    /// turn, as the dialer's error did before the cache; a name unsafe in a
    /// query asks no resolver of DNS over HTTPS.
    #[tokio::test]
    async fn literals_and_pins_ask_nothing_and_a_failure_names_each_source() {
        let literal = Known { literal: Some("192.0.2.1".parse().unwrap()), asks: true, ..Known::default() };
        let (found, asked) = run(&literal, None, Err("x".into()), Err("y".into())).await;
        assert_eq!((found.unwrap().source, asked.len()), (Source::Literal, 0));
        let pinned = Known { pins: ips(&["192.0.2.9"]), fresh: ips(&["192.0.2.7"]), asks: true, ..Known::default() };
        let (found, asked) = run(&pinned, None, Err("x".into()), Err("y".into())).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more, asked.len()), (Source::Pin, at(&["192.0.2.9"]), false, 0));
        let nothing = Known { asks: true, ..Known::default() };
        let (found, _) = run(&nothing, None, Err("Name or service not known".into()), Err("no answer".into())).await;
        let unresolved = found.unwrap_err();
        assert_eq!(unresolved.line(), "system resolver: Name or service not known; DNS over HTTPS: no answer");
        let kinds: Vec<(Source, Kind, &str)> =
            unresolved.causes.iter().map(|c| (c.source, c.kind, c.words.as_str())).collect();
        assert_eq!(
            kinds,
            [(Source::System, Kind::Said, "Name or service not known"), (Source::Doh, Kind::Unreachable, "no answer")]
        );
        // A line of the hosts file comes before the system and DNS over
        // HTTPS, which are not asked, and ends the order.
        let hosts = Known { hosts: ips(&["192.0.2.5"]), fresh: ips(&["192.0.2.7"]), asks: true, ..Known::default() };
        let (found, asked) = run(&hosts, None, Ok(at(&["198.51.100.1"])), Ok(ips(&["203.0.113.1"]))).await;
        let found = found.unwrap();
        assert_eq!((found.source, found.addrs, found.more, asked.len()), (Source::Hosts, at(&["192.0.2.5"]), false, 0));
        assert_eq!(next(Some(Source::Hosts), &hosts), None);
        let unsafe_name = Known::default();
        let (found, asked) = run(&unsafe_name, None, Err("bad name".into()), Ok(ips(&["203.0.113.1"]))).await;
        assert_eq!((found.unwrap_err().to_string(), asked), ("system resolver: bad name".to_string(), vec!["system"]));
    }
}
