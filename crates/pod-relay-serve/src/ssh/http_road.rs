//! The HTTP road: a session of the forward road over plain requests of
//! HTTP/1.1, where a proxy refuses the WebSocket upgrade, in its split,
//! serial and one-POST forms (the wire of `pod_relay::http_road`, whose
//! client is `pod-relay`'s). Each session goes to a target of the forward
//! road, checked and dialed as `/connect/` checks and dials one, with its
//! token, its policy, its way out through the host's proxy and its limits
//! ([`sessions`]). A connection carries one request after another while its
//! client keeps it, as the split form's two connections need ([`serve`]); a
//! request of another path that comes on it goes back to the road's routes.
//!
//! A session of the road may carry a link of the resumable layer instead of
//! a target's connection (`/v1/http/open-layer/`, `/v1/http/one-layer/`):
//! where a way refuses the upgrade of `/v1/layer/`, the client opens one of
//! the road for each link, with the same checks, and the road gives its
//! bytes to the layer (`super::layer::link`), which holds the target across
//! links.
//!
//! A planned stop ends each session of the split and serial forms with
//! `1012 relay restarting`, in the `410` of the next request
//! ([`Sessions::restart`]).
//!
//! The pure parts (the bounds, the id and the key, the state beside the
//! window up) are `pod_relay_core::ssh::http_road`.

pub mod answers;
pub mod one;
pub mod pumps;
pub mod sessions;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::{Request, read_request};
use pod_relay::http_road::window::Refusal;
use pod_relay::http_road::{
    BATCH_MAX, DOWN_MAX, KEY, Kind, ONE_LAYER, OPEN, OPEN_LAYER, PREFIX, Route, WAIT_MAX, layer_route, query, route,
};
use pod_relay_core::ssh::asked::{Asked, asked};
use pod_relay_core::ssh::http_road::{self as core, Wire};
use pod_relay_core::ssh::policy::shown;
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::target::TOKEN_HEADER;
use pod_relay_core::ssh::usage::Meter;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};

use super::Ssh;
use super::dial::{cannot_reach, plan, target as dial};
use super::egress::Plan;
use answers::{refusal, refuse, whole, write};
use sessions::Session;
pub use sessions::Sessions;

/// How long a kept connection waits for its next request.
const KEEP_IDLE: Duration = Duration::from_secs(60);
/// The largest body of a request that carries no batch.
const SMALL_BODY: usize = 4096;

/// The bounds of the wire, as the client's crate holds them.
pub const WIRE: Wire = Wire { batch_max: BATCH_MAX, down_max: DOWN_MAX, wait_max_ms: WAIT_MAX.as_millis() as u64 };

/// The far side of a new session of the road, as two halves: its target's
/// connection, or a link of the resumable layer.
pub type Far = (Box<dyn AsyncRead + Send + Unpin>, Box<dyn AsyncWrite + Send + Unpin>);

/// Whether the request-target `target` is one of the road's.
pub fn serves(target: &str) -> bool {
    target.split('?').next().unwrap_or_default().starts_with(PREFIX)
}

/// The road's own limits, which `/relays.json` names in `limits.http`.
pub fn limits() -> serde_json::Value {
    core::limits(&WIRE)
}

/// Serve the road's requests on `stream`, `head` the first, `pending` the
/// bytes after its head: the stream and a request of another path, when one
/// came on a connection that the road kept. The lines of its sessions name
/// the client at `from` and the target.
pub async fn serve<S>(
    mut stream: S,
    mut head: Request,
    mut pending: Vec<u8>,
    ssh: Arc<Ssh>,
    from: Option<IpAddr>,
) -> Option<(S, Request, Vec<u8>)>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    loop {
        let keep = head.minor == 1 && !head.has_token("connection", "close");
        let path = head.target.split('?').next().unwrap_or_default().to_string();
        // A link of the layer opens as a session does, at its own paths.
        let (asked, layer) = match layer_route(&path) {
            Some(opened) => (Some(opened), true),
            None => (route(&path), false),
        };
        // The one-POST form takes the connection: its body is the way up.
        if asked == Some(Route::One) {
            one::serve(stream, head, pending, ssh, layer, from).await;
            return None;
        }
        let max = match asked {
            Some(Route::Session(_, Kind::Up | Kind::Exchange)) => BATCH_MAX,
            _ => SMALL_BODY,
        };
        let (batch, rest) = match answers::body(&mut stream, &head, pending, max).await {
            Ok(read) => read,
            Err(Some((status, why))) => {
                let _ = write(&mut stream, refuse(status, &why, &[], false), false).await;
                let _ = stream.shutdown().await;
                return None;
            }
            Err(None) => return None,
        };
        let kept = match asked {
            None => write(&mut stream, refuse(404, &format!("{path}: not found"), &[], keep), keep).await,
            Some(Route::Open) => open(&mut stream, &head, &ssh, keep, layer, from).await,
            // Served above, before a body is read.
            Some(Route::One) => Some(false),
            Some(Route::Session(id, kind)) => match ssh.http.find(&id, head.header(KEY)) {
                None => {
                    let reply = refusal(Refusal::UnknownSession, "http: no such session", &[], keep);
                    write(&mut stream, reply, keep).await
                }
                Some(session) => {
                    let q = query(&head.target);
                    match kind {
                        Kind::Up => answers::up(&mut stream, &session, q, batch, keep).await,
                        Kind::Down => answers::down(&mut stream, &session, q, keep).await,
                        Kind::Exchange => answers::exchange(&mut stream, &session, q, batch, keep).await,
                        Kind::Close => answers::close(&mut stream, &session, keep).await,
                    }
                }
            },
        };
        if kept != Some(true) {
            let _ = stream.shutdown().await;
            return None;
        }
        let Ok(Ok((mut next, after))) = tokio::time::timeout(KEEP_IDLE, read_request(&mut stream, rest)).await else {
            let _ = stream.shutdown().await;
            return None;
        };
        super::request::origin_form(&mut next);
        if !serves(&next.target) {
            return Some((stream, next, after));
        }
        (head, pending) = (next, after);
    }
}

/// `POST /v1/http/open/HOST/PORT[?family=4|6]`, with the forward token:
/// the target checked and dialed, then a new session. With `layer`, `POST
/// /v1/http/open-layer/HOST/PORT`: the target checked, and the session's
/// bytes one link of the layer, which dials the target itself.
async fn open<S>(
    stream: &mut S,
    head: &Request,
    ssh: &Arc<Ssh>,
    keep: bool,
    layer: bool,
    from: Option<IpAddr>,
) -> Option<bool>
where
    S: AsyncWrite + Unpin,
{
    let at = if layer { OPEN_LAYER } else { OPEN };
    let (far, meter, of) = match reach(stream, head, ssh, at, keep, from).await {
        Ok(reached) => reached,
        Err(kept) => return kept,
    };
    let (session, key) = match Session::open(ssh.clone(), meter, of.clone()) {
        Ok(opened) => opened,
        Err(why) => return write(stream, refuse(503, &format!("http: {why}"), &[], keep), keep).await,
    };
    ssh.http.insert(session.clone());
    pumps::start(&session, far);
    ssh.event_of(&of, if layer { "http open layer" } else { "http open" });
    // A session after a planned stop began: its first request hears it.
    if ssh.stop.stopping() {
        session.end(pod_relay_core::stop::CODE, pod_relay_core::stop::REASON);
    }
    let doc = core::opened(&session.id, &key, &WIRE);
    write(stream, whole(200, &[], doc.to_string().as_bytes(), "application/json", keep), keep).await
}

/// The far side of a new session of the road, of either form, at the path
/// `path` (its prefix before `HOST/PORT`), once [`checked`]: the target
/// dialed as the forward road dials it; at a path of the layer, a new link
/// of the layer, which dials the target after its handshake, as a link of
/// `/v1/layer/` does. With the connection's [`Of`], which names its client
/// and target. A refusal is written, and `Err` holds what its write gave.
async fn reach<S>(
    stream: &mut S,
    head: &Request,
    ssh: &Arc<Ssh>,
    path: &str,
    keep: bool,
    from: Option<IpAddr>,
) -> Result<(Far, Meter, Of), Option<bool>>
where
    S: AsyncWrite + Unpin,
{
    let (asked, planned, meter) = checked(stream, head, ssh, path, keep, from).await?;
    let target = shown(&asked.host, asked.port);
    let of = Of::client(from).to(&target);
    if path == OPEN_LAYER || path == ONE_LAYER {
        let (up, down) = tokio::io::split(super::layer::link(ssh, asked.host, planned, of.clone()));
        let far: Far = (Box::new(up), Box::new(down));
        return Ok((far, meter, of));
    }
    // As the forward road dials: through the host's proxy when one is set,
    // the owner told of the proxy's fault, and the unsent bytes bounded.
    let tcp = match dial(&asked.host, &planned, ssh).await {
        Ok(tcp) => tcp,
        Err(said) => {
            let reach = cannot_reach(&target, &said);
            ssh.event_of(&of, &format!("refused 502 {reach}"));
            return Err(write(stream, refuse(502, &format!("relay: {reach}"), &[], keep), keep).await);
        }
    };
    let (up, down) = tcp.into_split();
    let far: Far = (Box::new(up), Box::new(down));
    Ok((far, meter, of))
}

/// The checks of a new session of the road at the path `path`: the token
/// and its budget, the target by the policy, the bound on sessions at once.
/// The target and the plan of its dial, and the meter of its token's key;
/// a refusal is written, and `Err` holds what its write gave. A link of the
/// layer is refused in the layer's words, as on `/v1/layer/`.
async fn checked<S>(
    stream: &mut S,
    head: &Request,
    ssh: &Ssh,
    path: &str,
    keep: bool,
    from: Option<IpAddr>,
) -> Result<(Asked, Plan, Meter), Option<bool>>
where
    S: AsyncWrite + Unpin,
{
    let who = if path == OPEN_LAYER || path == ONE_LAYER { "layer" } else { "http" };
    let Some(token) = head.header(TOKEN_HEADER).filter(|t| ssh.forward_ok(t)) else {
        let reply = refusal(Refusal::NotAllowed, &format!("{who}: missing or wrong token"), &[], keep);
        return Err(write(stream, reply, keep).await);
    };
    // The token's key, and its budget, before anything is dialed.
    let meter = match ssh.usage.meter(token, ssh.mint.keyed()) {
        Ok(meter) => meter,
        Err(why) => {
            let reply = refusal(Refusal::NotAllowed, &format!("{who}: {why}"), &[], keep);
            return Err(write(stream, reply, keep).await);
        }
    };
    let Some(asked) = asked(&head.target.replacen(path, "/connect/", 1)) else {
        let shown_path = head.target.split('?').next().unwrap_or_default();
        let why = format!("{shown_path}: the path is {path}HOST/PORT");
        return Err(write(stream, refuse(400, &why, &[], keep), keep).await);
    };
    if let Some(why) = ssh.policy.blocked_port(asked.port) {
        let of = Of::client(from).to(&shown(&asked.host, asked.port));
        let why = format!("{who}: {why}");
        ssh.say_refused(&of, 400, &why, None);
        let reply = answers::refusal_with_status(400, Refusal::NotAllowed, &why, &[], keep);
        return Err(write(stream, reply, keep).await);
    }
    if ssh.http.live() >= core::MOST {
        let why = format!("http: {} sessions at once at most", core::MOST);
        return Err(write(stream, refuse(503, &why, &[("Retry-After", "5".to_string())], keep), keep).await);
    }
    let planned = match plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &asked.host, asked.port, asked.family).await {
        Ok(planned) => planned,
        Err(refused) => {
            // Each refusal is a line, as on the other roads.
            let of = Of::client(from).to(&shown(&asked.host, asked.port));
            ssh.say_refused(&of, refused.status(), &refused.answer(), refused.logged());
            // The policy's refusal is the road's `not allowed`; another
            // status (a target that cannot be reached) keeps its own words.
            let reply = match refused.status() {
                403 => refusal(Refusal::NotAllowed, &refused.answer(), &[], keep),
                status => refuse(status, &refused.answer(), &[], keep),
            };
            return Err(write(stream, reply, keep).await);
        }
    };
    Ok((asked, planned, meter))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_road_s_paths_are_its_own() {
        assert!(serves("/v1/http/open/github.com/22?family=4"));
        assert!(serves("/v1/http/s/0123456789abcdef0123456789abcdef/down?at=0"));
        assert!(serves("/v1/http/open-layer/github.com/22") && serves("/v1/http/one-layer/github.com/22"));
        assert!(!serves("/v1/httpx") && !serves("/connect/h/22") && !serves("/v1/probe/drip"));
        assert_eq!(crate::route::road("/v1/http/open/github.com/22"), crate::route::Road::Ssh);
    }

    /// The limits that `/relays.json` names are the ones that the road
    /// holds, so that a client that reads them meets no other.
    #[test]
    fn the_limits_are_the_ones_the_road_holds() {
        let l = limits();
        assert_eq!(l["batch_max_bytes"], serde_json::json!(BATCH_MAX), "no node in front of the daemon");
        assert_eq!(
            (&l["down_max_bytes"], &l["wait_max_ms"]),
            (&serde_json::json!(DOWN_MAX), &serde_json::json!(25_000))
        );
        assert_eq!(l["window_batches"], serde_json::json!(core::WINDOW));
    }
}
