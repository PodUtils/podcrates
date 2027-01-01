//! The road of a request by its path, sans-IO. The paths of the three
//! relays do not collide (the spec of GitHub #312, "Hosts and roads"), so
//! one listener serves each name with one table.

use pod_relay_core::contract::{iroh, ssh, ts};
use pod_relay_core::ssh::routes;

/// Where a request goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Road {
    /// `/health`.
    Health,
    /// A path of the DERP road: the connection and its three probes.
    Derp,
    /// `/relay`.
    Iroh,
    /// `/ping`.
    IrohPing,
    /// A road of the ssh contract that this daemon serves: `/connect/`,
    /// the path form of a token, `/v1/mint`, the resumable layer, the
    /// reverse road, the legs by key, the nets, the mailbox, the HTTP road and
    /// the Split-HTTP transport (`/s/`).
    Ssh,
    /// `/llms.txt` and `/llms-full.txt` of the relay of the name asked for.
    Docs,
    /// `/relays.json` of the relay of the name asked for: the ssh road's
    /// for the ssh relay.
    Relays,
    /// `/derpmap.json`: the Worker's map, for the ts relay.
    DerpMap,
    /// No road has the path.
    Unknown,
}

/// The road of the path of `target` (its query cut off).
pub fn road(target: &str) -> Road {
    let path = target.split(['?', '#']).next().unwrap_or_default();
    match path {
        ssh::path::HEALTH => Road::Health,
        iroh::path::RELAY => Road::Iroh,
        iroh::path::PING => Road::IrohPing,
        _ if pod_derp::server::serves(path) => Road::Derp,
        ssh::path::MINT => Road::Ssh,
        _ if path.starts_with(CONNECT) || path.starts_with(TOKEN_FORM) => Road::Ssh,
        _ if routes::layer_serves(path) || routes::reverse_serves(path) || routes::mailbox_serves(path) => Road::Ssh,
        _ if routes::leg_serves(path) || routes::net_serves(path) || routes::labels_serves(path) => Road::Ssh,
        _ if routes::http_road_serves(path) || path.starts_with(routes::path::SPLIT_HTTP) => Road::Ssh,
        ssh::path::TRACE => Road::Ssh,
        _ if routes::probe_serves(path) => Road::Ssh,
        ssh::path::LLMS | ssh::path::LLMS_FULL => Road::Docs,
        ssh::path::RELAYS => Road::Relays,
        ts::path::DERP_MAP => Road::DerpMap,
        _ => Road::Unknown,
    }
}

/// The prefix of the forward road.
const CONNECT: &str = routes::path::CONNECT;
/// The prefix of the path form of a token.
const TOKEN_FORM: &str = "/t/";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_path_of_the_spec_has_its_road() {
        for (target, want) in [
            ("/health", Road::Health),
            ("/health?x=1", Road::Health),
            ("/derp", Road::Derp),
            ("/derp/probe", Road::Derp),
            ("/derp/latency-check", Road::Derp),
            ("/generate_204", Road::Derp),
            ("/relay", Road::Iroh),
            ("/relay?token=ephm1.1.iroh.00", Road::Iroh),
            ("/ping", Road::IrohPing),
            ("/", Road::Unknown),
            ("/derp/", Road::Unknown),
            ("/relayx", Road::Unknown),
        ] {
            assert_eq!(road(target), want, "{target}");
        }
    }

    #[test]
    fn each_path_of_the_ssh_contract_has_its_road() {
        for target in [
            "/connect/example.com/22",
            "/t/ephm1.1.forward.00/connect/example.com/22",
            "/v1/mint",
            "/v1/node/a",
            "/v1/connect/a",
            "/v1/status/a",
            "/v1/stop/a",
            "/v1/renew/a",
            "/v1/rotate/a",
            "/v1/halt/a",
            "/v1/resume/a",
            "/v1/pair",
            "/v1/mailbox",
            "/v1/leg/a",
            "/v1/net/a/get",
            "/v1/layer/example.com/22",
            "/v1/http/open/example.com/22",
            "/v1/http/s/0123456789abcdef0123456789abcdef/down?at=0",
            "/v1/http/one-layer/example.com/22",
            "/s/0123456789abcdef0123456789abcdef?host=example.com&port=22",
            "/trace",
            "/v1/probe/drip",
            "/v1/probe/anything",
        ] {
            assert_eq!(road(target), Road::Ssh, "{target}");
        }
        for target in ["/llms.txt", "/llms-full.txt?x=1"] {
            assert_eq!(road(target), Road::Docs, "{target}");
        }
        assert_eq!(road("/relays.json?host=example.com&port=22"), Road::Relays);
        assert_eq!(road("/derpmap.json"), Road::DerpMap);
    }

    /// The router of the ssh roads and this table are two lists. A road that
    /// only the first one has is never reached.
    #[test]
    fn each_route_of_the_ssh_roads_has_a_road() {
        let lost: Vec<&str> =
            routes::ROUTES.iter().map(|route| route.example).filter(|path| road(path) == Road::Unknown).collect();
        // The credential of a cover name: `ssh::cover` takes it before this table.
        assert_eq!(lost, [routes::path::DELEGATE], "a request to these paths gets 404");
    }
}
