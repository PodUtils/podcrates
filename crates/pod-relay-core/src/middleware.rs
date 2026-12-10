//! The middlewares of a relay deployment (the ruling "Relays", call C1681):
//! the list, the health judgement of a probe, the state of each middleware
//! in the cache of a colo, the order, and the shapes of `/relays.json`,
//! `/health` and the DERP map.
//!
//! Each Worker has a `MIDDLEWARES` list ([`list`]). From the colo that
//! answers, it gets `https://HOST/health` of each middleware that serves its
//! road ([`Table::due`]), gives each answer to [`probe`], and keeps the
//! result in a [`Table`]. [`plan`] gives the order: the `preferred`
//! middlewares (fastest first), then the deployment's own hosts, then the
//! `slow` middlewares. A middleware that is `down` or `unknown` is left out
//! of the order and named in the list of [`shape::middlewares`].
//!
//! The module does no I/O and reads no clock: the caller does each GET and
//! gives the status, the body, the time of the GET and `now_ms`.
//!
//! The vectors are `vectors/middlewares.json`.

pub mod fresh;
pub mod order;
pub mod shape;
pub mod table;

use std::fmt;

use serde::{Deserialize, Serialize};

pub use fresh::{fresh, probe_fresh};
pub use order::{Plan, Probed, in_order, plan};
pub use table::{Record, State, Table};

/// The settings of the probe and of the state. [`Settings::default`] gives
/// the values of the contract of the ssh relay (version 2026-12-08-r8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The longest time of one GET of `/health`; a longer GET is `timeout`.
    pub timeout_ms: u64,
    /// The time after a probe before the next probe of the same middleware.
    pub retry_ms: u64,
    /// A healthy middleware becomes `preferred` when its time is under this
    /// value (`MIDDLEWARE_SLOW_MS`).
    pub slow_ms: u64,
    /// A `preferred` middleware becomes `slow` only when its time is over
    /// this value. A value under `slow_ms` acts as `slow_ms`.
    pub leave_slow_ms: u64,
    /// The number of healthy samples that the state keeps.
    pub samples: usize,
    /// The age after which a sample is dropped.
    pub window_ms: u64,
}

impl Default for Settings {
    fn default() -> Self {
        Self { timeout_ms: 2_500, retry_ms: 30_000, slow_ms: 150, leave_slow_ms: 200, samples: 5, window_ms: 600_000 }
    }
}

/// The road that a relay needs from a middleware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relay {
    /// The ssh relay: the road `forward`.
    Ssh,
    /// The Tailscale DERP relay: the road `derp`.
    Ts,
    /// The iroh relay: the road `iroh`.
    Iroh,
}

impl Relay {
    /// The three relays.
    pub const ALL: [Relay; 3] = [Relay::Ssh, Relay::Ts, Relay::Iroh];

    /// The name of the road in `roads` of a list and of `/health`.
    pub fn road(self) -> &'static str {
        match self {
            Relay::Ssh => "forward",
            Relay::Ts => "derp",
            Relay::Iroh => "iroh",
        }
    }
}

/// One middleware of a `MIDDLEWARES` list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Middleware {
    /// A unique name, for example `mw-lax-1`.
    pub name: String,
    /// The DNS name of the middleware, in lower case.
    pub host: String,
    #[serde(default)]
    pub region: Option<String>,
    #[serde(default)]
    pub colo: Option<String>,
    /// The roads that the middleware serves. An empty list serves each road.
    #[serde(default)]
    pub roads: Vec<String>,
    /// The address of the node in the DERP map (`IPv4`), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv4: Option<String>,
    /// The `IPv6` of the node in the DERP map (`none` disables IPv6), if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ipv6: Option<String>,
}

impl Middleware {
    /// True when the middleware serves the road of `relay`.
    pub fn serves(&self, relay: Relay) -> bool {
        self.roads.is_empty() || self.roads.iter().any(|r| r == relay.road())
    }
}

/// Why a `MIDDLEWARES` list is refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListError {
    /// The text is not a JSON list of middlewares.
    Json(String),
    /// An entry has an empty name.
    Name(usize),
    /// The host of the named entry is not a DNS name.
    Host(String),
    /// Two entries have the same name.
    Twice(String),
}

impl ListError {
    /// The kind of the error, as the vectors name it: `json`, `name`,
    /// `host` or `twice`.
    pub fn kind(&self) -> &'static str {
        match self {
            ListError::Json(_) => "json",
            ListError::Name(_) => "name",
            ListError::Host(_) => "host",
            ListError::Twice(_) => "twice",
        }
    }
}

impl fmt::Display for ListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ListError::Json(e) => write!(f, "the list of middlewares is not correct JSON: {e}"),
            ListError::Name(i) => write!(f, "the middleware {i} has no name"),
            ListError::Host(name) => write!(f, "the host of the middleware {name} is not a DNS name"),
            ListError::Twice(name) => write!(f, "the name {name} is in the list of middlewares two times"),
        }
    }
}

impl std::error::Error for ListError {}

/// Read a `MIDDLEWARES` list: a JSON array of objects with `name`, `host`,
/// and the optional `region`, `colo`, `roads`, `ipv4` and `ipv6`. Each host
/// is put in lower case. An empty text is an empty list.
pub fn list(json: &str) -> Result<Vec<Middleware>, ListError> {
    if json.trim().is_empty() {
        return Ok(Vec::new());
    }
    let mut list: Vec<Middleware> = serde_json::from_str(json).map_err(|e| ListError::Json(e.to_string()))?;
    for i in 0..list.len() {
        let name = list[i].name.trim().to_string();
        if name.is_empty() {
            return Err(ListError::Name(i));
        }
        let host = list[i].host.trim().to_ascii_lowercase();
        if !dns_name(&host) {
            return Err(ListError::Host(name));
        }
        if list[..i].iter().any(|m| m.name == name) {
            return Err(ListError::Twice(name));
        }
        (list[i].name, list[i].host) = (name, host);
    }
    Ok(list)
}

/// A DNS name of letters, digits and `-` in labels of 1 to 63 bytes.
fn dns_name(host: &str) -> bool {
    host.len() <= 253
        && host.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// Why a probe makes a middleware `down`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// The GET did not end in time.
    Timeout,
    /// The GET failed with no answer (DNS, TCP or TLS).
    NoAnswer,
    /// The status was not 200.
    Status(u16),
    /// The body was not a JSON object.
    NotJson,
    /// `ok` was false.
    NotOk,
    /// `paused` was true.
    Paused,
    /// `roads.ROAD` was false.
    Road(&'static str),
    /// `/health` names a contract version older than the client's
    /// ([`fresh()`]).
    Stale { named: String, want: &'static str },
    /// `/health` names a service that is not of the relay ([`fresh()`]).
    Service(String),
}

impl fmt::Display for Reason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Reason::Timeout => f.write_str("timeout"),
            Reason::NoAnswer => f.write_str("no answer"),
            Reason::Status(code) => write!(f, "status {code}"),
            Reason::NotJson => f.write_str("not a JSON object"),
            Reason::NotOk => f.write_str("ok is false"),
            Reason::Paused => f.write_str("paused"),
            Reason::Road(road) => write!(f, "road {road} is false"),
            Reason::Stale { named, want } => write!(f, "contract {named} is older than {want}"),
            Reason::Service(named) => write!(f, "service {named} is not of this relay"),
        }
    }
}

/// The health judgement of one answer of `/health`: a 200 JSON object whose
/// `ok` is not false, which is not `paused`, and whose `roads` does not set
/// the road of `relay` to false.
pub fn judge(status: u16, body: &[u8], relay: Relay) -> Result<(), Reason> {
    if status != 200 {
        return Err(Reason::Status(status));
    }
    let doc: serde_json::Value = serde_json::from_slice(body).map_err(|_| Reason::NotJson)?;
    let doc = doc.as_object().ok_or(Reason::NotJson)?;
    if doc.get("ok").and_then(|v| v.as_bool()) == Some(false) {
        return Err(Reason::NotOk);
    }
    if doc.get("paused").and_then(|v| v.as_bool()) == Some(true) {
        return Err(Reason::Paused);
    }
    let road = relay.road();
    if doc.get("roads").and_then(|r| r.get(road)).and_then(|v| v.as_bool()) == Some(false) {
        return Err(Reason::Road(road));
    }
    Ok(())
}

/// The result of one GET of `/health` that took `elapsed_ms` (the whole
/// HTTPS GET): its time when the middleware is healthy, else the reason.
pub fn probe(status: u16, body: &[u8], elapsed_ms: u64, relay: Relay, settings: &Settings) -> Result<u64, Reason> {
    if elapsed_ms > settings.timeout_ms {
        return Err(Reason::Timeout);
    }
    judge(status, body, relay).map(|()| elapsed_ms)
}

/// The result of two GETs back to back: the faster time when both are
/// healthy, else the first reason. The second GET often reuses the
/// connection of the first, so its time is near one round trip.
pub fn faster(first: Result<u64, Reason>, second: Result<u64, Reason>) -> Result<u64, Reason> {
    Ok(first?.min(second?))
}
