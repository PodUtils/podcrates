//! The facts of the own relays (call C1683): each fact of a deployment that
//! the contract of `pod-relay-core` also names has the value of the contract
//! constant, and `pod-relay-core/vectors/relay-facts.json` is the document
//! that the model makes now.

use std::path::{Path, PathBuf};

use pod_relay_core::contract::facts::{self, Deployment, Pin};
use pod_relay_core::contract::{iroh, ssh, ts};
use pod_relay_core::middleware::{Middleware, Relay};
use pod_services::Service;

const WRITE: &str = "run cargo test -p pod-services --test relay_facts -- --ignored write_the_generated_files";

/// The service of each relay and the name of the endpoint of its Worker.
const OWN: [(Relay, &str, &str); 3] = [
    (Relay::Ssh, "ajam-relay", "default"),
    (Relay::Ts, "ajam-ts-relay", "default"),
    (Relay::Iroh, "ajam-iroh-relay", "worker"),
];

fn service(id: &str) -> &'static Service {
    pod_services::get(id).unwrap_or_else(|| panic!("pod-services holds no service {id}"))
}

/// The middlewares of a service: each endpoint with the facts `NAME-region`
/// and `NAME-colo`, in the order of the file.
fn middlewares(service: &Service, relay: Relay) -> Vec<Middleware> {
    let place = |name: &str, what: &str| service.text(&format!("{name}-{what}")).map(str::to_string);
    service
        .endpoints()
        .iter()
        .filter_map(|e| {
            let colo = place(e.name(), "colo")?;
            Some(Middleware {
                name: e.name().to_string(),
                host: e.host().to_string(),
                region: Some(place(e.name(), "region").expect("a middleware with a colo has a region")),
                colo: Some(colo),
                roads: vec![relay.road().to_string()],
                ipv4: None,
                ipv6: None,
            })
        })
        .collect()
}

fn pin(service: &Service) -> Option<Pin> {
    Some(Pin {
        version: service.text("measured-version")?.to_string(),
        spec_sha256: service.text("contract-sha256")?.to_string(),
        spec_bytes: u64::try_from(service.int("contract-bytes")?).ok()?,
    })
}

/// The facts of each deployment, as `pod-services` holds them.
fn deployments() -> Vec<Deployment> {
    OWN.iter()
        .map(|&(relay, id, worker)| {
            let s = service(id);
            Deployment {
                relay,
                service: id.to_string(),
                origin: s
                    .endpoint(worker)
                    .unwrap_or_else(|| panic!("{id} has no endpoint {worker}"))
                    .host()
                    .to_string(),
                hosts: s.endpoints_of("seed").map(|e| e.host().to_string()).collect(),
                middlewares: middlewares(s, relay),
                pin: pin(s),
            }
        })
        .collect()
}

fn generated() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../pod-relay-core/vectors/relay-facts.json")
}

#[test]
fn each_limit_of_the_ssh_relay_is_the_contract_constant() {
    let s = service("ajam-relay");
    for (name, want) in ssh::LIMITS.named() {
        let fact = name.replace('_', "-");
        let got = s.int(&fact).unwrap_or_else(|| panic!("ajam-relay has no fact {fact}"));
        assert_eq!(
            u64::try_from(got).ok(),
            Some(want),
            "ajam-relay {fact} against pod_relay_core::contract::ssh::LIMITS"
        );
    }
    let contract = s.endpoint("contract").expect("the endpoint contract");
    assert_eq!(contract.path(), Some(ssh::path::LLMS_FULL));
}

#[test]
fn the_version_of_each_own_relay_is_the_contract_version() {
    for (relay, id, _) in OWN {
        let want = match relay {
            Relay::Ssh => ssh::VERSION,
            Relay::Ts => ts::VERSION,
            Relay::Iroh => iroh::VERSION,
        };
        assert_eq!(service(id).text("measured-version"), Some(want), "{id} measured-version");
    }
}

#[test]
fn each_own_relay_has_its_middleware() {
    for d in deployments() {
        let names: Vec<&str> = d.middlewares.iter().map(|m| m.name.as_str()).collect();
        assert_eq!(names, ["mw-lax-1"], "{}", d.service);
        let host = &d.middlewares[0].host;
        assert!(host.starts_with("mw-lax-1.") && host.ends_with(".relay.ajam.dev"), "{host}");
        let text = serde_json::to_string(&d.middlewares).unwrap();
        assert_eq!(pod_relay_core::middleware::list(&text).unwrap(), d.middlewares, "a Worker reads the list");
    }
}

#[test]
fn relay_facts_json_equals_the_model() {
    let path = generated();
    let want = facts::text(&deployments());
    let got = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}; {WRITE}", path.display()));
    assert!(got == want, "{} differs from the model; {WRITE}", path.display());
}

/// Writes `relay-facts.json` from the model.
#[test]
#[ignore = "it writes a file of the repository"]
fn write_the_generated_files() {
    std::fs::write(generated(), facts::text(&deployments())).unwrap();
}
