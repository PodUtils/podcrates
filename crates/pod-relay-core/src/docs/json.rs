//! The documents of the ts and iroh relays that a client reads as JSON on a
//! host with no plan of the middlewares (the daemon of a middleware):
//! `/relays.json` in the shape of the Worker of each relay, and the place of
//! `/derpmap.json`. The hosts are the order of the text documents
//! (`text::order`), so the JSON and the text name the same hosts.

use serde_json::{Value, json};

use super::text::{self, Entry};
use super::{Live, Site};
use crate::contract::{iroh, ts};
use crate::middleware::Relay;

/// `/relays.json` of the ts or iroh relay of `site`: the service, the
/// version of the contract, the origin, the documents of this host, the
/// protocol, the hosts in order, and the DERP map (ts) or the token (iroh).
/// `None` for the ssh relay, whose shape is `crate::ssh::relays`.
pub fn relays_json(site: &Site<'_>, live: &Live<'_>) -> Option<Value> {
    let origin = site.deployment.origin.as_str();
    let docs = format!("https://{}{}", site.host, ts::path::LLMS);
    match site.relay {
        Relay::Ssh => None,
        Relay::Ts => Some(json!({
            "service": ts::SERVICE,
            "version": ts::VERSION,
            "origin": format!("https://{origin}"),
            "docs": docs,
            "protocol": ts::PROTOCOL,
            "subprotocol": ts::SUBPROTOCOL,
            "hosts": hosts(site, live, |h| format!("wss://{h}{}", ts::path::DERP)),
            "derpMap": derp_map_url(site),
        })),
        Relay::Iroh => {
            let mint = if live.mint { site.host.as_str() } else { origin };
            Some(json!({
                "service": iroh::SERVICE,
                "version": iroh::VERSION,
                "origin": format!("https://{origin}"),
                "docs": docs,
                "protocol": iroh::PROTOCOL,
                "subprotocols": iroh::SUBPROTOCOLS,
                "token": {
                    "mint": format!("https://{mint}{}", iroh::path::MINT),
                    "scope": iroh::TOKEN.scope.name(),
                    "enabled": true,
                },
                "hosts": hosts(site, live, |h| format!("https://{h}")),
            }))
        }
    }
}

/// The URL of the DERP map of the ts relay of `site`: the Worker's
/// (`https://ORIGIN/derpmap.json`), as the documents of each host link it.
/// The map holds each middleware that the Worker probes, so a middleware
/// sends a client there. `None` for another relay.
pub fn derp_map_url(site: &Site<'_>) -> Option<String> {
    (site.relay == Relay::Ts).then(|| format!("https://{}{}", site.deployment.origin, ts::path::DERP_MAP))
}

/// The `hosts` of `/relays.json`, each with its `rank` and its `url`.
fn hosts(site: &Site<'_>, live: &Live<'_>, url: fn(&str) -> String) -> Vec<Value> {
    let origin = site.deployment.origin.as_str();
    let entry = |(rank, e): (usize, Entry<'_>)| {
        let name = match e.of {
            Some(m) => m.name.as_str(),
            None if e.host == origin => "cloudflare",
            None => super::strip_port(e.host),
        };
        let (region, colo) = e.of.map_or((None, None), |m| (m.region.as_deref(), m.colo.as_deref()));
        let mut out = json!({
            "rank": rank,
            "name": name,
            "host": e.host,
            "region": region,
            "colo": colo,
            "kind": e.kind,
            "url": url(e.host),
        });
        if e.kind == "middleware" {
            out["state"] = json!(e.state);
            out["probe_ms"] = json!(e.probe_ms);
        }
        out
    };
    text::order(site, live).into_iter().enumerate().map(entry).collect()
}
