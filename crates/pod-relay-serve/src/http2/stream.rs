//! One stream of HTTP/2, as one request of HTTP/1.1 to the daemon's router
//! on a pipe in memory, which no socket carries. An extended CONNECT with
//! `:protocol websocket` becomes the upgrade of its path, with the client's
//! fields, its token's among them, and a key of this end's, as RFC 8441
//! sends none (section 5); its 101 becomes a 200, and the frames of RFC
//! 6455 then cross the stream and the pipe as they come, each way waiting
//! for its reader. A refusal of the upgrade, and the answer of a document
//! or of the mint, goes back with its status, its fields but those of one
//! hop, and its body.

use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use h2::server::SendResponse;
use h2::{Reason, RecvStream};
use http::HeaderMap;
use pod_relay_core::contract::ssh::SESSION_HEADER;
use pod_relay_core::http2::{self as core, ANSWER, ANSWER_WAIT_MS, Asked, BODY, END_WAIT_MS, HEAD, HOP};
use pod_relay_core::ssh::asked::taken::HEADER;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

use crate::Daemon;
use crate::conn::At;

/// The pipe's buffer each way.
const PIPE: usize = 64 * 1024;

/// The reset that refuses an extended CONNECT of a client that sent a key.
const REFUSAL: Reason = Reason::CANCEL;

/// Serve the stream of `request`, which came as `at` says.
pub(super) async fn serve(
    request: http::Request<RecvStream>,
    mut respond: SendResponse<Bytes>,
    daemon: Arc<Daemon>,
    at: At,
) {
    let protocol = request.extensions().get::<h2::ext::Protocol>().map(|p| p.as_str().to_string());
    match core::asked(request.method().as_str(), protocol.as_deref(), request.uri().path()) {
        Asked::WebSocket => websocket(request, respond, daemon, at).await,
        Asked::Refused(status, words) => refuse(&mut respond, status, words),
        Asked::Whole => whole(request, respond, daemon, at).await,
        Asked::OnePost => super::one::serve(request, respond, daemon, at).await,
        // Asked for again over HTTP/1.1, which a client of HTTP/2 does at once.
        Asked::Http1 => respond.send_reset(Reason::HTTP_1_1_REQUIRED),
    }
}

/// An answer of this end's own: `status`, and `words` as a body of text.
pub(super) fn refuse(respond: &mut SendResponse<Bytes>, status: u16, words: &str) {
    let head = http::Response::builder()
        .status(status)
        .header(http::header::CONTENT_TYPE, "text/plain; charset=utf-8")
        // The role's mark: its own answer, no proxy's page.
        .header(pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER);
    let Ok(head) = head.body(()) else { return respond.send_reset(Reason::INTERNAL_ERROR) };
    if let Ok(mut send) = respond.send_response(head, false) {
        let _ = send.send_data(Bytes::from(format!("{words}\n")), true);
    }
}

/// The client's fields of `headers` whose values are text.
pub(super) fn sent(headers: &HeaderMap) -> impl Iterator<Item = (&str, &str)> {
    headers.iter().filter_map(|(name, value)| Some((name.as_str(), value.to_str().ok()?)))
}

/// The `:authority` and the `:path` with its query of `parts`.
pub(super) fn named(parts: &http::request::Parts) -> (Option<String>, Option<String>) {
    let authority = parts.uri.authority().map(|a| a.to_string());
    (authority, parts.uri.path_and_query().map(|p| p.as_str().to_string()))
}

/// `request` to the daemon's router, served in a task of its own as a
/// connection of the listener is: the pipe's other end, once the request
/// went in.
pub(super) async fn route(request: Vec<u8>, daemon: Arc<Daemon>, at: At) -> Option<DuplexStream> {
    let (inner, mut outer) = tokio::io::duplex(PIPE);
    tokio::spawn(crate::conn::requests(daemon, inner, at));
    outer.write_all(&request).await.ok()?;
    Some(outer)
}

/// The head of the router's answer on `pipe`: its status, the bytes read,
/// and where the head ends in them.
pub(super) async fn read_head(pipe: &mut DuplexStream) -> Option<(u16, Vec<u8>, usize)> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 4096];
    let read = async {
        loop {
            if let Some(end) = core::head_end(&buf) {
                return Some(end);
            }
            if buf.len() > HEAD {
                return None;
            }
            let n = pipe.read(&mut chunk).await.ok()?;
            if n == 0 {
                return None;
            }
            buf.extend_from_slice(&chunk[..n]);
        }
    };
    let end = tokio::time::timeout(Duration::from_millis(ANSWER_WAIT_MS), read).await.ok()??;
    let (status, _) = pod_core::http1::parse_status_line(&String::from_utf8_lossy(&buf[..end])).ok()?;
    Some((status, buf, end))
}

/// The extended CONNECT of `request`: the upgrade at the router, and then
/// the session's bytes both ways.
async fn websocket(request: http::Request<RecvStream>, mut respond: SendResponse<Bytes>, daemon: Arc<Daemon>, at: At) {
    let (parts, body) = request.into_parts();
    let header = parts.headers.get("sec-websocket-key").and_then(|k| k.to_str().ok());
    let accept = core::client_key(header).map(pod_ws::handshake::accept_key);
    let keyed = accept.is_some();
    let Ok(key) = pod_ws::handshake::generate_key() else {
        return refused(&mut respond, keyed, 500, "relay: no entropy for the upgrade's key");
    };
    let (authority, target) = named(&parts);
    let head = match core::upgrade_head(authority.as_deref(), target.as_deref(), &key, sent(&parts.headers)) {
        Ok(head) => head,
        Err((status, why)) => return refused(&mut respond, keyed, status, why),
    };
    let Some(mut pipe) = route(head.into_bytes(), daemon, at).await else {
        return refused(&mut respond, keyed, 502, "relay: the upgrade reached no route");
    };
    let Some((status, buf, end)) = read_head(&mut pipe).await else {
        return refused(&mut respond, keyed, 502, "relay: no answer to the upgrade");
    };
    if status != 101 {
        if keyed {
            return respond.send_reset(REFUSAL);
        }
        return answer(&mut pipe, buf, respond).await;
    }
    let Ok(opened) = opened(accept.as_deref(), &buf[..end]) else { return };
    let Ok(send) = respond.send_response(opened, false) else { return };
    let mut stream = pod_ws::h2_road::duplex(send, body);
    // The router's first frames may have come with its 101.
    if end < buf.len() && stream.write_all(&buf[end..]).await.is_err() {
        return;
    }
    if !carried(stream, pipe).await {
        // undici before 8.12.0 keeps its side open after the daemon's
        // END_STREAM, and says no close until the stream ends; a reset with
        // no error ends it, once the last frames had their time.
        respond.send_reset(Reason::NO_ERROR);
    }
}

/// A refusal of an extended CONNECT: `status` and `words`, or a reset before
/// any header where the client sent `Sec-WebSocket-Key`. undici before
/// 8.12.0 (Node 26.7) drops a status other than 200 there and settles
/// nothing after it, so its socket waits until its own timeout; a reset
/// fails its opening at once. A client of RFC 8441 sends no key, and keeps
/// the status and the words.
fn refused(respond: &mut SendResponse<Bytes>, keyed: bool, status: u16, words: &str) {
    if keyed {
        return respond.send_reset(REFUSAL);
    }
    refuse(respond, status, words)
}

/// The session's bytes both ways until the router's side ends; then the
/// stream's END_STREAM, and the client's end within
/// [`END_WAIT_MS`]: `true` where the client ended its side, as RFC 8441's
/// ending of a stream asks.
async fn carried(stream: pod_ws::h2_road::Stream, pipe: DuplexStream) -> bool {
    let (mut from_client, mut to_client) = tokio::io::split(stream);
    let (mut from_router, mut to_router) = tokio::io::split(pipe);
    let mut up = tokio::spawn(async move {
        let _ = tokio::io::copy(&mut from_client, &mut to_router).await;
        let _ = to_router.shutdown().await;
    });
    let down = async {
        let mut reader = tokio::io::BufReader::with_capacity(PIPE, &mut from_router);
        let _ = tokio::io::copy_buf(&mut reader, &mut to_client).await;
        let _ = to_client.shutdown().await;
    };
    tokio::pin!(down);
    tokio::select! {
        // The client ended first: the router's side ends after it.
        _ = &mut up => {
            (&mut down).await;
            return true;
        }
        () = &mut down => {}
    }
    let ended = tokio::time::timeout(Duration::from_millis(END_WAIT_MS), &mut up).await.is_ok();
    up.abort();
    ended
}

/// The value of the field `wanted` in the head of an answer.
fn field<'a>(head: &'a [u8], wanted: &str) -> Option<&'a str> {
    let mut lines = std::str::from_utf8(head).ok()?.split("\r\n").filter_map(|line| line.split_once(':'));
    lines.find(|(name, _)| name.eq_ignore_ascii_case(wanted)).map(|(_, value)| value.trim())
}

/// The 200 of an extended CONNECT that the router took, with `accept` where
/// the client sent a key, and what the `head` of the router's 101 says of the
/// session: the window of `?taken=frame`, and the byte cap.
fn opened(accept: Option<&str>, head: &[u8]) -> http::Result<http::Response<()>> {
    let mut answer = http::Response::builder().status(200);
    if let Some(accept) = accept {
        answer = answer.header("sec-websocket-accept", accept);
    }
    for name in [HEADER, SESSION_HEADER] {
        if let Some(value) = field(head, name) {
            answer = answer.header(name, value);
        }
    }
    answer.body(())
}

/// A request that is answered whole: a document's GET, or the mint's POST,
/// whose body comes whole first.
async fn whole(request: http::Request<RecvStream>, mut respond: SendResponse<Bytes>, daemon: Arc<Daemon>, at: At) {
    let (parts, mut body) = request.into_parts();
    let (Some(authority), target) = named(&parts) else {
        return refuse(&mut respond, 400, "a request names its :authority");
    };
    let Some(taken) = taken(&mut body).await else {
        // A net's client reads a code in each refusal.
        let nets = daemon.roads().ssh.as_ref().is_some_and(|ssh| ssh.nets.is_some());
        if nets && target.as_deref().is_some_and(pod_relay_core::ssh::routes::net_serves) {
            return written(&crate::ssh::nets::too_large(), respond).await;
        }
        return refuse(&mut respond, 413, "a body of 96 KiB at most, whole within 30 s");
    };
    let target = target.unwrap_or_default();
    let head = core::whole_head(parts.method.as_str(), &authority, &target, sent(&parts.headers), taken.len());
    let mut request = head.into_bytes();
    request.extend_from_slice(&taken);
    let Some(mut pipe) = route(request, daemon, at).await else {
        return refuse(&mut respond, 502, "relay: the request reached no route");
    };
    answer(&mut pipe, Vec::new(), respond).await
}

/// Give `reply`, an answer of HTTP/1.1 that this end wrote, on the stream.
async fn written(reply: &[u8], respond: SendResponse<Bytes>) {
    let (mut pipe, mut far) = tokio::io::duplex(reply.len().max(1));
    let _ = far.write_all(reply).await;
    drop(far);
    answer(&mut pipe, Vec::new(), respond).await
}

/// A request's body whole, [`BODY`] at most, within [`ANSWER_WAIT_MS`].
async fn taken(body: &mut RecvStream) -> Option<Vec<u8>> {
    let mut sent = Vec::new();
    let read = async {
        while let Some(chunk) = body.data().await {
            let chunk = chunk.ok()?;
            let _ = body.flow_control().release_capacity(chunk.len());
            sent.extend_from_slice(&chunk);
            if sent.len() > BODY {
                return None;
            }
        }
        Some(())
    };
    tokio::time::timeout(Duration::from_millis(ANSWER_WAIT_MS), read).await.ok()??;
    Some(sent)
}

/// The router's answer on `pipe`, `buffered` its first bytes, given back on
/// the stream whole.
pub(super) async fn answer(pipe: &mut DuplexStream, buffered: Vec<u8>, mut respond: SendResponse<Bytes>) {
    let wait = Duration::from_millis(ANSWER_WAIT_MS);
    let read = tokio::time::timeout(wait, pod_proxy::http::read_response(pipe, buffered, ANSWER)).await;
    let Ok(Ok(answer)) = read else { return refuse(&mut respond, 502, "relay: its answer did not come whole") };
    let mut head = http::Response::builder().status(answer.status);
    for (name, value) in &answer.headers {
        if HOP.contains(&name.as_str()) || name == "content-length" {
            continue;
        }
        head = head.header(name.as_str(), value.as_str());
    }
    let Ok(head) = head.body(()) else { return respond.send_reset(Reason::INTERNAL_ERROR) };
    let body = Bytes::from(answer.body);
    let Ok(mut send) = respond.send_response(head, body.is_empty()) else { return };
    if !body.is_empty() {
        let _ = send.send_data(body, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The head of the upgrade, as the router reads it: a request that RFC
    /// 6455 takes, with the path, the name and the token of the CONNECT.
    #[test]
    fn the_upgrade_of_a_connect_is_one_that_the_router_takes() {
        let request = http::Request::builder()
            .method(http::Method::CONNECT)
            .uri("https://relay.example:443/connect/github.com/22?dial=lazy")
            .header("x-relay-token", "t0ken")
            .header("sec-websocket-version", "13")
            .header("te", "trailers")
            .body(())
            .unwrap();
        let (parts, ()) = request.into_parts();
        let (authority, target) = named(&parts);
        let key = pod_ws::handshake::generate_key().unwrap();
        let head = core::upgrade_head(authority.as_deref(), target.as_deref(), &key, sent(&parts.headers)).unwrap();
        let parsed = pod_core::http1::parse_request(head.as_bytes()).unwrap();
        assert_eq!((parsed.method.as_str(), parsed.target.as_str()), ("GET", "/connect/github.com/22?dial=lazy"));
        assert_eq!(parsed.header("host"), Some("relay.example:443"));
        assert_eq!(parsed.header("x-relay-token"), Some("t0ken"));
        assert!(parsed.header("te").is_none(), "{head}");
        let key = pod_ws::server::check_upgrade(&parsed).expect("an upgrade that RFC 6455 takes");
        assert_eq!(key.len(), 24);
    }

    /// A key of the client's gets its accept in the 200 (RFC 6455's
    /// example), for undici before 8.12.0; no key, no field.
    #[test]
    fn a_connect_with_a_key_gets_its_accept() {
        assert!(opened(None, b"").unwrap().headers().get("sec-websocket-accept").is_none());
        let accept = core::client_key(Some("dGhlIHNhbXBsZSBub25jZQ==")).map(pod_ws::handshake::accept_key);
        assert_eq!(accept.as_deref(), Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));
        let head = b"HTTP/1.1 101 Switching Protocols\r\nx-relay-taken: 5\r\nx-relay-session-bytes: 7\r\n\r\n";
        assert_eq!((field(head, HEADER), field(head, "Upgrade")), (Some("5"), None));
        let answer = opened(accept.as_deref(), head).unwrap();
        assert_eq!(answer.headers()["x-relay-session-bytes"], "7");
        assert_eq!(answer.headers()["x-relay-taken"], "5");
        assert_eq!(answer.status(), 200);
        assert_eq!(answer.headers()["sec-websocket-accept"], "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
