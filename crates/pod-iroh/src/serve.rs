//! The server road of an iroh relay on a middleware (the ruling "Relays",
//! GitHub #312): `/relay` and `/ping` on a stream that the caller accepted,
//! after its TLS, and whose head it read; QUIC address discovery on a UDP
//! socket that the caller bound ([`qad`]).
//!
//! `/relay` runs iroh-relay's own server code (its feature `server`, the
//! fork in `vendor/`): the handshake by which a client proves its
//! endpoint's key, the hook of access, and the registry of clients, which
//! forwards each datagram to the key that it names. iroh-relay serves the
//! route with hyper on a listener of its own; here the caller read the
//! head already, so the upgrade is answered here, and the session's messages
//! go to iroh-relay as its embedders hand them. Before the upgrade, the
//! [`Gate`] asks for a live `iroh` token: no token or a refused one gets
//! 401. Version 3, whose client signs the URL that it dialed, is offered
//! where the caller gives the relay's URLs; v2 and v1 beside it. After the
//! handshake, the hook of access sees the proven key: the caller's [`Door`]
//! admits the keys of its rule (a relay that mints for keys). A planned
//! stop ([`Relay::stop`]) closes each session with `1012 relay
//! restarting`.

mod door;
mod frames;
mod gate;
pub mod qad;

use std::sync::{Arc, RwLock};
use std::time::Duration;

use iroh::EndpointId;
use iroh_relay::KeyCache;
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::handshake::{self, SuccessfulAuthentication};
use iroh_relay::server::client::Config as ClientConfig;
use iroh_relay::server::clients::Clients;
use iroh_relay::server::streams::RelayedStream;
use iroh_relay::server::{AllowAll, ClientRequest, DynAccessControl, Metrics, RelayUrls};
use pod_core::http1::{Request, refusal};
use pod_core::stop::Stop;
use pod_relay_core::stop::{CODE as RESTART_CODE, REASON as RESTART_REASON};
use pod_ws::server;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

pub use door::{DENIED, Door, Rule};
pub use frames::{Frames, bridge};
pub use gate::{Gate, Shut, now_ms, query_token};

/// The largest message that a client may send: iroh-relay's own bound of a
/// frame (`MAX_FRAME_SIZE`), which its server gives tokio-websockets.
const MAX_MESSAGE: usize = 1024 * 1024;
/// How long a client has for its handshake, as iroh-relay's server bounds
/// the establishment of a connection.
const HANDSHAKE: Duration = Duration::from_secs(10);
/// The endpoints' keys that iroh-relay keeps parsed.
const KEY_CACHE: usize = 1024;
/// The versions that the road offers, newest first, where it holds the
/// relay's URLs: v3's client signs the challenge with the URL that it
/// dialed, which the handshake checks against them.
const OFFERED: [ProtocolVersion; 3] = [ProtocolVersion::V3, ProtocolVersion::V2, ProtocolVersion::V1];
/// The versions that bind no URL: all that the road offers with no URL, as
/// iroh-relay's own server offers with no relay URL.
const UNBOUND: [ProtocolVersion; 2] = [ProtocolVersion::V2, ProtocolVersion::V1];

/// The path of the relay.
pub const RELAY_PATH: &str = "/relay";
/// The path of the probe of latency.
pub const PING_PATH: &str = "/ping";

/// What [`Relay::serve`] did with one request. No variant holds the token or
/// the query.
#[derive(Debug)]
pub enum Outcome {
    /// The client is in the registry: its datagrams flow until it ends.
    Up(EndpointId),
    /// An answer of `status` before the upgrade, for the reason `why`.
    Refused { status: u16, why: String },
    /// The handshake or the hook of access failed after the upgrade.
    Failed(String),
}

/// One iroh relay: its registry of clients, its gate and its URLs. Clone it
/// into each connection's task.
#[derive(Clone, Debug)]
pub struct Relay {
    inner: Arc<Inner>,
}

#[derive(Debug)]
struct Inner {
    clients: Clients,
    keys: KeyCache,
    metrics: Arc<Metrics>,
    gate: Gate,
    access: Arc<dyn DynAccessControl>,
    urls: RwLock<Option<RelayUrls>>,
    stop: Stop,
}

impl Relay {
    /// A relay that admits what `gate` admits, with no URL (v2 and v1
    /// alone) and no hook of access past the gate.
    pub fn new(gate: Gate) -> Relay {
        Relay::with(gate, None, Arc::new(AllowAll))
    }

    /// A relay with `gate`, the relay's own `urls` (which offer v3), and
    /// `access`, iroh-relay's hook that sees each client's proven key.
    pub fn with(gate: Gate, urls: Option<RelayUrls>, access: Arc<dyn DynAccessControl>) -> Relay {
        let inner = Inner {
            clients: Clients::default(),
            keys: KeyCache::new(KEY_CACHE),
            metrics: Arc::new(Metrics::default()),
            gate,
            access,
            urls: RwLock::new(urls),
            stop: Stop::default(),
        };
        Relay { inner: Arc::new(inner) }
    }

    /// Replace the relay's URLs, as a change of its certificate's names
    /// asks: the next handshake of v3 takes them.
    pub fn set_urls(&self, urls: Option<RelayUrls>) {
        *self.inner.urls.write().unwrap_or_else(|poisoned| poisoned.into_inner()) = urls;
    }

    fn urls(&self) -> Option<RelayUrls> {
        self.inner.urls.read().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    /// The registry of the clients: their count, and a way to cut one.
    pub fn clients(&self) -> &Clients {
        &self.inner.clients
    }

    /// iroh-relay's counters of this relay.
    pub fn metrics(&self) -> &Arc<Metrics> {
        &self.inner.metrics
    }

    /// A planned stop: each session closes with `1012 relay restarting`, as
    /// iroh-relay's server sends no message of a restart; a client that
    /// upgrades after the stop began gets the close at once. Whether each
    /// session ended at its client's answer within `limit`.
    pub async fn stop(&self, limit: Duration) -> bool {
        self.inner.stop.run(limit).await
    }

    /// Serve one request of `/relay`: the gate, the upgrade, the handshake,
    /// the hook of access, then the client's datagrams in the registry.
    /// `pending` holds the bytes that came after the head.
    pub async fn serve<S>(&self, mut stream: S, head: &Request, pending: Vec<u8>) -> Outcome
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let key = match server::check_upgrade(head) {
            Ok(key) => key,
            Err(refused) => {
                let _ = stream.write_all(&refused.answer()).await;
                return Outcome::Refused { status: refused.status, why: refused.why };
            }
        };
        if let Err(shut) = self.inner.gate.check_head(head) {
            let why = format!("{RELAY_PATH}: {shut}");
            let _ = stream.write_all(&refusal(401, &why, &[("WWW-Authenticate", "Bearer")])).await;
            return Outcome::Refused { status: 401, why };
        }
        let urls = self.urls();
        let Some(version) = version_of(head, urls.is_some()) else {
            let offered: Vec<&str> = offered(urls.is_some()).iter().map(ProtocolVersion::to_str).collect();
            let why = format!("{RELAY_PATH}: a WebSocket of a subprotocol of {}", offered.join(", "));
            let _ = stream.write_all(&refusal(400, &why, &[])).await;
            return Outcome::Refused { status: 400, why };
        };
        if let Err(e) = stream.write_all(&server::switching_to(&key, Some(version.to_str()))).await {
            return Outcome::Failed(format!("the answer of the upgrade: {e}"));
        }
        let session = server::session(stream, pending, None);
        if self.inner.stop.stopping() {
            let _ = session.send_close(RESTART_CODE, RESTART_REASON).await;
            return Outcome::Failed(format!("a planned stop: {RESTART_CODE} {RESTART_REASON}"));
        }
        session.set_receive_cap(MAX_MESSAGE);
        let mut frames = bridge(Arc::new(session), &self.inner.stop);
        // The URLs bind the signature from v3 on; v2 and v1 bind none.
        let bound = urls.filter(|_| version >= ProtocolVersion::V3);
        let proven = match tokio::time::timeout(HANDSHAKE, authenticate(&mut frames, bound.as_ref())).await {
            Ok(Ok(proven)) => proven,
            Ok(Err(why)) => return Outcome::Failed(format!("a handshake of {} failed: {why}", version.to_str())),
            Err(_) => return Outcome::Failed(format!("a handshake took more than {} s", HANDSHAKE.as_secs())),
        };
        let asked = ClientRequest::new(proven.client_key, version, parts_of(head));
        let endpoint = asked.endpoint_id();
        let guard = match proven.authorize_with(&asked, &self.inner.access, &mut frames).await {
            Ok(guard) => guard,
            Err(why) => return Outcome::Failed(format!("the hook of access refused the endpoint: {why}")),
        };
        let stream = RelayedStream::new(frames, self.inner.keys.clone());
        self.inner.clients.register(ClientConfig::new(guard, stream, version), self.inner.metrics.clone());
        Outcome::Up(endpoint)
    }
}

/// The relay's URLs for v3 from the names of its certificate, `names`, on
/// the TLS port `port`: `https://NAME/`, and `https://NAME:PORT/` where the
/// port is not 443, as a client names the URL that it dialed. A name that a
/// URL cannot hold (a wildcard, an empty one) gives none; with no URL, the
/// road offers v2 and v1 alone.
pub fn urls_of(names: &[String], port: u16) -> Option<RelayUrls> {
    let mut urls = Vec::new();
    for name in names.iter().map(|name| name.trim().trim_end_matches('.')).filter(|name| !name.contains('*')) {
        urls.push(format!("https://{name}/"));
        if port != 443 && port != 0 {
            urls.push(format!("https://{name}:{port}/"));
        }
    }
    let parsed = urls.iter().filter_map(|url| url.parse::<iroh::RelayUrl>().ok());
    RelayUrls::new(parsed.filter(|url| url.signature_canonical().is_some())).ok()
}

/// The answer of `GET /ping`, as iroh-relay's server gives it: 200, no body.
pub fn ping() -> Vec<u8> {
    b"HTTP/1.1 200 OK\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_vec()
}

/// The client's proof of its key. No header of keying material: the
/// caller's TLS is not reachable here, so the challenge proves the key, one
/// round trip more. With `urls`, for v3, the signature must name one of
/// them; with none, for v2 and v1, it names no URL.
async fn authenticate(
    frames: &mut Frames,
    urls: Option<&RelayUrls>,
) -> Result<SuccessfulAuthentication, handshake::Error> {
    match urls {
        Some(urls) => handshake::serverside_url_bound(frames, None, urls).await,
        None => unbound(frames).await,
    }
}

/// The handshake of v2 and v1, whose signature names no URL: iroh-relay 1.6
/// marks it deprecated, as such a signature can be replayed at another
/// relay. The road calls it only where v2 or v1 was chosen.
#[allow(deprecated)]
async fn unbound(frames: &mut Frames) -> Result<SuccessfulAuthentication, handshake::Error> {
    handshake::serverside(frames, None).await
}

/// The versions that the road offers: [`OFFERED`] where it holds the
/// relay's URLs (`bound`), else [`UNBOUND`].
fn offered(bound: bool) -> &'static [ProtocolVersion] {
    if bound { &OFFERED } else { &UNBOUND }
}

/// The newest version of [`offered`] that the client offers, as
/// iroh-relay's server picks it; none for a request that offers none.
fn version_of(head: &Request, bound: bool) -> Option<ProtocolVersion> {
    head.headers
        .iter()
        .filter(|(name, _)| name == "sec-websocket-protocol")
        .flat_map(|(_, value)| value.split(','))
        .filter_map(|word| ProtocolVersion::match_from_str(word.trim()))
        .filter(|version| offered(bound).contains(version))
        .max()
}

/// The head as iroh-relay's hook of access reads it; a head that `http`
/// does not take is given as `GET /`.
fn parts_of(head: &Request) -> http::request::Parts {
    let mut built = http::Request::builder().method("GET").uri(head.target.as_str());
    for (name, value) in &head.headers {
        built = built.header(name.as_str(), value.as_str());
    }
    match built.body(()) {
        Ok(asked) => asked.into_parts().0,
        Err(_) => http::Request::new(()).into_parts().0,
    }
}

#[cfg(test)]
#[path = "serve_tests.rs"]
mod tests;
