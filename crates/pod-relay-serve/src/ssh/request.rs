//! One request of a path of the ssh contract: the path form of a token
//! (`/t/<token>/...`), the brake's strike of a missing or wrong token and its
//! count of the mints, then the route of `pod_relay_core::ssh::routes`. The
//! caller read the head and took a target in the absolute form to its
//! origin form. A request that comes next on a connection that the HTTP road
//! kept goes back to the caller's router ([`Kept`]).

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::{self as http_request, Request, read_request};
use pod_relay_core::ssh::brake::{self, Braked, Who};
use pod_relay_core::ssh::routes::{self, Id, Served};
use pod_relay_core::ssh::target::{TOKEN_HEADER, path_token, token_of};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use super::mint::{BODY_MOST, mint};
use super::{Ssh, docs, forward, http_road, labels, layer, leg, mailbox, nets, probe, reverse, split_http};

/// How long a client has to send the body of its request.
const BODY_WAIT: Duration = Duration::from_secs(30);
/// The words of `501` for a road of the contract that this daemon does not
/// serve yet.
pub const NOT_YET: &str = "this middleware does not serve this road of the ssh contract yet";

/// The field with which a page of each origin can read an answer (CORS): the
/// answers of the mint and the documents hold no secret of a visitor, and no
/// road takes a cookie.
pub const PAGE_READS: (&str, &str) = ("Access-Control-Allow-Origin", "*");

/// A refusal of the role: [`http_request::refusal`] with the role's mark
/// ([`pod_ws::client::ANSWER_HEADER`]), so that a client tells the relay's
/// own answer from a proxy's page on the way (PodUtils/podssh#438). A page
/// can read it ([`PAGE_READS`]), with the wait of a `429`.
pub fn refusal(status: u16, words: &str, headers: &[(&str, &str)]) -> Vec<u8> {
    let mut all = headers.to_vec();
    all.push((pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER));
    all.push(PAGE_READS);
    if headers.iter().any(|(name, _)| *name == "Retry-After") {
        all.push(("Access-Control-Expose-Headers", "Retry-After"));
    }
    http_request::refusal(status, words, &all)
}

/// The next request on a connection that the HTTP road kept, for the
/// caller's router: the stream, the head of the request in its origin form,
/// and the bytes after the head.
pub type Kept<S> = (S, Request, Vec<u8>);

/// Read the head of the first request of `stream`, within [`crate::HEAD`],
/// and serve it as [`serve`] does, and each request after it that the HTTP
/// road kept the connection for: the connection of a listener with no other
/// road (plain TCP behind a proxy of the owner's, or a test).
pub async fn serve_connection<S>(mut stream: S, ssh: Arc<Ssh>, sni: Option<String>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let read = tokio::time::timeout(crate::HEAD, read_request(&mut stream, Vec::new())).await;
    let Ok(Ok((mut head, pending))) = read else { return };
    origin_form(&mut head);
    let mut next = Some((stream, head, pending));
    while let Some((stream, head, pending)) = next {
        next = serve(stream, head, pending, ssh.clone(), sni.clone(), from).await;
    }
}

/// A request-target in the absolute form (RFC 9112, section 3.2.2) in its
/// origin form, with the authority of the URI as the one `Host`.
pub fn origin_form(head: &mut Request) {
    let Some(origin) = pod_relay_core::ssh::target::origin_form(&head.target) else { return };
    head.target = origin.target;
    head.headers.retain(|(name, _)| !name.eq_ignore_ascii_case("host"));
    head.headers.push(("host".to_string(), origin.host));
}

/// Serve the request `head` of a path of the ssh contract on `stream`, of a
/// client at `from`, whose TLS asked for the name `sni`. The next request,
/// when the HTTP road kept the connection and one of another path came on
/// it: the caller routes it, as it can be of any road of the listener.
pub async fn serve<S>(
    mut stream: S,
    mut head: Request,
    pending: Vec<u8>,
    ssh: Arc<Ssh>,
    sni: Option<String>,
    from: Option<IpAddr>,
) -> Option<Kept<S>>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // The contract's path form of a token: the header wins.
    match path_token(&head.target) {
        Ok(Some(read)) => {
            head.target = read.target;
            if head.header(TOKEN_HEADER).is_none() {
                head.headers.push((TOKEN_HEADER.to_string(), read.token));
            }
        }
        Ok(None) => {}
        Err(why) => {
            answer(&mut stream, refusal(400, why, &[])).await;
            return None;
        }
    }
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    let braked = strike(&ssh, &head, &path, from).and_then(|()| match brake::braked(&head.method, &path) {
        true => ssh.brake.take(Who::of(from)),
        false => Ok(()),
    });
    if let Err(braked) = braked {
        slow_down(&mut stream, &head, pending, &path, braked, &ssh).await;
        return None;
    }
    match routes::classify(&head.method, &path, Served::default()).map(|route| route.id) {
        Some(Id::Mint) => mint(&mut stream, &head, pending, &ssh, sni.as_deref(), from).await,
        Some(Id::Connect) => forward::connect(stream, head, pending, ssh, from).await,
        Some(Id::Layer) => layer::connect(stream, head, pending, ssh, from).await,
        Some(Id::Reverse) => reverse::request(stream, head, pending, ssh, sni.as_deref(), from).await,
        Some(Id::Mailbox) => mailbox::request(stream, head, pending, ssh).await,
        Some(Id::Leg) => leg::request(&mut stream, &head, pending, &ssh, sni.as_deref()).await,
        Some(Id::Labels) => labels::request(&mut stream, &head, pending, &ssh, sni.as_deref(), from).await,
        Some(Id::Net) => nets::request(&mut stream, &head, pending, &ssh, sni.as_deref(), from).await,
        Some(Id::Relays) => {
            ssh.event_of(&Ssh::client(from), "relays.json");
            answer(&mut stream, docs::json(&docs::relays(&ssh, &head))).await
        }
        Some(Id::Trace) => {
            let reply = docs::trace(&ssh, &head).await;
            answer(&mut stream, reply).await
        }
        // The documents of the ssh relay, where no other road is on.
        Some(Id::Spec | Id::Llms) => {
            let roads = crate::Roads { ssh: Some(ssh.clone()), ..crate::Roads::default() };
            answer(&mut stream, crate::docs::answer(&roads, &head)).await
        }
        Some(Id::Probe) => probe::request(stream, head, pending).await,
        // The HTTP road keeps its connection for its next request, and gives
        // back a request of another path that came on it.
        Some(Id::HttpRoad) => return http_road::serve(stream, head, pending, ssh, from).await,
        Some(Id::SplitHttp) => return split_http::serve(stream, head, pending, ssh, from).await,
        Some(_) => answer(&mut stream, refusal(501, NOT_YET, &[])).await,
        None => answer(&mut stream, refusal(404, &format!("{path}: not found"), &[])).await,
    }
    None
}

/// Whether the upgrade or open of `head` at `path` may be checked: `Err`
/// once the address of `from` filled its minute; a token missing or wrong
/// counts a strike against that address. A good token that a later check
/// refuses (its policy, its road) is none.
pub(super) fn strike(ssh: &Ssh, head: &Request, path: &str, from: Option<IpAddr>) -> Result<(), Braked> {
    if !brake::needs_token(&head.method, path) {
        return Ok(());
    }
    let who = Who::of(from);
    ssh.brake.held(who)?;
    if !token_of(head.header(TOKEN_HEADER), &head.target).is_some_and(|t| ssh.token_ok(&t)) {
        ssh.brake.strike(who);
    }
    Ok(())
}

/// The brake's `429`, with the seconds to wait in `Retry-After`. The body
/// is read first, as for each answer.
pub(super) async fn slow_down<S>(
    stream: &mut S,
    head: &Request,
    pending: Vec<u8>,
    path: &str,
    braked: Braked,
    ssh: &Ssh,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let _ = body(stream, head, pending, BODY_MOST, path).await;
    let limit = ssh.brake.limit();
    // Once for each address that meets the brake; the address is not said.
    if braked.first {
        ssh.event(&format!("{path}: braked, an address past {limit} requests in a minute"));
    }
    let wait = braked.wait_s.to_string();
    let why = format!("{path}: {limit} requests of this address in a minute; ask again in {wait} s");
    answer(stream, refusal(429, &why, &[("Retry-After", wait.as_str())])).await;
}

/// The body of a request, `max` bytes at most; `Err` holds the refusal to
/// answer, empty for a client that went away.
pub async fn body<S>(
    stream: &mut S,
    head: &Request,
    mut pending: Vec<u8>,
    max: usize,
    path: &str,
) -> Result<Vec<u8>, Vec<u8>>
where
    S: AsyncRead + Unpin,
{
    let length: usize = head.header("content-length").and_then(|l| l.trim().parse().ok()).unwrap_or(0);
    if length > max {
        return Err(refusal(413, &format!("{path}: a body of {max} bytes at most"), &[]));
    }
    let mut chunk = [0u8; 1024];
    while pending.len() < length {
        match tokio::time::timeout(BODY_WAIT, stream.read(&mut chunk)).await {
            Ok(Ok(n)) if n > 0 => pending.extend_from_slice(&chunk[..n]),
            _ => return Err(Vec::new()),
        }
    }
    pending.truncate(length);
    Ok(pending)
}

/// The most bytes that `answer` reads after its reply.
const DRAIN_MOST: usize = 64 * 1024;
/// The longest wait of `answer` for the client to end its side.
const DRAIN_END: Duration = Duration::from_secs(1);

/// Write `reply`, end the write half, then read what the client still sends
/// until it ends or `DRAIN_MOST` bytes or `DRAIN_END` pass. A socket that
/// closes with unread data resets on BSD and macOS: the client then loses
/// the reply.
pub async fn answer<S: AsyncRead + AsyncWrite + Unpin>(stream: &mut S, reply: Vec<u8>) {
    let _ = stream.write_all(&reply).await;
    let _ = stream.shutdown().await;
    let mut chunk = [0u8; 4096];
    let mut left = DRAIN_MOST;
    let drain = async {
        while left > 0 {
            match stream.read(&mut chunk).await {
                Ok(n) if n > 0 => left = left.saturating_sub(n),
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(DRAIN_END, drain).await;
}
