//! One connection of the TLS listener: the handshake, the head of one
//! request, and its road; or, where the ssh road serves it, the cleartext
//! road, when the first byte of the connection begins no TLS handshake. The
//! byte is peeked, so TLS reads its ClientHello whole. A request that comes
//! on a connection that the HTTP road or a probe kept goes through the same
//! router: a probe of DERP or of iroh keeps its connection, as derper's does
//! (`pod_relay_core::ssh::routes::keeps_probe`). A ClientHello of a name
//! that the owner publishes goes to the node of its pair before any TLS of
//! the daemon's (`ssh::published`). Where the owner names an sshd, a
//! connection whose first four bytes are `SSH-` goes to it, peeked too
//! (`ssh::sshd`). A connection whose TLS chose `h2` takes HTTP/2
//! ([`crate::http2`]): each stream goes to the same router.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::Event;
use pod_core::http1::{Request, refusal};
use pod_cover::wire;
use pod_derp::server::http::Asked;
use pod_iroh::serve::{Outcome, ping};
use pod_proxy::http::request::read_request;
use pod_relay_core::ssh::routes;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use crate::budget::{Held, OVER_CODE, OVER_REASON, Ticket};
use crate::covered::{self, Gate};
use crate::route::{self, Road};
use crate::ssh::request::Kept;
use crate::{Daemon, HANDSHAKE, HEAD, event, health, ssh};

/// The words of `404` for a path of a road that is off.
const OFF: &str = "this middleware does not serve this road";
/// The words of `404` for a path of no road.
const UNKNOWN: &str = "no road of this middleware has this path";

/// Serve `tcp` of the client at `client`: the TCP peer, or the client that
/// an owner's balancer named in its PROXY header.
pub(crate) async fn tls(daemon: Arc<Daemon>, tcp: TcpStream, ticket: Ticket, client: IpAddr) {
    let from = Some(client);
    // A name that the owner publishes goes to its pair's node before any TLS
    // of the daemon's, each byte untouched.
    if let Some(ssh) = daemon.roads.ssh.clone().filter(|ssh| !ssh.published.is_empty())
        && let Some(routed) = ssh::published::peek(&ssh.published, &tcp).await
    {
        let _held = ticket;
        return ssh::published::carry(tcp, routed, ssh).await;
    }
    if let Some(ssh) = daemon.roads.ssh.clone().filter(|ssh| ssh.cleartext || ssh.sshd.is_some()) {
        // One bound for the first byte and for the start of SSH after it.
        let deadline = tokio::time::Instant::now() + HANDSHAKE;
        match ssh::cleartext::first_byte(&tcp, HANDSHAKE).await {
            Some(first) if ssh::cleartext::is_tls(first) => {}
            Some(_) => {
                // An SSH client's version line goes to the owner's sshd; a
                // start that is no SSH goes on as before.
                if let Some(sshd) = ssh.sshd
                    && ssh::sshd::opens(&tcp, deadline).await
                {
                    let _held = ticket;
                    // Boxed: a session's future stays off the caller's.
                    return Box::pin(ssh::sshd::serve(tcp, sshd, ssh)).await;
                }
                if ssh.cleartext {
                    return cleartext(daemon, ssh, Held::new(tcp, ticket), from).await;
                }
            }
            // Nothing came, or the client went: no TLS to wait for either.
            None => return,
        }
    }
    let Ok(Ok(tls)) = tokio::time::timeout(HANDSHAKE, daemon.acceptor.accept(tcp)).await else { return };
    let sni = tls.get_ref().1.server_name().map(str::to_string);
    // The exporter of this handshake, which a cover's credential binds.
    let exporter =
        tls.get_ref().1.export_keying_material([0u8; 32], wire::EXPORTER_LABEL, Some(wire::EXPORTER_CONTEXT));
    let at = At { sni, from, exporter: exporter.ok(), local: false };
    // HTTP/2, where the client chose it by ALPN: each stream is a request
    // of its own to the router below.
    let h2 = tls.get_ref().1.alpn_protocol() == Some(pod_relay_core::http2::ALPN);
    let stream = Held::new(tls, ticket);
    if h2 {
        return crate::http2::serve(daemon, stream, at).await;
    }
    requests(daemon, stream, at).await
}

/// Serve the requests of `stream`, which came as `at` says, until it ends.
/// A connection of the challenge of TLS-ALPN-01 ends with no request.
pub(crate) async fn requests<S>(daemon: Arc<Daemon>, mut stream: S, at: At)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let Some((mut head, pending)) = head_of(&mut stream).await else { return };
    ssh::request::origin_form(&mut head);
    // A connection that the HTTP road kept brings its next request back here.
    let mut next = Some((stream, head, pending));
    while let Some((stream, head, pending)) = next {
        next = request(&daemon, stream, head, pending, &at).await;
    }
}

/// Serve one connection of the owner's control socket: each road with no
/// cover, as the documents and the probes go there under one.
#[cfg(unix)]
pub(crate) async fn local(daemon: Arc<Daemon>, stream: tokio::net::UnixStream) {
    requests(daemon, stream, At { sni: None, from: None, exporter: None, local: true }).await
}

/// Where a request came: the name that its TLS asked for, its client, the
/// exporter of its TLS, and whether it came on the owner's control socket.
#[derive(Clone)]
pub(crate) struct At {
    pub(crate) sni: Option<String>,
    pub(crate) from: Option<IpAddr>,
    pub(crate) exporter: Option<[u8; 32]>,
    pub(crate) local: bool,
}

/// Serve one request `head` of the TLS listener by its road: the next
/// request, where the ssh road kept the connection and one came on it. A
/// cover decides first, on the public listener ([`covered`]).
async fn request<S>(daemon: &Arc<Daemon>, mut stream: S, head: Request, pending: Vec<u8>, at: &At) -> Option<Kept<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let (sni, from) = (&at.sni, at.from);
    if !at.local
        && let Some(ssh) = daemon.roads.ssh.as_ref()
        && let Some(cover) = ssh.cover.clone()
    {
        match covered::gate(ssh, &cover, &head, at.exporter, sni.as_deref()) {
            Gate::Pass => {}
            Gate::Answer(reply) => {
                answer(stream, &reply).await;
                return None;
            }
            Gate::Delegate => {
                if !covered::delegate(&mut stream, &head, pending, ssh, &cover, at.exporter, sni.as_deref()).await {
                    return None;
                }
                // The upgrade that the credential is for, on this connection.
                let (mut next, after) = head_of(&mut stream).await?;
                ssh::request::origin_form(&mut next);
                return Some((stream, next, after));
            }
        }
    }
    let road = route::road(&head.target);
    if let Some(reply) = kept_probe(daemon, road, &head) {
        return keep(stream, &reply, pending).await;
    }
    match road {
        Road::Health => answer(stream, &health::answer(&daemon.health())).await,
        Road::Derp => {
            let Some(derp) = daemon.roads.derp.clone() else { return off(stream).await };
            if is_session(&head) && daemon.budget.over_ceiling() {
                over(daemon, stream, &head).await;
                return None;
            }
            derp.request(stream, &head, pending).await;
        }
        Road::Iroh => {
            let Some(relay) = daemon.roads.iroh.clone() else { return off(stream).await };
            if daemon.budget.over_ceiling() {
                over(daemon, stream, &head).await;
                return None;
            }
            if let Outcome::Failed(why) = relay.serve(stream, &head, pending).await {
                daemon.events.event(Event::info(event::IROH, why));
            }
        }
        Road::Ssh => {
            let Some(ssh) = daemon.roads.ssh.clone() else { return off(stream).await };
            if pod_ws::server::asks_upgrade(&head) && daemon.budget.over_ceiling() {
                over(daemon, stream, &head).await;
                return None;
            }
            return ssh::request::serve(stream, head, pending, ssh, sni.clone(), from).await;
        }
        Road::IrohPing if daemon.roads.iroh.is_some() => answer(stream, &ping()).await,
        Road::IrohPing => return off(stream).await,
        Road::Docs => answer(stream, &crate::docs::answer(&daemon.roads, &head)).await,
        Road::Relays => match crate::docs::relays(&daemon.roads, &head) {
            Some(reply) => answer(stream, &reply).await,
            // The ssh relay's shape is the ssh road's.
            None => match daemon.roads.ssh.clone() {
                Some(ssh) => return ssh::request::serve(stream, head, pending, ssh, sni.clone(), from).await,
                None => return off(stream).await,
            },
        },
        Road::DerpMap => answer(stream, &crate::docs::derp_map(&daemon.roads, &head)).await,
        Road::Unknown => answer(stream, &refusal(404, UNKNOWN, &[])).await,
    }
    None
}

/// The answer of a probe that keeps its connection, where its road is on:
/// DERP's two probes and `/generate_204`, iroh's `/ping`.
fn kept_probe(daemon: &Daemon, road: Road, head: &Request) -> Option<Vec<u8>> {
    if !kept(head) {
        return None;
    }
    let answer = match road {
        Road::Derp if daemon.roads.derp.is_some() => match pod_derp::server::http::asked(head) {
            Asked::Answer(bytes) => bytes,
            _ => return None,
        },
        Road::IrohPing if daemon.roads.iroh.is_some() => ping(),
        _ => return None,
    };
    Some(routes::kept_answer(&answer))
}

/// Whether the connection of `head` stays after its answer: a probe of
/// HTTP/1.1 with no body, which asks no close.
pub(crate) fn kept(head: &Request) -> bool {
    let body = head.header("content-length").is_some_and(|n| n.trim() != "0") || head.has("transfer-encoding");
    routes::keeps_probe(path(head), &head.method, head.minor, head.header("connection"), body)
}

/// Write `reply` and keep the connection: its next request, read after the
/// bytes of `pending` within [`routes::KEPT_PROBE_IDLE_MS`], for the router.
pub(crate) async fn keep<S>(mut stream: S, reply: &[u8], pending: Vec<u8>) -> Option<Kept<S>>
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if stream.write_all(reply).await.is_err() || stream.flush().await.is_err() {
        return None;
    }
    let idle = Duration::from_millis(routes::KEPT_PROBE_IDLE_MS);
    let Ok(Ok((mut next, after))) = tokio::time::timeout(idle, read_request(&mut stream, pending)).await else {
        let _ = stream.shutdown().await;
        return None;
    };
    ssh::request::origin_form(&mut next);
    Some((stream, next, after))
}

/// The `404` of a path of a road that is off.
async fn off<S: AsyncWrite + Unpin, T>(stream: S) -> Option<T> {
    answer(stream, &refusal(404, OFF, &[])).await;
    None
}

/// One request of the cleartext road: `/health` as over TLS, a new
/// session over the memory ceiling refused, each other request the ssh
/// road's ([`ssh::cleartext`]).
async fn cleartext(daemon: Arc<Daemon>, ssh: Arc<ssh::Ssh>, mut stream: Held<TcpStream>, from: Option<IpAddr>) {
    let Some((mut head, pending)) = head_of(&mut stream).await else { return };
    ssh::request::origin_form(&mut head);
    // A cover answers first, on this road too: no exporter is here, so each
    // road gets the site's 404.
    if let Some(cover) = &ssh.cover {
        return answer(stream, &covered::cleartext(cover, &head)).await;
    }
    if head.method == "GET" && route::road(&head.target) == Road::Health {
        ssh.event("cleartext GET /health");
        return answer(stream, &health::answer(&daemon.health())).await;
    }
    if pod_ws::server::asks_upgrade(&head) && daemon.budget.over_ceiling() {
        return over(&daemon, stream, &head).await;
    }
    ssh::cleartext::serve(stream, head, pending, ssh, from).await;
}

/// The head of the first request of `stream` within [`HEAD`], and the bytes
/// read past it; none for a client that left or took too long. A head that
/// is no request of HTTP/1 hears its status (`400`, `431` or `505`) with
/// why, as podssh's role answers it.
async fn head_of<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S) -> Option<(Request, Vec<u8>)> {
    match tokio::time::timeout(HEAD, read_request(&mut *stream, Vec::new())).await {
        Ok(Ok(read)) => Some(read),
        Ok(Err(e)) => {
            if let Some(status) = e.status() {
                answer(stream, &refusal(status, &e.to_string(), &[])).await;
            }
            None
        }
        Err(_) => None,
    }
}

/// Write `bytes`, then end the connection.
pub(crate) async fn answer<S: AsyncWrite + Unpin>(mut stream: S, bytes: &[u8]) {
    let _ = stream.write_all(bytes).await;
    let _ = stream.shutdown().await;
}

/// A request of DERP that opens a session, not a probe.
fn is_session(head: &Request) -> bool {
    head.target.split('?').next() == Some(pod_relay_core::contract::ts::path::DERP)
}

/// Refuse a new session over the memory ceiling: a WebSocket gets its 101
/// and the close [`OVER_CODE`], which each client of a relay reads as "try
/// later"; derper's raw form and another request get `503`.
async fn over<S>(daemon: &Daemon, mut stream: S, head: &Request)
where
    S: AsyncRead + AsyncWrite + Unpin + Send,
{
    daemon.budget.count_over();
    daemon
        .events
        .event(Event::warn(event::MEMORY, format!("a new session at {} was refused: {OVER_REASON}", path(head))));
    let Ok(key) = pod_ws::server::check_upgrade(head) else {
        return answer(stream, &refusal(503, OVER_REASON, &[("Retry-After", "30")])).await;
    };
    // A client that offered subprotocols checks that the 101 names one.
    let offered = head.header("sec-websocket-protocol").and_then(|list| list.split(',').next()).map(str::trim);
    let offered = offered.filter(|p| pod_ws::server::is_protocol_name(p));
    if stream.write_all(&pod_ws::server::switching_to(&key, offered)).await.is_err() {
        return;
    }
    let session = pod_ws::server::session(stream, Vec::new(), None);
    let _ = session.send_close(OVER_CODE, OVER_REASON).await;
}

/// The path of a request, with no query: a query can hold a token.
fn path(head: &Request) -> &str {
    head.target.split('?').next().unwrap_or_default()
}
