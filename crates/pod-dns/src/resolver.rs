//! The resolver of a consumer: its settings, its cache, its way to DNS over
//! HTTPS and its observer. It implements [`pod_core::Resolve`], which the
//! dial of `pod-proxy` asks.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, RwLock};

use pod_core::{BoxFuture, Class, Dial, Failure, NoObserver, Observer, Resolve, SOURCE_WAIT, Stage};
use pod_tls::Context;
use tokio::time::Instant;

use crate::cause::{Hint, Kind, Unresolved, Why};
use crate::kept::Kept;
use crate::memory::{Memory, now_ms, split};
use crate::order::{Found, Known, Source, resolve_in};
use crate::settings::{Settings, key};
use crate::way::Way;
use crate::{dns_safe, hosts};

/// The resolver: see the crate.
pub struct Resolver {
    settings: Settings,
    memory: Memory,
    /// The TLS of the binary and the way out to the resolvers of DNS over
    /// HTTPS; none: DNS over HTTPS is not asked.
    doh: Option<(Arc<Context>, Arc<dyn Dial>)>,
    observer: Arc<dyn Observer>,
    /// The connection kept for each resolver of the way.
    kept: Kept,
    /// The pin table in force: [`Settings::pins`] at the start, then each
    /// table of [`Resolver::set_pins`]. A swap of the `Arc`: a lookup reads
    /// one table, and a replacement never waits for a lookup.
    pins: RwLock<Arc<Vec<(String, IpAddr)>>>,
}

impl std::fmt::Debug for Resolver {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Resolver")
            .field("settings", &self.settings)
            .field("doh", &self.doh.as_ref().map(|(_, dial)| dial.label()))
            .finish_non_exhaustive()
    }
}

impl Resolver {
    /// A resolver of `settings` that asks no DNS over HTTPS: an IP literal,
    /// the pins, the system and the cache (podnet's chain with no DoH, for
    /// the host of a proxy and for the dial of DNS over HTTPS itself).
    pub fn new(settings: Settings) -> Resolver {
        let memory = Memory::new(settings.memory);
        let pins = RwLock::new(Arc::new(settings.pins.clone()));
        Resolver { settings, memory, doh: None, observer: Arc::new(NoObserver), kept: Kept::new(), pins }
    }

    /// The same resolver, which asks DNS over HTTPS through `dial`, with the
    /// TLS of `context`. The dial's own resolver must ask no DNS over HTTPS
    /// through it (a resolver of [`Resolver::new`]): a resolver's name, and
    /// the name of a proxy, then need no answer of the way that they open.
    pub fn with_doh(mut self, context: Arc<Context>, dial: Arc<dyn Dial>) -> Resolver {
        self.doh = Some((context, dial));
        self
    }

    /// The counter of the answers: one decision `dns` for each lookup, with
    /// the outcome of its source ([`Source::name`]) or `fail`.
    pub fn with_observer(mut self, observer: Arc<dyn Observer>) -> Resolver {
        self.observer = observer;
        self
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    /// Replace the pin table at run time: each name pinned later, and each
    /// pin dropped, counts from the next lookup. The table has a name and one
    /// of its addresses each ([`crate::parse_pins`]); the names are in lower
    /// case with no final dot as [`Settings::pins`] has them, and one that
    /// [`parse_pins`](crate::parse_pins) would refuse is dropped.
    pub fn set_pins(&self, pins: Vec<(String, IpAddr)>) {
        let pins = pins.into_iter().map(|(host, ip)| (key(&host), ip)).filter(|(host, _)| dns_safe(host)).collect();
        *self.pins.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(pins);
    }

    /// The pin table in force.
    pub fn pins(&self) -> Arc<Vec<(String, IpAddr)>> {
        self.pins.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The addresses pinned for `host` in the table in force, in order.
    fn pinned_for(&self, host: &str) -> Vec<IpAddr> {
        let host = key(host);
        self.pins().iter().filter(|(h, _)| *h == host).map(|(_, ip)| *ip).collect()
    }

    /// The cache of addresses and the record of the dialer's connections.
    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    /// Whether the resolver asks DNS over HTTPS.
    pub fn asks_doh(&self) -> bool {
        self.doh.is_some()
    }

    /// The way of the resolver to DNS over HTTPS, for the other questions
    /// ([`Way::srv`], [`Way::https`], [`Way::query`]); none with no way.
    pub fn way(&self) -> Option<Way<'_>> {
        self.doh.as_ref().map(|(context, dial)| Way {
            settings: &self.settings,
            context,
            dial: &**dial,
            kept: Some(&self.kept),
        })
    }

    /// The addresses to try for `host:port`, from the first source after
    /// `after` (from the start with none) that gives any: the dialer asks
    /// again when the addresses of a source that [falls back](Source::falls_back)
    /// did not connect. The error names every source that was tried.
    pub async fn find(&self, host: &str, port: u16, deadline: Instant, after: Option<Source>) -> Result<Found, String> {
        self.lookup(host, port, deadline, after).await.map_err(String::from)
    }

    /// [`Resolver::find`] with the failure of each source as a kind
    /// ([`Unresolved::causes`]) beside the line.
    pub async fn lookup(
        &self,
        host: &str,
        port: u16,
        deadline: Instant,
        after: Option<Source>,
    ) -> Result<Found, Unresolved> {
        let known = self.known(host);
        // DNS over HTTPS leaves the old addresses their turn.
        let doh_by =
            if known.old.is_empty() { deadline } else { deadline.checked_sub(SOURCE_WAIT).unwrap_or(deadline) };
        resolve_in(&known, host, port, after, self.system(host, port, deadline), self.doh_lookup(host, doh_by)).await
    }

    /// The addresses of `host`, with no port: the first source that gives
    /// any (podnet's `resolve`).
    pub async fn ips(&self, host: &str, deadline: Instant) -> Result<Vec<IpAddr>, String> {
        let found = self.find(host, 0, deadline, None).await?;
        Ok(found.addrs.iter().map(|a| a.ip()).collect())
    }

    /// What is known of `host` before the network is asked. The hosts file
    /// is read only when no IP address and no pin come before it.
    fn known(&self, host: &str) -> Known {
        let bare = host.trim_start_matches('[').trim_end_matches(']');
        let (fresh, old) = split(&self.memory.remembered(host), now_ms());
        let (literal, pins) = (bare.parse().ok(), self.pinned_for(host));
        let hosts = match &self.settings.hosts {
            Some(path) if literal.is_none() && pins.is_empty() && dns_safe(host) => hosts::read(path, host),
            _ => Vec::new(),
        };
        Known { literal, pins, hosts, fresh, old, asks: dns_safe(host), hints: self.hints(host) }
    }

    /// What the caller can do for `host` when no source answers. Only a name
    /// that is safe in a query can be pinned or listed in a hosts file. The
    /// table of pins is always open to the caller; a hosts file helps when
    /// none is read or the one set is absent.
    fn hints(&self, host: &str) -> Vec<Hint> {
        if !dns_safe(host) {
            return Vec::new();
        }
        let mut hints = vec![Hint::Pin];
        if self.settings.hosts.as_ref().is_none_or(|path| !path.exists()) {
            hints.push(Hint::HostsFile);
        }
        hints
    }

    /// The system resolver, within the bound of the settings and `deadline`.
    async fn system(&self, host: &str, port: u16, deadline: Instant) -> Result<Vec<SocketAddr>, Why> {
        let until = self.settings.system.map_or(deadline, |bound| deadline.min(Instant::now() + bound));
        let bound = until.saturating_duration_since(Instant::now());
        match tokio::time::timeout_at(until, tokio::net::lookup_host((host, port))).await {
            Ok(Ok(addrs)) => {
                let mut found: Vec<SocketAddr> = Vec::new();
                for addr in addrs {
                    if !found.contains(&addr) {
                        found.push(addr);
                    }
                }
                if found.is_empty() { Err(Why::new(Kind::NoAddress, "no address")) } else { Ok(found) }
            }
            // The words of getaddrinfo tell a name that is not there from a
            // resolver that did not answer; its error of I/O has no kind of
            // its own, so the words go to the caller as they are.
            Ok(Err(e)) => Err(Why::new(Kind::Said, e.to_string())),
            Err(_) => Err(Why::new(Kind::Timeout, format!("no answer in {} s", bound.as_secs()))),
        }
    }

    /// DNS over HTTPS through the way of the resolver, within the bound of
    /// the whole step ([`Settings::step`]) from its start and `deadline`, or
    /// why it is not asked.
    async fn doh_lookup(&self, host: &str, deadline: Instant) -> Result<Vec<IpAddr>, Why> {
        let until = self.settings.step.map_or(deadline, |bound| deadline.min(Instant::now() + bound));
        match self.way() {
            Some(way) => way.lookup_in(&self.settings.resolvers, host, until).await,
            None => Err(Why::new(Kind::NotAsked, "not asked for this name")),
        }
    }
}

impl Resolve for Resolver {
    fn label(&self) -> String {
        match self.doh {
            Some(_) => "the resolver of pod-dns".into(),
            None => "the resolver of pod-dns with no DNS over HTTPS".into(),
        }
    }

    fn resolve_from<'a>(
        &'a self,
        host: &'a str,
        port: u16,
        deadline: Instant,
        after: Option<pod_core::Source>,
    ) -> BoxFuture<'a, Result<pod_core::Found, Failure>> {
        Box::pin(async move {
            match self.lookup(host, port, deadline, after.and_then(Source::of)).await {
                Ok(found) => {
                    tracing::debug!(%host, source = found.source.name(), addrs = ?found.addrs, "resolved");
                    self.observer.decision("dns", found.source.name());
                    Ok(pod_core::Found { addrs: found.addrs, source: found.source.core(), more: found.more })
                }
                Err(unresolved) => {
                    self.observer.decision("dns", "fail");
                    let class = if Instant::now() >= deadline { Class::Timeout } else { Class::Unavailable };
                    // The cause holds the kind of each source; its line is
                    // the text, so the chain says it once.
                    Err(Failure::caused(Stage::Dns, class, unresolved.line().to_string(), unresolved))
                }
            }
        })
    }

    fn pinned(&self, host: &str) -> Vec<IpAddr> {
        self.pinned_for(host)
    }

    fn note_dialed(&self, host: &str, peer: SocketAddr, source: pod_core::Source) {
        if let Some(source) = Source::of(source) {
            self.memory.note_dialed(host, peer, source);
        }
    }
}

/// The read of a name's ECH list through the way of the resolver; with
/// none, each read fails, so the name goes plain (and `strict` refuses it).
#[cfg(feature = "ech")]
impl pod_tls::ech::Records for Resolver {
    fn ech_list<'a>(
        &'a self,
        name: &'a str,
        deadline: Instant,
    ) -> BoxFuture<'a, Result<Option<pod_tls::ech::Published>, String>> {
        Box::pin(async move {
            match self.way() {
                Some(way) => way.https(name, deadline).await.map(|found| found.map(Into::into)),
                None => Err("the resolver asks no DNS over HTTPS".into()),
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    /// podnet: a resolver with no way to DNS over HTTPS does not ask it, and
    /// says so; an IP address needs no step.
    #[tokio::test]
    async fn a_name_in_the_no_doh_scope_does_not_ask_doh() {
        let no_doh = Resolver::new(Settings::default());
        assert!(!no_doh.asks_doh());
        let deadline = Instant::now() + Duration::from_secs(20);
        let err = no_doh.ips("podnet-test.invalid", deadline).await.unwrap_err();
        assert!(err.contains("DNS over HTTPS: not asked"), "{err}");
        // The same failure as kinds: the system's (its kind is the host's),
        // then DNS over HTTPS, not asked.
        let unresolved = no_doh.lookup("podnet-test.invalid", 443, deadline, None).await.unwrap_err();
        let sources: Vec<Source> = unresolved.causes.iter().map(|c| c.source).collect();
        assert_eq!(sources, [Source::System, Source::Doh], "{unresolved}");
        let doh = unresolved.cause(Source::Doh).unwrap();
        assert_eq!((doh.kind, doh.words.as_str()), (Kind::NotAsked, "not asked for this name"));
        // A caller of the dial reads the kinds from the cause of the failure.
        let failed = no_doh.resolve("podnet-test.invalid", 443, deadline).await.unwrap_err();
        let (line, cause) = failed.into_root();
        let cause = cause.and_then(|c| c.downcast::<Unresolved>().ok()).expect("the kinds are the cause");
        assert_eq!(cause.cause(Source::Doh).map(|c| c.kind), Some(Kind::NotAsked));
        assert_eq!(line, cause.line(), "the chain says the line once");
        // An IP address needs no step.
        assert_eq!(no_doh.ips("[::1]", deadline).await.unwrap().len(), 1);
    }

    /// podssh: a dial through the resolver keeps the kinds of the failure,
    /// and each reader of the chain says the line once (T-1840).
    #[tokio::test]
    async fn a_dial_keeps_the_kinds_of_a_name_that_did_not_resolve() {
        let settings = pod_proxy::Settings::new("podssh", pod_proxy::ProxyChoice::Direct);
        let dialer = pod_proxy::Dialer::new(settings, Arc::new(Resolver::new(Settings::default())));
        let err = dialer.tcp("podnet-test.invalid", 443, Duration::from_secs(20)).await.unwrap_err();
        let unresolved = err.cause().and_then(|c| c.downcast_ref::<Unresolved>()).expect("the kinds are the cause");
        assert_eq!(unresolved.cause(Source::Doh).map(|c| c.kind), Some(Kind::NotAsked));
        assert!(err.to_string().ends_with(unresolved.line()), "the line stays: {err}");
        let failure = Failure::from(err.clone());
        assert_eq!(Unresolved::of_error(&failure), Some(unresolved));
        let joined = pod_core::failure::joined(&failure);
        assert_eq!(joined.matches(unresolved.line()).count(), 1, "{joined}");
    }

    /// A failed lookup of a name that can be pinned carries the hints; a
    /// hosts file that exists takes its hint away; a name that resolves
    /// carries none.
    #[tokio::test]
    async fn a_failed_lookup_carries_the_hints_and_the_line_stays() {
        let deadline = Instant::now() + Duration::from_secs(5);
        let resolver = Resolver::new(Settings::default());
        let miss = resolver.lookup("hint-test.invalid", 443, deadline, None).await.unwrap_err();
        assert_eq!(miss.hints(), [Hint::Pin, Hint::HostsFile]);
        assert!(miss.hints().iter().all(|h| !miss.line().contains(h.words())));
        assert_eq!(miss.to_string(), miss.line());
        let dir = std::env::temp_dir().join(format!("pod-dns-hint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("hosts");
        std::fs::write(&file, "192.0.2.1 other.test\n").unwrap();
        let settings = Settings { hosts: Some(file), ..Settings::default() };
        let miss = Resolver::new(settings).lookup("hint-test.invalid", 443, deadline, None).await.unwrap_err();
        assert_eq!(miss.hints(), [Hint::Pin]);
        let absent = Settings { hosts: Some(dir.join("none")), ..Settings::default() };
        let miss = Resolver::new(absent).lookup("hint-test.invalid", 443, deadline, None).await.unwrap_err();
        assert_eq!(miss.hints(), [Hint::Pin, Hint::HostsFile]);
        let miss = resolver.lookup("bad name", 443, deadline, None).await.unwrap_err();
        assert!(miss.hints().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
        assert!(resolver.lookup("192.0.2.7", 443, deadline, None).await.is_ok());
    }

    /// The counter of podnet's decisions: one `dns` decision for each lookup,
    /// with the word of its source, or `fail`.
    #[tokio::test]
    async fn each_lookup_is_one_decision_of_the_observer() {
        #[derive(Default)]
        struct Seen(std::sync::Mutex<Vec<(&'static str, String)>>);
        impl Observer for Seen {
            fn decision(&self, decision: &'static str, outcome: &str) {
                self.0.lock().unwrap().push((decision, outcome.to_string()));
            }
        }
        let seen = Arc::new(Seen::default());
        let pins = vec![("pinned.test".to_string(), "192.0.2.9".parse().unwrap())];
        // The failed lookup asks the resolver of the host: a refusal or a
        // silence, by the host. The test reads the decision, not its class.
        let settings = Settings { pins, system: Some(Duration::from_secs(2)), ..Settings::default() };
        let resolver = Resolver::new(settings).with_observer(seen.clone());
        let deadline = Instant::now() + Duration::from_secs(20);
        resolver.resolve("192.0.2.7", 443, deadline).await.unwrap();
        resolver.resolve("pinned.test", 443, deadline).await.unwrap();
        let failed = resolver.resolve("no+name.invalid", 443, deadline).await.unwrap_err();
        assert_eq!(failed.stage, Stage::Dns, "{failed}");
        assert!(matches!(failed.class, Class::Unavailable | Class::Timeout), "{failed}");
        let seen = seen.0.lock().unwrap().clone();
        let words: Vec<(&str, &str)> = seen.iter().map(|(d, o)| (*d, o.as_str())).collect();
        assert_eq!(words, [("dns", "literal"), ("dns", "pin"), ("dns", "fail")]);
    }

    /// podnet: a pin set while the process runs counts from the next lookup,
    /// and a replacement drops the pins of the table before it.
    #[tokio::test]
    async fn a_pin_table_replaced_at_run_time_counts_from_the_next_lookup() {
        let resolver = Resolver::new(Settings::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        let ip = |text: &str| text.parse::<IpAddr>().unwrap();
        assert!(resolver.pinned("late.test").is_empty());
        resolver.set_pins(vec![("Late.Test.".into(), ip("192.0.2.1"))]);
        assert_eq!(resolver.ips("late.test", deadline).await.unwrap(), vec![ip("192.0.2.1")]);
        resolver.set_pins(vec![("late.test".into(), ip("192.0.2.2")), ("late.test".into(), ip("2001:db8::2"))]);
        assert_eq!(resolver.ips("late.test", deadline).await.unwrap(), vec![ip("192.0.2.2"), ip("2001:db8::2")]);
        resolver.set_pins(Vec::new());
        assert!(resolver.pinned("late.test").is_empty());
        assert!(resolver.pins().is_empty());
    }

    /// The pins of the settings are the first table.
    #[test]
    fn the_pins_of_the_settings_are_the_first_table() {
        let pins = vec![("first.test".to_string(), "192.0.2.9".parse().unwrap())];
        let resolver = Resolver::new(Settings { pins, ..Settings::default() });
        assert_eq!(resolver.pinned("first.test").len(), 1);
    }

    /// podnet: an IP address is its own address, in brackets or not.
    #[tokio::test]
    async fn an_ip_address_is_used_as_it_is() {
        let resolver = Resolver::new(Settings::default());
        let deadline = Instant::now() + Duration::from_secs(5);
        assert_eq!(resolver.ips("192.0.2.7", deadline).await.unwrap(), vec!["192.0.2.7".parse::<IpAddr>().unwrap()]);
        assert_eq!(resolver.ips("[::1]", deadline).await.unwrap(), vec!["::1".parse::<IpAddr>().unwrap()]);
    }
}
