//! The JSON shapes that a relay publishes from a [`Plan`]:
//!
//! * [`middlewares`]: the `middlewares` list of `/relays.json` and of
//!   `/health` of each relay, with each middleware and its state; a `down`
//!   one with its `reason`.
//! * [`ssh_pool`]: the `pool` of `/relays.json` of the ssh relay; each
//!   middleware entry has `"kind": "middleware"`, `state` and `probe_ms`.
//! * [`ts_hosts`] and [`iroh_hosts`]: the `hosts` of `/relays.json` of the
//!   DERP relay (`wss://HOST/derp`) and of the iroh relay (`https://HOST`).
//! * [`derp_map`]: `/derpmap.json` of the DERP relay: region 900 with the
//!   middlewares alone, never a host of the Worker.
//!
//! Each list puts its `rank` from 0 in its order.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Plan, Probed, table::State};

/// The region of the middlewares in a DERP map.
pub const DERP_REGION_ID: u16 = 900;
/// The STUN port of a middleware in a DERP map.
pub const STUN_PORT: u16 = 3478;
/// The DERP port of a middleware in a DERP map.
pub const DERP_PORT: u16 = 443;

/// One own host of a deployment in `hosts` of the DERP and iroh relays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Own {
    /// The name of the entry, for example `cloudflare`.
    pub name: String,
    pub host: String,
    #[serde(default)]
    pub region: Option<String>,
}

/// The `middlewares` list: each middleware of the plan, in the order of
/// the list, with its state, its times, its reason and the time of its last
/// probe (`checked`, RFC 3339 in UTC).
pub fn middlewares(plan: &Plan<'_>) -> Value {
    Value::Array(
        plan.all
            .iter()
            .map(|p| {
                let m = p.middleware;
                json!({
                    "name": m.name,
                    "host": m.host,
                    "region": m.region,
                    "colo": m.colo,
                    "roads": m.roads,
                    "state": p.state.as_str(),
                    "probe_ms": p.probe_ms,
                    "probe_median_ms": p.probe_median_ms,
                    "samples": p.samples,
                    "reason": p.reason,
                    "checked": p.checked_ms.map(rfc3339),
                    "cached": p.cached,
                })
            })
            .collect(),
    )
}

/// The `pool` of the ssh relay: the `preferred` middlewares, the entries of
/// `own` (the deployment's own hosts, as the Worker writes them, in its
/// order), the `slow` middlewares. An own entry with no `kind` gets
/// `"kind": "cloudflare"`.
pub fn ssh_pool(plan: &Plan<'_>, own: Vec<Value>) -> Vec<Value> {
    let entry = |p: &Probed<'_>| {
        let h = &p.middleware.host;
        json!({
            "name": p.middleware.name,
            "host": h,
            "region": p.middleware.region,
            "colo": p.middleware.colo,
            "url": null,
            "health": format!("https://{h}/health"),
            "trace": format!("https://{h}/trace"),
            "kind": "middleware",
            "state": p.state.as_str(),
            "probe_ms": p.probe_ms,
        })
    };
    let own = own.into_iter().map(|mut e| {
        if let Some(fields) = e.as_object_mut() {
            fields.entry("kind").or_insert_with(|| "cloudflare".into());
        }
        e
    });
    ranked(plan.preferred.iter().map(entry).chain(own).chain(plan.slow.iter().map(entry)).collect())
}

/// The `hosts` of the DERP relay, each with `url` `wss://HOST/derp`.
pub fn ts_hosts(plan: &Plan<'_>, own: &[Own]) -> Vec<Value> {
    hosts(plan, own, |host| format!("wss://{host}/derp"))
}

/// The `hosts` of the iroh relay, each with the relay URL `https://HOST`.
pub fn iroh_hosts(plan: &Plan<'_>, own: &[Own]) -> Vec<Value> {
    hosts(plan, own, |host| format!("https://{host}"))
}

fn hosts(plan: &Plan<'_>, own: &[Own], url: fn(&str) -> String) -> Vec<Value> {
    let entry = |p: &Probed<'_>| {
        let m = p.middleware;
        json!({
            "name": m.name,
            "host": m.host,
            "region": m.region,
            "colo": m.colo,
            "kind": "middleware",
            "state": p.state.as_str(),
            "probe_ms": p.probe_ms,
            "url": url(&m.host),
        })
    };
    let own = own.iter().map(|o| {
        json!({
            "name": o.name,
            "host": o.host,
            "region": o.region,
            "colo": null,
            "kind": "cloudflare",
            "url": url(&o.host),
        })
    });
    ranked(plan.preferred.iter().map(entry).chain(own).chain(plan.slow.iter().map(entry)).collect())
}

/// `/derpmap.json`: region [`DERP_REGION_ID`] with each middleware that is
/// not `down`, in the order of the list. A stock client measures each node
/// itself, so an `unknown` middleware stays in the map. With no such
/// middleware the map has no region.
pub fn derp_map(plan: &Plan<'_>, region_code: &str, region_name: &str) -> Value {
    let nodes: Vec<Value> = plan
        .all
        .iter()
        .filter(|p| p.state != State::Down)
        .map(|p| {
            let m = p.middleware;
            let mut node = json!({
                "Name": m.name,
                "RegionID": DERP_REGION_ID,
                "HostName": m.host,
                "STUNPort": STUN_PORT,
                "DERPPort": DERP_PORT,
                "CanPort80": true,
            });
            for (key, value) in [("IPv4", &m.ipv4), ("IPv6", &m.ipv6)] {
                if let Some(value) = value {
                    node[key] = value.as_str().into();
                }
            }
            node
        })
        .collect();
    if nodes.is_empty() {
        return json!({ "Regions": {} });
    }
    json!({
        "Regions": {
            (DERP_REGION_ID.to_string()): {
                "RegionID": DERP_REGION_ID,
                "RegionCode": region_code,
                "RegionName": region_name,
                "Nodes": nodes,
            }
        }
    })
}

/// The knob `?relay=NAME`: the entry whose `name` is `name` goes first; the
/// others keep their order. Each `rank` is set again.
pub fn pin(entries: Vec<Value>, name: &str) -> Vec<Value> {
    let (mut first, rest): (Vec<Value>, Vec<Value>) =
        entries.into_iter().partition(|e| e.get("name").and_then(Value::as_str) == Some(name));
    first.extend(rest);
    ranked(first)
}

fn ranked(mut entries: Vec<Value>) -> Vec<Value> {
    for (rank, entry) in entries.iter_mut().enumerate() {
        if let Some(fields) = entry.as_object_mut() {
            fields.insert("rank".into(), rank.into());
        }
    }
    entries
}

/// Milliseconds since the epoch as RFC 3339 in UTC with milliseconds, the
/// form of `Date.prototype.toISOString` (`2026-12-08T08:00:29.305Z`).
pub fn rfc3339(ms: u64) -> String {
    let (days, rest) = (ms / 86_400_000, ms % 86_400_000);
    // The civil date of a day number (the algorithm of H. Hinnant).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s, milli) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1_000 % 60, rest % 1_000);
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}.{milli:03}Z")
}
