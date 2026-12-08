//! The middlewares of a `/relays.json` pool (PodUtils/podssh#404, ask 2).
//! Each `pool` entry can carry `kind` (`middleware` or `cloudflare`),
//! `state` (`preferred` or `slow`) and `probe_ms`. A middleware in the
//! state `preferred` is the default route: the dial tries it before the
//! default host ([`first`]). The default host stays the first host of the
//! list ([`crate::relay::RelayList::primary`]), so the key of the pool's
//! cache and of the token's cache does not change. A middleware has its
//! name under the deployment's parent, so [`super::same_deployment`] takes
//! it and the deployment's token goes to it.

use crate::relay::Relay;

/// What runs a host of the pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    /// A Worker of the deployment: an entry with no `kind`, too.
    #[default]
    Cloudflare,
    /// A host of the operator in front of the Worker.
    Middleware,
    /// A word that this client does not know.
    Other,
}

/// What the Worker found at its last probe of a middleware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum State {
    /// Healthy and fast: before the deployment's own hosts.
    Preferred,
    /// Healthy and slow: after the deployment's own hosts.
    Slow,
    /// No state, or a word that this client does not know.
    #[default]
    Other,
}

/// One `pool` entry, as this client reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub host: String,
    pub kind: Kind,
    pub state: State,
    /// The time of the Worker's probe, whole milliseconds; none when the
    /// entry gives no number.
    pub probe_ms: Option<u64>,
}

/// The `pool` entries of a `/relays.json` body, in order. Each field other
/// than `host` is optional, and a value of a wrong type reads as none: an
/// odd field does not make the client lose the pool.
pub fn entries(body: &[u8]) -> Vec<Entry> {
    let doc: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let Some(pool) = doc.get("pool").and_then(|p| p.as_array()) else { return Vec::new() };
    let word = |entry: &serde_json::Value, key: &str| {
        entry.get(key).and_then(|v| v.as_str()).map(|v| v.trim().to_ascii_lowercase()).unwrap_or_default()
    };
    pool.iter()
        .filter_map(|entry| {
            let host = entry.get("host")?.as_str()?.trim().to_ascii_lowercase();
            let kind = match word(entry, "kind").as_str() {
                "" | "cloudflare" => Kind::Cloudflare,
                "middleware" => Kind::Middleware,
                _ => Kind::Other,
            };
            let state = match word(entry, "state").as_str() {
                "preferred" => State::Preferred,
                "slow" => State::Slow,
                _ => State::Other,
            };
            let probe_ms = entry.get("probe_ms").and_then(|v| v.as_f64()).filter(|ms| ms.is_finite() && *ms >= 0.0);
            Some(Entry { host, kind, state, probe_ms: probe_ms.map(|ms| ms.round() as u64) })
        })
        .collect()
}

/// The hosts of the middlewares in the state `preferred`, in the order of
/// the body, each once, kept only when they belong to `primary`'s
/// deployment.
pub fn preferred(body: &[u8], primary: &str) -> Vec<String> {
    let mut hosts: Vec<String> = Vec::new();
    for entry in entries(body) {
        if entry.kind == Kind::Middleware
            && entry.state == State::Preferred
            && super::same_deployment(primary, &entry.host)
            && !hosts.contains(&entry.host)
        {
            hosts.push(entry.host);
        }
    }
    hosts
}

/// `hosts` with each preferred middleware of `preferred` first, in the
/// order of `preferred`; the other hosts keep their order after them. A
/// name of `preferred` that is not in `hosts` adds nothing.
pub fn first(hosts: Vec<Relay>, preferred: &[String]) -> Vec<Relay> {
    let named = |relay: &Relay, name: &str| crate::token::relay_name(relay).eq_ignore_ascii_case(name);
    let mut out: Vec<Relay> = Vec::with_capacity(hosts.len());
    for name in preferred {
        if let Some(relay) = hosts.iter().find(|r| named(r, name))
            && !out.contains(relay)
        {
            out.push(relay.clone());
        }
    }
    out.extend(hosts.into_iter().filter(|r| !preferred.iter().any(|name| named(r, name))));
    out
}

/// `hosts` with the names of `preferred` first, in that order, each once.
pub fn names_first(hosts: Vec<String>, preferred: &[String]) -> Vec<String> {
    let mut out: Vec<String> =
        preferred.iter().filter(|p| hosts.iter().any(|h| h.eq_ignore_ascii_case(p))).cloned().collect();
    out.extend(hosts.into_iter().filter(|h| !preferred.iter().any(|p| p.eq_ignore_ascii_case(h))));
    out
}

#[cfg(test)]
#[path = "middleware_tests.rs"]
mod tests;
