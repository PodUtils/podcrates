//! The documents of each relay and each host (the ruling "Relays", call
//! C1681): `llms.txt` (a short index) and `llms-full.txt` (the whole usage
//! and protocol), made from [`crate::contract`], the facts of the deployment
//! ([`Deployment`], the form of `vectors/relay-facts.json`), the `Host` that
//! the request asked for, and the live state that the caller gives
//! ([`Live`]: the plan of the middlewares, the roads that are on).
//!
//! The Worker of each relay, each middleware and the daemon serve the same
//! text for the same facts: each one calls [`site`] with the `Host` of the
//! request and [`files`] with its live state. A host with no plan of the
//! middlewares (the daemon) serves `/relays.json` of the ts and iroh relays
//! from the same order ([`relays_json`]), and sends a client of
//! `/derpmap.json` to the Worker's map ([`derp_map_url`]).
//!
//! The text is ASCII. A sentence states a fact of the model or of the live
//! state; a fact that the model does not hold is not in the text.

mod iroh;
mod json;
mod ssh;
mod text;
mod ts;

pub use json::{derp_map_url, relays_json};

use crate::contract::facts::Deployment;
use crate::contract::ssh::{LIMITS, Limits};
use crate::middleware::{Plan, Relay};

/// The host of a request that names none, or a `Host` that is not an
/// authority.
pub const NO_HOST: &str = "relay.invalid";

/// The kind of the host that serves a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A host of the Cloudflare deployment: the origin or one of its other
    /// hosts. No UDP, and the edge refuses `Upgrade: DERP`.
    Worker,
    /// A VPS of the `MIDDLEWARES` list of the deployment, on its own
    /// DNS-only name.
    Middleware,
}

/// The host that a request asked for, with its relay and its deployment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Site<'a> {
    pub relay: Relay,
    pub kind: Kind,
    /// The authority of the request, in lower case, with its port if any.
    pub host: String,
    pub deployment: &'a Deployment,
}

impl<'a> Site<'a> {
    /// A site for a host that is not in the facts (for example a local
    /// role on `localhost:8443`). `asked` is the `Host` of the request.
    pub fn new(deployment: &'a Deployment, kind: Kind, asked: Option<&str>) -> Self {
        Site { relay: deployment.relay, kind, host: authority(asked), deployment }
    }

    /// The name of the host with no port.
    pub fn name(&self) -> &str {
        strip_port(&self.host)
    }
}

/// The live state of the host when it makes the documents.
#[derive(Debug, Clone, Default)]
pub struct Live<'a> {
    /// The plan of the middlewares as this host sees them (a Worker probes
    /// them from its colo). `None`: this host does not probe them, and the
    /// documents give the list without a state.
    pub plan: Option<&'a Plan<'a>>,
    /// This host mints tokens of the scope of its relay at `POST /v1/mint`.
    pub mint: bool,
    /// The ssh relay: the reverse road and `POST /v1/pair` are on here.
    pub reverse: bool,
    /// The UDP port of STUN on this host, when it is bound.
    pub stun_port: Option<u16>,
    /// The UDP port of iroh's QUIC address discovery, when it is bound.
    pub qad_port: Option<u16>,
    /// The program and its version that serve the host, for example
    /// `podrelay 0.9.0`.
    pub server: Option<&'a str>,
    /// The ssh relay: the limits of a session in force here; by default,
    /// the contract's.
    pub limits: Limits,
}

impl Live<'_> {
    /// The live state that the contract gives to a host of a kind: a Worker
    /// mints and has no UDP; a middleware mints and binds the UDP ports of
    /// the contract. The ssh relay's reverse road is on the Worker only.
    pub fn of(kind: Kind, relay: Relay) -> Self {
        let middleware = kind == Kind::Middleware;
        Live {
            plan: None,
            mint: true,
            reverse: relay == Relay::Ssh && !middleware,
            stun_port: (middleware && relay == Relay::Ts).then_some(crate::contract::ts::STUN_PORT),
            qad_port: (middleware && relay == Relay::Iroh).then_some(crate::contract::iroh::QAD_PORT),
            server: None,
            limits: match (kind, relay) {
                (Kind::Worker, Relay::Ssh) => {
                    Limits { reverse_queue_bytes: crate::contract::ssh::reverse::WORKER_QUEUE_BYTES, ..LIMITS }
                }
                _ => LIMITS,
            },
        }
    }
}

/// The two documents of a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Files {
    /// `/llms.txt`: the short index.
    pub index: String,
    /// `/llms-full.txt`: the whole document.
    pub full: String,
}

/// The documents of `site` with the live state `live`.
pub fn files(site: &Site<'_>, live: &Live<'_>) -> Files {
    match site.relay {
        Relay::Ssh => Files { index: ssh::index(site, live), full: ssh::full(site, live) },
        Relay::Ts => Files { index: ts::index(site, live), full: ts::full(site, live) },
        Relay::Iroh => Files { index: iroh::index(site, live), full: iroh::full(site, live) },
    }
}

/// The site of the `Host` that a request asked for: the deployment whose
/// origin or other host has that name is a [`Kind::Worker`]; the one whose
/// middleware has it is a [`Kind::Middleware`]. A name in no deployment
/// gives `None`; the caller then uses [`Site::new`].
pub fn site<'a>(deployments: &'a [Deployment], asked: Option<&str>) -> Option<Site<'a>> {
    let host = authority(asked);
    let name = strip_port(&host);
    deployments.iter().find_map(|d| {
        let kind = if d.origin == name || d.hosts.iter().any(|h| h == name) {
            Kind::Worker
        } else if d.middlewares.iter().any(|m| m.host == name) {
            Kind::Middleware
        } else {
            return None;
        };
        Some(Site { relay: d.relay, kind, host: host.clone(), deployment: d })
    })
}

/// The site of the `Host` that a request asked for, on a host that serves
/// the relays `on` (the daemon of a middleware): the site of the facts
/// where its relay is on; else the relay of `on` whose name is a label of
/// the host's name (`mw-1.ts.example`); else the first relay of `on`. The
/// last two are a [`Kind::Middleware`]. `None` where `on` is empty or the
/// facts have no deployment of the relay.
pub fn site_on<'a>(deployments: &'a [Deployment], asked: Option<&str>, on: &[Relay]) -> Option<Site<'a>> {
    if let Some(site) = site(deployments, asked).filter(|s| on.contains(&s.relay)) {
        return Some(site);
    }
    let host = authority(asked);
    let labels = || strip_port(&host).split('.');
    let named = on.iter().copied().find(|r| labels().any(|label| label == crate::contract::facts::name(*r)));
    let relay = named.or_else(|| on.first().copied())?;
    let deployment = deployments.iter().find(|d| d.relay == relay)?;
    Some(Site::new(deployment, Kind::Middleware, asked))
}

/// The `Host` of a request, where it is an authority: a name, an address or
/// `[v6]`, with a port or none, at most 261 bytes. Any other text is the
/// client's own and goes into no document: it gives [`NO_HOST`].
pub fn authority(asked: Option<&str>) -> String {
    let given = asked.map(str::trim).unwrap_or_default();
    let fits = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b':' | b'[' | b']');
    if !given.is_empty() && given.len() <= 261 && given.bytes().all(fits) {
        given.to_ascii_lowercase()
    } else {
        NO_HOST.to_string()
    }
}

/// The name of an authority with no port: `[v6]` stays as it is.
pub(crate) fn strip_port(host: &str) -> &str {
    match host.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
        Some((name, port)) if name.ends_with(']') && port.parse::<u16>().is_ok() => name,
        _ => host,
    }
}
