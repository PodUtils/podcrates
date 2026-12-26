//! The parts of the contract of a relay that the clients of this workspace
//! use, each one checked by itself: the closes, the routes, the fields of
//! `/relays.json` and its limits by what they mean. So a relay with a newer
//! contract passes while its parts hold, and a relay with an older one is told
//! what it lacks.

use pod_relay_core::contract::ssh::{self, options, reverse};
use pod_relay_core::contract::{Close, iroh, ts};
use pod_relay_core::docs::Kind;
use pod_relay_core::middleware::Relay;
use serde_json::Value;

use super::Verdict;
use super::doc::{version_of, versions_in};

/// A part of a contract that came with a version of it.
struct Part {
    relay: Relay,
    what: &'static str,
    since: &'static str,
    /// The clients need it; without another part they do as before.
    needed: bool,
}

/// The version of the ssh contract with the renewal and the replacement.
const RENEWS: &str = "2026-12-25-r2";
/// The version of the ssh contract with the nets and their Close.
const NETS: &str = "2026-12-25-r3";
/// The version of the ssh contract with the place of a pair.
const PLACES: &str = "2026-12-25-r4";
/// The version of the DERP contract with the bound of all queues.
const BOUNDED: &str = "2026-12-25-r1";

/// The parts that came after the first version of each contract.
const PARTS: &[Part] = &[
    Part {
        relay: Relay::Ssh,
        what: "the token that the Worker and each middleware take (/v1/mint)",
        since: "2026-12-08-r8",
        needed: true,
    },
    Part {
        relay: Relay::Ssh,
        what: "the renewal by the node token, ?replace=1 and ?taken=frame",
        since: RENEWS,
        needed: false,
    },
    Part { relay: Relay::Ssh, what: "the nets of many owners (/v1/net/)", since: NETS, needed: false },
    Part { relay: Relay::Ssh, what: "a wish for the place of a pair (location_hint)", since: PLACES, needed: false },
    Part { relay: Relay::Ts, what: "the admission of a node key (/v1/admit)", since: "2026-12-08-r8", needed: true },
    Part { relay: Relay::Ts, what: "the bound of the queues of all receivers", since: BOUNDED, needed: false },
    Part { relay: Relay::Iroh, what: "the token of the scope iroh (/v1/mint)", since: "2026-12-08-r6", needed: true },
];

/// A version `YYYY-MM-DD-rN` in the order of time.
fn order(version: &str) -> (&str, u32) {
    let (date, revision) = version.split_once("-r").unwrap_or((version, ""));
    (date, revision.parse().unwrap_or(0))
}

/// The newest contract version that `text` names.
fn newest(text: &str) -> Option<&str> {
    versions_in(text).into_iter().max_by_key(|&v| order(v))
}

/// Whether the document of `text` is of the version `since`, or of a later
/// one.
fn has(text: &str, since: &str) -> bool {
    newest(text).is_some_and(|named| order(named) >= order(since))
}

/// The verdict of the contract version that `text` names.
pub fn version(relay: Relay, text: &str) -> Verdict {
    let want = version_of(relay);
    let Some(named) = newest(text) else {
        return Verdict::Fail(format!("/llms-full.txt names no contract version; this build has {want}"));
    };
    if order(named) == order(want) {
        return Verdict::Pass;
    }
    if order(named) > order(want) {
        return Verdict::Noted(format!(
            "the contract version {named} is newer than this build ({want}); the other rows check each part that a \
             client uses"
        ));
    }
    let lacks = |needed: bool| {
        let of = PARTS.iter().filter(move |p| p.relay == relay && p.needed == needed && !has(text, p.since));
        of.map(|p| format!("{} (since {})", p.what, p.since)).collect::<Vec<_>>().join("; ")
    };
    let needed = lacks(true);
    if !needed.is_empty() {
        return Verdict::Fail(format!(
            "the contract version {named} is older than a part that a client needs: {needed}"
        ));
    }
    Verdict::Noted(format!(
        "the contract version {named} is older than this build ({want}); it can lack: {}",
        lacks(false)
    ))
}

/// Whether the document of an ssh relay has the reverse road.
fn reverses(text: &str) -> bool {
    text.contains("/v1/node/")
}

/// The closes that `text`, the document of a host of `kind`, must give: those
/// of its roads, and none that came after its version.
pub fn closes_of(relay: Relay, kind: Kind, text: &str) -> Vec<&'static Close> {
    let list = |on: bool, closes: &'static [Close]| if on { closes } else { &[] };
    match relay {
        Relay::Ssh => {
            let of_reverse = list(reverses(text), ssh::REVERSE_CLOSES).iter();
            let of_reverse = of_reverse.filter(|c| **c != reverse::REPLACED || has(text, RENEWS));
            let of_reverse = of_reverse.filter(|c| **c != reverse::NOT_A_MEMBER || has(text, NETS));
            ssh::FORWARD_CLOSES.iter().chain(of_reverse).collect()
        }
        Relay::Ts => {
            ts::CLOSES.iter().chain(list(kind == Kind::Worker && has(text, BOUNDED), ts::WORKER_CLOSES)).collect()
        }
        Relay::Iroh => Vec::new(),
    }
}

/// Whether `text` names `path`: as a whole path, or as the start of one where
/// `path` ends with `/`.
fn names(text: &str, path: &str) -> bool {
    let ends = |rest: &str| !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '/'));
    text.match_indices(path).any(|(at, _)| {
        let rest = &text[at + path.len()..];
        // A dot ends a sentence, or goes on as a file name.
        let file = rest.strip_prefix('.').is_some_and(|r| r.starts_with(|c: char| c.is_ascii_alphanumeric()));
        path.ends_with('/') || (ends(rest) && !file)
    })
}

/// Each path that a client uses is in the document `text`.
pub fn routes(relay: Relay, text: &str) -> Result<(), String> {
    let mut paths = match relay {
        Relay::Ssh => vec!["/connect/", ssh::path::MINT, ssh::path::RELAYS, ssh::path::HEALTH],
        Relay::Ts => vec![ts::path::DERP, ts::path::RELAYS, ts::path::DERP_MAP, ts::path::HEALTH, ts::path::ADMIT],
        Relay::Iroh => vec![iroh::path::RELAY, iroh::path::RELAYS, iroh::path::HEALTH, iroh::path::MINT],
    };
    if relay == Relay::Ssh && reverses(text) {
        paths.extend([ssh::path::PAIR, "/v1/node/", "/v1/connect/", "/v1/status/", "/v1/stop/"]);
        paths.extend(has(text, RENEWS).then_some("/v1/renew/"));
    }
    let missing: Vec<&str> = paths.into_iter().filter(|path| !names(text, path)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    Err(format!("/llms-full.txt does not name {}, which a client uses", missing.join(", ")))
}

/// The document `/relays.json`: a JSON object.
pub fn document(body: &[u8]) -> Result<Value, String> {
    let doc: Value = serde_json::from_slice(body).map_err(|_| "/relays.json is not JSON".to_string())?;
    if doc.is_object() { Ok(doc) } else { Err("/relays.json is not a JSON object".into()) }
}

/// The fields of `/relays.json` that a client reads.
pub fn fields(relay: Relay, doc: &Value) -> Result<(), String> {
    let (service, hosts, texts) = match relay {
        Relay::Ssh => (None, "pool", &["host"][..]),
        Relay::Ts => (Some(ts::SERVICE), "hosts", &["host", "url"][..]),
        Relay::Iroh => (Some(iroh::SERVICE), "hosts", &["host", "url"][..]),
    };
    if let Some(service) = service.filter(|service| doc["service"] != *service) {
        return Err(format!("/relays.json names the service {}, not {service}", doc["service"]));
    }
    let list = doc[hosts].as_array().filter(|list| !list.is_empty());
    let list = list.ok_or_else(|| format!("/relays.json has no list {hosts} of hosts"))?;
    for (n, host) in list.iter().enumerate() {
        if let Some(text) = texts.iter().find(|text| !host[**text].is_string()) {
            return Err(format!("/relays.json: the host {n} of {hosts} has no text {text}"));
        }
    }
    if relay == Relay::Ssh {
        for option in options::ALL {
            let offer = &doc[options::MEMBER][option.member];
            if !offer.is_null() && *offer != options::FRAME {
                let of = format!("{}.{}", options::MEMBER, option.member);
                return Err(format!("/relays.json: {of} is {offer}, which no client reads as ?{}", option.query));
            }
        }
    }
    Ok(())
}

/// The limits of `/relays.json` of an ssh relay, by what they mean to a
/// client. The owner of a relay sets most values, so a value is wrong only
/// where a client that keeps the contract meets it.
pub fn limits(doc: &Value) -> Result<(), String> {
    let limits = &doc["limits"];
    let whole = |name: &str| {
        let value = limits[name].as_u64().filter(|value| *value > 0);
        value.ok_or_else(|| format!("/relays.json: limits.{name} is {}, no whole number over 0", limits[name]))
    };
    for (name, _) in ssh::LIMITS.named() {
        whole(name)?;
    }
    let least = |name: &str, least: u64, why: &str| match whole(name)? {
        value if value < least => Err(format!("/relays.json: limits.{name} is {value}, under {least}: {why}")),
        _ => Ok(()),
    };
    least("max_frame_bytes", ssh::LIMITS.max_frame_bytes, "a client sends frames of this size")?;
    // A relay that publishes none is read as one with the least values.
    for (name, floor, why) in [
        (ssh::REVERSE_BYTES, 1, "a session carries nothing"),
        (ssh::REVERSE_QUEUE, reverse::BACKPRESSURE_BYTES, "a client has this much on its way"),
    ] {
        if !limits[name].is_null() {
            least(name, floor, why)?;
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "parts_tests.rs"]
mod tests;
