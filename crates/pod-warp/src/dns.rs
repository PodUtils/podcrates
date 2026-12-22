//! Names inside the tunnel: the questions go to Cloudflare's resolver,
//! reached through WARP as the target is, in the wire form of `pod-dns`. The
//! A and the AAAA question go at the same time, each first over UDP (one
//! round trip) and over TCP (RFC 7766, a length of two bytes before each
//! message) when UDP gives no answer or a truncated one. A [`DnsCache`]
//! keeps each answer for its TTL. The host of a cage resolves no name
//! itself, and a proxy would see each name, so the tunnel's own way out
//! answers.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Mutex;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_dns::wire;
use tokio::time::Instant;

use crate::net::WarpNet;

mod ask;
use ask::{Answer, Asked};

/// Cloudflare's resolvers, the first of each family first; the tunnel
/// reaches them as any address.
pub const RESOLVERS: [IpAddr; 4] = [
    IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)),
    IpAddr::V4(Ipv4Addr::new(1, 0, 0, 1)),
    IpAddr::V6(Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1111)),
    IpAddr::V6(Ipv6Addr::new(0x2606, 0x4700, 0x4700, 0, 0, 0, 0, 0x1001)),
];

/// The DNS port.
pub const PORT: u16 = 53;

/// The longest time that a [`DnsCache`] keeps an answer, whatever its TTL.
pub const MAX_TTL: Duration = Duration::from_secs(300);
/// The most answers that a [`DnsCache`] keeps.
pub const MAX_CACHE_ENTRIES: usize = 1024;
/// The longest wait for an answer over UDP; then the question goes over TCP.
/// It is at most half of the time that is left, so that TCP has time.
pub const UDP_TIMEOUT: Duration = Duration::from_millis(1200);

/// The answers of the names that one view asked for: one session, or the
/// sessions of one device with the same resolvers and the same rules (the
/// lanes of a pool). Two views do not share a cache: an answer can depend
/// on the way that it took. A cache keeps the A and the AAAA answer of a
/// name apart, each for its TTL and at most [`MAX_TTL`]; a TTL of zero is
/// for one lookup only. An answer with no address of a family stays for
/// its negative TTL (the SOA record of the answer, RFC 2308); with no SOA
/// record, it is not kept.
#[derive(Default)]
pub struct DnsCache {
    entries: Mutex<HashMap<Key, (Vec<IpAddr>, Instant)>>,
}

/// A name, in lower case with no final dot, and the type of its question.
type Key = (String, u16);

impl DnsCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// The addresses of the `kind` (A or AAAA) answer for `name`, while its
    /// TTL runs. An empty list: the name has no address of the family.
    pub fn get(&self, name: &str, kind: u16) -> Option<Vec<IpAddr>> {
        let key = (normalize(name), kind);
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        match map.get(&key) {
            Some((ips, expires)) if *expires > Instant::now() => Some(ips.clone()),
            Some(_) => {
                map.remove(&key);
                None
            }
            None => None,
        }
    }

    /// Keep the `kind` answer `ips` for `name` for `ttl` seconds, at most
    /// [`MAX_TTL`]. No TTL or a TTL of zero keeps nothing. An empty `ips`
    /// keeps the answer "no address of this family" (with the negative
    /// TTL of the answer).
    pub fn put(&self, name: &str, kind: u16, ips: &[IpAddr], ttl: Option<u32>) {
        self.put_at(name, kind, ips, ttl, Instant::now());
    }

    /// [`DnsCache::put`] of an answer that came at `at`: its TTL counts from
    /// then. An answer with no time takes the place of an older answer
    /// and keeps nothing. The caller puts the answers in the order that they
    /// came.
    fn put_at(&self, name: &str, kind: u16, ips: &[IpAddr], ttl: Option<u32>, at: Instant) {
        let key = (normalize(name), kind);
        let mut map = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        let Some(ttl) = ttl.filter(|t| *t > 0) else {
            map.remove(&key);
            return;
        };
        let now = Instant::now();
        let expires = at + Duration::from_secs(u64::from(ttl)).min(MAX_TTL);
        if expires <= now {
            map.remove(&key);
            return;
        }
        if map.len() >= MAX_CACHE_ENTRIES && !map.contains_key(&key) {
            map.retain(|_, (_, at)| *at > now);
            // Still full: an eighth goes, not all, so that one more name does
            // not make each other name a new lookup.
            let excess = map.len().saturating_sub(MAX_CACHE_ENTRIES - MAX_CACHE_ENTRIES / 8);
            let gone: Vec<_> = map.keys().take(excess).cloned().collect();
            for key in gone {
                map.remove(&key);
            }
        }
        map.insert(key, (ips.to_vec(), expires));
    }

    /// The number of answers that the cache keeps.
    pub fn len(&self) -> usize {
        self.entries.lock().unwrap_or_else(|e| e.into_inner()).len()
    }

    /// True when the cache keeps no answer.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

/// The addresses of `name`, A then AAAA, from the first resolver of
/// `resolvers` that the device can reach and that answers; NXDOMAIN ends
/// the lookup. An address in the name is the address.
pub async fn lookup(net: &WarpNet, resolvers: &[IpAddr], name: &str, limit: Duration) -> Result<Vec<IpAddr>, Failure> {
    lookup_cached(net, resolvers, name, limit, None).await
}

/// [`lookup`], with the answers of `cache` while their TTL runs, and the new
/// answers kept in it. `limit` bounds the whole lookup: each resolver, each
/// family and each transport.
pub async fn lookup_cached(
    net: &WarpNet,
    resolvers: &[IpAddr],
    name: &str,
    limit: Duration,
    cache: Option<&DnsCache>,
) -> Result<Vec<IpAddr>, Failure> {
    let families = net.families();
    let view = View { asker: net, v4: families.v4, v6: families.v6, resolvers, cache };
    view.resolve(name, limit).await
}

/// One question to one resolver: the transport of a lookup (the tunnel; a
/// script in a test).
pub(crate) trait Ask: Sync {
    fn ask(
        &self,
        resolver: SocketAddr,
        name: &str,
        kind: u16,
        deadline: Instant,
    ) -> impl Future<Output = Answer> + Send;
}

impl Ask for WarpNet {
    fn ask(
        &self,
        resolver: SocketAddr,
        name: &str,
        kind: u16,
        deadline: Instant,
    ) -> impl Future<Output = Answer> + Send {
        ask::ask(self, resolver, name, kind, deadline)
    }
}

/// What a lookup uses: the transport, the families of the device, the
/// resolvers and the cache.
pub(crate) struct View<'a, A: Ask> {
    pub(crate) asker: &'a A,
    pub(crate) v4: bool,
    pub(crate) v6: bool,
    pub(crate) resolvers: &'a [IpAddr],
    pub(crate) cache: Option<&'a DnsCache>,
}

impl<A: Ask> View<'_, A> {
    /// The addresses of `name`. The cache is the answer when it knows the
    /// answer of each family of the device (addresses, or none); then the
    /// dial has each address of each family. Else each family is asked,
    /// from each resolver in turn, each with its share of the time that is
    /// left.
    pub(crate) async fn resolve(&self, name: &str, limit: Duration) -> Result<Vec<IpAddr>, Failure> {
        let bare = name.strip_prefix('[').and_then(|n| n.strip_suffix(']')).unwrap_or(name);
        if let Ok(ip) = bare.parse::<IpAddr>() {
            return Ok(vec![ip]);
        }
        // A name that no resolver can be asked for is refused before the cache.
        wire::query(name, wire::A).map_err(|e| Failure::new(Stage::Dns, Class::Usage, e))?;
        let deadline = Instant::now() + limit;
        let kinds: Vec<u16> =
            [(self.v4, wire::A), (self.v6, wire::AAAA)].into_iter().filter_map(|(has, k)| has.then_some(k)).collect();
        if let Some(cache) = self.cache {
            let known: Vec<(u16, Vec<IpAddr>)> =
                kinds.iter().filter_map(|&k| cache.get(name, k).map(|ips| (k, ips))).collect();
            if known.len() == kinds.len() && !kinds.is_empty() {
                if known.iter().any(|(_, ips)| !ips.is_empty()) {
                    return Ok(in_order(known));
                }
                let why = format!("{name} inside WARP: no address (an answer of the cache)");
                return Err(Failure::new(Stage::Dns, Class::Unavailable, why));
            }
        }
        let eligible: Vec<IpAddr> =
            self.resolvers.iter().copied().filter(|r| if r.is_ipv4() { self.v4 } else { self.v6 }).collect();
        let mut found: Vec<(u16, Vec<IpAddr>)> = Vec::new();
        let mut reasons = Vec::new();
        for (i, resolver) in eligible.iter().enumerate() {
            // Each resolver has its share of the time that is left: a silent
            // resolver does not take the time of the next one. A family that
            // answered is not asked again.
            let now = Instant::now();
            if now >= deadline {
                break;
            }
            let share = deadline.saturating_duration_since(now) / u32::try_from(eligible.len() - i).unwrap_or(1);
            let missing: Vec<u16> = kinds.iter().copied().filter(|k| found.iter().all(|(f, _)| f != k)).collect();
            let addr = SocketAddr::new(*resolver, PORT);
            let mut nxdomain = None;
            for (kind, answer) in self.ask_each(addr, name, &missing, now + share).await {
                match answer {
                    Ok((ips, _)) => found.push((kind, ips)),
                    Err(Asked::NxDomain(e)) => nxdomain = Some(e),
                    Err(Asked::Failed(e)) => reasons.push(format!("{resolver}: {e}")),
                }
            }
            // An address of one family is an answer, even when the other
            // family's question failed or said NXDOMAIN.
            if found.iter().any(|(_, ips)| !ips.is_empty()) {
                return Ok(in_order(found));
            }
            if let Some(e) = nxdomain {
                return Err(Failure::new(Stage::Dns, Class::NotFound, format!("{name}: {resolver}: {e}")));
            }
            if found.len() == kinds.len() {
                reasons.push(format!("{resolver}: no address"));
                break;
            }
        }
        let why =
            if reasons.is_empty() { "no resolver of the families of this device".into() } else { reasons.join("; ") };
        Err(Failure::new(Stage::Dns, Class::Unavailable, format!("{name} inside WARP: {why}")))
    }

    /// The questions of `kinds` to `resolver` at the same time, each until
    /// `deadline`: a fast answer of one family does not cut the other. The
    /// cache takes each answer when it comes, so that a later answer of
    /// another lookup is not replaced by an older one.
    async fn ask_each(&self, resolver: SocketAddr, name: &str, kinds: &[u16], deadline: Instant) -> Vec<(u16, Answer)> {
        let ask = |kind: u16| async move {
            let answer = match tokio::time::timeout_at(deadline, self.asker.ask(resolver, name, kind, deadline)).await {
                Ok(answer) => answer,
                Err(_) => Err(Asked::Failed("no answer in time".into())),
            };
            if let (Ok((ips, ttl)), Some(cache)) = (&answer, self.cache) {
                cache.put(name, kind, ips, *ttl);
            }
            (kind, answer)
        };
        match *kinds {
            [one] => vec![ask(one).await],
            [first, second] => {
                let (first, second) = tokio::join!(ask(first), ask(second));
                vec![first, second]
            }
            _ => Vec::new(),
        }
    }
}

/// The addresses of the answers, A then AAAA.
fn in_order(mut answers: Vec<(u16, Vec<IpAddr>)>) -> Vec<IpAddr> {
    answers.sort_by_key(|(kind, _)| *kind != wire::A);
    answers.into_iter().flat_map(|(_, ips)| ips).collect()
}

#[cfg(test)]
mod tests;
