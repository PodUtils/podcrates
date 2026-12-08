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
    /// reverse road and the mailbox.
    Ssh,
    /// A path of the ssh contract, or a document of a relay, that this
    /// daemon does not serve yet.
    NotYet(&'static str),
    /// No road has the path.
    Unknown,
}

/// The words of `501` for a path of the ssh contract (T-036).
pub const SSH_NOT_YET: &str = "this middleware does not serve the ssh contract yet";
/// The words of `501` for the documents of a relay (T-3104).
pub const DOCS_NOT_YET: &str = "this middleware does not serve the documents of the relays yet";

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
        ssh::path::LLMS | ssh::path::LLMS_FULL | ssh::path::RELAYS | ts::path::DERP_MAP => Road::NotYet(DOCS_NOT_YET),
        ssh::path::TRACE => Road::NotYet(SSH_NOT_YET),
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
            "/v1/layer/example.com/22",
        ] {
            assert_eq!(road(target), Road::Ssh, "{target}");
        }
        assert_eq!(road("/trace"), Road::NotYet(SSH_NOT_YET));
        for target in ["/llms.txt", "/llms-full.txt", "/relays.json", "/derpmap.json"] {
            assert_eq!(road(target), Road::NotYet(DOCS_NOT_YET), "{target}");
        }
    }
}
