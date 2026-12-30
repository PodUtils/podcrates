//! The two documents of the role that a client reads as JSON, sans-IO:
//! `/relays.json` (this host as its one pool host, the target of
//! `?host=&port=` with its URL, what the roads offer, and the limits in
//! force) and `/trace` (the request and the relay; with `?target=HOST:PORT`
//! and a token in its header, the leg of a dial). The shapes are the
//! default relay's, which a client of the contract reads. The dial of a
//! trace is the server's: [`Traced`] is what it found.

use serde_json::{Value, json};

use super::policy::Policy;
use crate::contract::ssh::{LIMITS, REVERSE_BYTES, REVERSE_QUEUE, TOKEN_HEADER};
use crate::docs;

/// What a road gives to its `/relays.json` now.
#[derive(Debug, Clone)]
pub struct Offer<'a> {
    /// The service of `/health`.
    pub service: &'a str,
    /// The program and its version.
    pub version: &'a str,
    /// The `Host` of the request.
    pub host: Option<&'a str>,
    /// The request-target, with its query.
    pub target: &'a str,
    pub policy: &'a Policy,
    /// The program that `policy.note` names.
    pub program: &'a str,
    /// Whether the host routes IPv6 out, as the road knows it.
    pub egress: Value,
    /// The offer of the resumable layer (`super::layer::offer`).
    pub forward: Value,
    /// The meeting points that the host serves.
    pub meet: Meet,
    /// The limits of a session, as they are in force. The document gives
    /// them by `Limits::published`.
    pub limits: crate::contract::ssh::Limits,
    /// The cap of open connections of one address, 0 for none.
    pub per_address: u64,
    /// The cap of open connections in all, 0 for none.
    pub connections: u64,
    /// The HTTP road's own limits (`super::http_road::limits`), where the
    /// host serves the road.
    pub http: Option<Value>,
}

/// The meeting points of a member of a net on this host: iroh's relay and
/// DERP, each where it is on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Meet {
    pub iroh: bool,
    pub derp: bool,
}

impl Meet {
    /// `meet` of `/relays.json`: each `null` when off, so that a member of
    /// its net lists this host first.
    pub fn doc(&self, authority: &str) -> Value {
        json!({
            "iroh": self.iroh.then(|| format!("https://{authority}/")),
            "derp": self.derp.then(|| authority.to_string()),
            "probe": (self.iroh || self.derp).then_some(crate::contract::iroh::path::GENERATE_204),
        })
    }
}

/// The value of `key` in the query of `target`.
fn query(target: &str, key: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|p| p.strip_prefix(key)?.strip_prefix('=').map(str::to_string))
}

/// `/relays.json`.
pub fn relays(offer: &Offer<'_>) -> Value {
    let authority = docs::authority(offer.host);
    let name = docs::strip_port(&authority).to_string();
    let port = query(offer.target, "port").and_then(|p| p.parse::<u16>().ok());
    let (target, connect) = match (query(offer.target, "host"), port) {
        (Some(host), Some(port)) => (
            json!({ "host": host, "port": port, "bucket": null, "source": "explicit" }),
            if offer.policy.blocked_port(port).is_some() {
                Value::Null
            } else {
                json!(format!("wss://{authority}/connect/{host}/{port}"))
            },
        ),
        _ => (Value::Null, Value::Null),
    };
    let l = offer.limits.published();
    let mut doc = json!({
        "service": offer.service,
        "version": offer.version,
        "you": { "edge_colo": null, "bucket": null },
        "target": target,
        "connect": connect,
        "policy": { "note": offer.policy.note(offer.program) },
        "egress": offer.egress,
        // A pair whose connect token takes one upgrade, tokens of one leg
        // that a node registers, a stop token that it rotates, and the
        // owner's halt, beside the contract.
        "reverse": { "pair_once": true, "leg_tokens": true, "rotate": true, "halt": true },
        // The forward road in the resumable layer, `/v1/layer/HOST/PORT`,
        // beside the contract: a client asks for it only here.
        "forward": offer.forward,
        "meet": offer.meet.doc(&authority),
        "auth": auth(offer.policy),
        "pool": [{ "rank": 0, "name": offer.program, "host": name, "bucket": null, "region": null,
                   "client_ms": 0, "target_ms": 0, "score_ms": 0 }],
        "limits": {
            "connect_timeout_ms": l.connect_timeout_ms,
            "idle_timeout_ms": l.idle_timeout_ms,
            "max_session_ms": l.max_session_ms,
            "max_session_bytes": l.max_session_bytes,
            (REVERSE_BYTES): l.max_reverse_session_bytes,
            (REVERSE_QUEUE): l.reverse_queue_bytes,
            "max_frame_bytes": LIMITS.max_frame_bytes,
            "max_connections_per_address": offer.per_address,
            "max_connections": offer.connections,
            "udp": "unsupported",
            // The probes' own limits, beside the contract's.
            "probe": super::probe::limits(),
        },
    });
    // The end of the client's side in a frame (`super::asked::end_frame`) and
    // the count of the bytes taken (`super::asked::taken`), beside the
    // contract: a client reads here whether the host takes them.
    if let Some(forward) = doc["forward"].as_object_mut() {
        forward.insert("end".into(), json!("frame"));
        forward.insert("taken".into(), json!("frame"));
    }
    if let Some(http) = &offer.http {
        doc["limits"]["http"] = http.clone();
    }
    doc
}

/// `auth` of `/relays.json`, in the default relay's shape: a token on each
/// road of the contract, its three forms, and the targets of the policy.
fn auth(policy: &Policy) -> Value {
    let allow = match (policy.private, policy.ranges.is_empty()) {
        (true, _) => "any target, private ones too",
        (false, false) => "any public target, and the owner's private ranges",
        (false, true) => "any public target",
    };
    json!({
        "token_required": true,
        "allow": allow,
        "token_forms": ["?token=<t>", "/t/<t>/connect/...", format!("header {TOKEN_HEADER}")],
    })
}

/// What a request of `/trace` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Trace {
    /// The request and the relay alone.
    Plain,
    /// The leg of a dial of `host:port`, which passes the policy.
    Dial { host: String, port: u16 },
}

/// The trace of `target`. A token in the URL is refused; the dial of
/// `?target=HOST:PORT` needs a token in its header that `good` takes.
/// `Err` holds the status and the words of the refusal.
pub fn trace(target: &str, good: impl FnOnce() -> bool) -> Result<Trace, (u16, &'static str)> {
    if query(target, "token").is_some() {
        return Err((400, "trace: a token belongs in the X-Relay-Token header"));
    }
    let Some(wanted) = query(target, "target") else { return Ok(Trace::Plain) };
    if !good() {
        return Err((403, "trace: missing or wrong token"));
    }
    let Some((host, port)) = wanted.rsplit_once(':').and_then(|(h, p)| Some((h, p.parse::<u16>().ok()?))) else {
        return Err((400, "trace: the target is HOST:PORT"));
    };
    Ok(Trace::Dial { host: host.trim_start_matches('[').trim_end_matches(']').to_string(), port })
}

/// The document of `/trace` of a relay of `version`, with no target.
pub fn trace_doc(program: &str, version: &str) -> Value {
    json!({
        "request": { "edge_colo": null, "path": "/trace" },
        "relay": { "name": program, "version": version },
    })
}

/// What the dial of a trace found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Traced<'a> {
    pub host: &'a str,
    pub port: u16,
    /// What was dialed: an address, or the name that a proxy resolved.
    pub dialed: &'a str,
    /// The family of the address; `None` for a name that a proxy resolved.
    pub family: Option<u8>,
    /// The kind of the host's proxy that the leg went through.
    pub proxy: Option<&'a str>,
    pub connect_ms: u64,
    /// The time of the first bytes of the target, with the count and the
    /// first line of them.
    pub first: Option<(u64, usize, String)>,
}

impl Traced<'_> {
    /// `target` of `/trace`: the leg by its kind, never where the proxy is.
    pub fn json(&self) -> Value {
        let seen = self.first.as_ref().map_or(0, |f| f.1);
        let mut found = json!({
            "host": self.host, "port": self.port, "ok": true, "road": "direct", "dialed": self.dialed,
            "dialed_literal": self.host.parse::<std::net::IpAddr>().is_ok(),
            "address_family": self.family.map(|f| f.to_string()),
            "connect_ms": self.connect_ms, "first_byte_ms": self.first.as_ref().map(|f| f.0),
            "bytes_seen": seen,
            "verdict": if seen > 0 { "live" } else { "silent-or-unreachable" },
            "banner": self.first.as_ref().map(|f| f.2.clone()),
        });
        if let Some(kind) = self.proxy {
            found["road"] = json!("proxy");
            found["proxy"] = json!(kind);
        }
        found
    }
}

/// The first line of the first bytes of a target, with no line end.
pub fn banner(bytes: &[u8]) -> String {
    let line = bytes.split(|b| *b == b'\n').next().unwrap_or_default();
    String::from_utf8_lossy(line).trim_end_matches('\r').to_string()
}

/// `target` of `/trace` for a refusal or a missed dial.
pub fn trace_error(words: &str) -> Value {
    json!({ "error": format!("refused: {words}") })
}

#[cfg(test)]
#[path = "relays_tests.rs"]
mod tests;
