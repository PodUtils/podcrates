//! The facts of the three relays as one JSON document,
//! `vectors/relay-facts.json` (call C1683): the contract of each relay from
//! the constants of this crate, and the facts of each deployment that the
//! caller reads from `pod-services`.
//!
//! The copies that other repositories hold are made from this document:
//!
//! * podssh's `relay-limits.toml` is `relays.ssh.contract.limits`.
//! * podssh's `relay-facts.toml`: its pin is `relays.ssh.deployment.pin`, its
//!   paths are `relays.ssh.contract.paths`, its caps of the reverse road are
//!   `relays.ssh.contract.reverse`, its closes are
//!   `relays.ssh.contract.closes`.
//! * The `MIDDLEWARES` of a Worker is `relays.NAME.deployment.middlewares`
//!   (the form of [`crate::middleware::list`]), and the `limits` of its
//!   `/relays.json` are `relays.NAME.contract.limits`.

use serde_json::{Map, Value, json};

use crate::middleware::{Middleware, Relay};

/// The schema of the document.
pub const SCHEMA: &str = "relay-facts.v1";

/// The contract document of a deployment as it was measured: the pin that a
/// watch compares with the live document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pin {
    /// The version in `/health`.
    pub version: String,
    /// The SHA-256 of `llms-full.txt`, lowercase hex.
    pub spec_sha256: String,
    /// The length of `llms-full.txt`.
    pub spec_bytes: u64,
}

/// The facts of one deployment of a relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deployment {
    pub relay: Relay,
    /// The id of the service in `pod-services`.
    pub service: String,
    /// The host of the Worker: the fallback after the middlewares.
    pub origin: String,
    /// The other hosts of the deployment (the seed of a pool), in order.
    pub hosts: Vec<String>,
    /// The `MIDDLEWARES` list of the deployment, in order.
    pub middlewares: Vec<Middleware>,
    pub pin: Option<Pin>,
}

/// The name of a relay in the document.
pub fn name(relay: Relay) -> &'static str {
    match relay {
        Relay::Ssh => "ssh",
        Relay::Ts => "ts",
        Relay::Iroh => "iroh",
    }
}

/// The contract of a relay as JSON.
pub fn contract(relay: Relay) -> Value {
    match relay {
        Relay::Ssh => super::ssh::json(),
        Relay::Ts => super::ts::json(),
        Relay::Iroh => super::iroh::json(),
    }
}

impl Deployment {
    pub fn json(&self) -> Value {
        let pin = self
            .pin
            .as_ref()
            .map(|p| json!({"version": p.version, "spec_sha256": p.spec_sha256, "spec_bytes": p.spec_bytes}));
        json!({
            "service": self.service,
            "origin": self.origin,
            "hosts": self.hosts,
            "middlewares": self.middlewares,
            "pin": pin,
        })
    }
}

/// The document: the token form, and for each relay its contract and the
/// facts of its deployment. A relay with no deployment has the deployment
/// `null`.
pub fn document(deployments: &[Deployment]) -> Value {
    let mut relays = Map::new();
    for relay in Relay::ALL {
        let deployment = deployments.iter().find(|d| d.relay == relay).map_or(Value::Null, Deployment::json);
        relays.insert(name(relay).to_string(), json!({"contract": contract(relay), "deployment": deployment}));
    }
    json!({"schema": SCHEMA, "token": super::token_json(), "relays": relays})
}

/// The facts of each deployment that a document of [`document`] holds, in
/// the order of [`Relay::ALL`]; a relay whose deployment is `null` gives
/// none. A Worker reads `vectors/relay-facts.json` with it.
pub fn deployments(doc: &Value) -> Result<Vec<Deployment>, String> {
    if doc["schema"] != SCHEMA {
        return Err(format!("the schema is not {SCHEMA}"));
    }
    let mut out = Vec::new();
    for relay in Relay::ALL {
        let d = &doc["relays"][name(relay)]["deployment"];
        if d.is_null() {
            continue;
        }
        let text = |key: &str| d[key].as_str().map(str::to_string).ok_or(format!("{}: no text {key}", name(relay)));
        let list = |key: &str| -> Result<Vec<String>, String> {
            serde_json::from_value(d[key].clone()).map_err(|e| format!("{}: {key}: {e}", name(relay)))
        };
        let middlewares = serde_json::from_value(d["middlewares"].clone())
            .map_err(|e| format!("{}: middlewares: {e}", name(relay)))?;
        let pin = match &d["pin"] {
            Value::Null => None,
            p => Some(Pin {
                version: p["version"].as_str().ok_or("pin: no version")?.to_string(),
                spec_sha256: p["spec_sha256"].as_str().ok_or("pin: no spec_sha256")?.to_string(),
                spec_bytes: p["spec_bytes"].as_u64().ok_or("pin: no spec_bytes")?,
            }),
        };
        out.push(Deployment {
            relay,
            service: text("service")?,
            origin: text("origin")?,
            hosts: list("hosts")?,
            middlewares,
            pin,
        });
    }
    Ok(out)
}

/// The facts of each own deployment, as `vectors/relay-facts.json` held
/// them when this crate was built: a host that has no copy of its own (the
/// daemon of a middleware) writes its documents from them. A document that
/// does not read gives none.
pub fn own() -> Vec<Deployment> {
    let doc = serde_json::from_str(include_str!("../../vectors/relay-facts.json")).unwrap_or(Value::Null);
    deployments(&doc).unwrap_or_default()
}

/// The text of the document: JSON with two spaces and a last new line.
pub fn text(deployments: &[Deployment]) -> String {
    let mut out = serde_json::to_string_pretty(&document(deployments)).expect("a JSON value writes");
    out.push('\n');
    out
}
