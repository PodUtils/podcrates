//! The WebSocket upgrade over a stream of the caller: the request, the
//! answer's head, the check of its key, and the words of a refusal.

use std::time::Duration;

use pod_proxy::http;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use super::{ConnectError, UPGRADE_HEAD};
use crate::handshake;
use crate::headers::Extra;
use crate::taken::{self, Offer};

/// Send the upgrade request and read the answer. On `101`, returns the stream
/// and any bytes that arrived after the response head (the relay dials the
/// target first, so its first frame can share a segment with the headers). On
/// any other status, reads a little of the body for the error message.
pub async fn upgrade<S>(tls: S, host_header: &str, path: &str, token: &str) -> Result<(S, Vec<u8>), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    upgrade_carrying(tls, host_header, path, token, &Extra::default()).await
}

/// [`upgrade`] with the headers of the caller in `extra`, after the token.
/// A refusal keeps its status, and its words show no value of `extra`.
pub async fn upgrade_carrying<S>(
    tls: S,
    host_header: &str,
    path: &str,
    token: &str,
    extra: &Extra,
) -> Result<(S, Vec<u8>), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let key = handshake::generate_key().map_err(|e| ConnectError::Upgrade(e.to_string()))?;
    let request = handshake::build_request_with(host_header, path, token, &key, extra);
    upgrade_with(tls, &request, &key).await.map_err(|e| extra.masked(e))
}

/// [`upgrade_carrying`], which asks for the window of an upload where `path`
/// is of the forward road ([`crate::taken`]): with what was asked and
/// answered, for [`crate::RelaySession::with_taken`].
pub async fn upgrade_taking<S>(
    tls: S,
    host_header: &str,
    path: &str,
    token: &str,
    extra: &Extra,
) -> Result<(S, Vec<u8>, Offer), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let (path, offer) = taken::ask(path, token);
    let key = handshake::generate_key().map_err(|e| ConnectError::Upgrade(e.to_string()))?;
    let request = handshake::build_request_with(host_header, &path, token, &key, extra);
    let opened = opened(tls, &request, &key).await.map_err(|e| extra.masked(e))?;
    let offer = offer.answered(opened.taken.as_deref()).capped(opened.session.as_deref());
    Ok((opened.stream, opened.pending, offer))
}

/// [`upgrade`] with a request that the caller built with `key`, as another
/// road's upgrade needs. The `Location` of a redirect comes back as
/// the body of the refusal, without its query, which a login page may fill.
pub async fn upgrade_with<S>(tls: S, request: &[u8], key: &str) -> Result<(S, Vec<u8>), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    upgrade_answering(tls, request, key).await.map(|(tls, pending, _)| (tls, pending))
}

/// [`upgrade_with`], with the subprotocol that the answer names
/// (`Sec-WebSocket-Protocol`), if one: a caller that offered one checks it
/// (RFC 6455, section 4.1).
pub async fn upgrade_answering<S>(
    tls: S,
    request: &[u8],
    key: &str,
) -> Result<(S, Vec<u8>, Option<String>), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    opened(tls, request, key).await.map(|opened| (opened.stream, opened.pending, opened.protocol))
}

/// [`upgrade_answering`], with the first value of each header of `wanted` in the
/// `101`: a server says there how it serves the session.
pub(crate) async fn upgrade_hearing<S>(
    tls: S,
    request: &[u8],
    key: &str,
    wanted: &[&str],
) -> Result<(S, Vec<u8>, Option<String>, Vec<Option<String>>), ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let opened = opened(tls, request, key).await?;
    let heard = wanted.iter().map(|wanted| value(&opened.headers, wanted)).collect();
    Ok((opened.stream, opened.pending, opened.protocol, heard))
}

/// The first value of the header `wanted`.
fn value(headers: &[(String, String)], wanted: &str) -> Option<String> {
    let found = headers.iter().find(|(name, _)| name.eq_ignore_ascii_case(wanted));
    found.map(|(_, value)| value.trim().to_string())
}

/// An upgrade that the far end took.
struct Opened<S> {
    stream: S,
    /// The bytes after the head of the answer.
    pending: Vec<u8>,
    /// `Sec-WebSocket-Protocol`.
    protocol: Option<String>,
    /// The window of the relay ([`taken::HEADER`]).
    taken: Option<String>,
    /// The byte cap of the session ([`taken::SESSION_HEADER`]).
    session: Option<String>,
    /// Each header of the answer.
    headers: Vec<(String, String)>,
}

async fn opened<S>(mut tls: S, request: &[u8], key: &str) -> Result<Opened<S>, ConnectError>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let io = |e: std::io::Error| ConnectError::Upgrade(e.to_string());
    tls.write_all(request).await.map_err(io)?;
    tls.flush().await.map_err(io)?;

    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let head_end = loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break end + 4;
        }
        if buf.len() > UPGRADE_HEAD {
            return Err(ConnectError::Upgrade("no end of the response headers within 16 KiB".into()));
        }
        let n = tls.read(&mut chunk).await.map_err(io)?;
        if n == 0 {
            return Err(ConnectError::Upgrade("the relay closed the connection before answering the upgrade".into()));
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let (status, reason, headers) = http::parse_head(&head).map_err(ConnectError::Upgrade)?;
    if status == 101 {
        handshake::check_response(&head, key).map_err(|e| ConnectError::Upgrade(e.to_string()))?;
        let (protocol, session) = (value(&headers, "sec-websocket-protocol"), value(&headers, taken::SESSION_HEADER));
        let (taken, pending) = (value(&headers, taken::HEADER), buf.split_off(head_end));
        return Ok(Opened { stream: tls, pending, protocol, taken, session, headers });
    }
    // The relay role's mark: its own answer, no proxy's page.
    let marked = super::ANSWER_HEADER.to_ascii_lowercase();
    let relay = headers.iter().any(|(name, value)| *name == marked && value.trim() == super::ANSWER);
    let location = headers.iter().find(|(name, _)| name == "location").map(|(_, to)| to);
    if let Some(to) = location.filter(|_| (300..400).contains(&status)) {
        let to = to.split(['?', '#']).next().unwrap_or_default();
        let body = format!("a redirect to {}", pod_core::text::one_line(to));
        return Err(ConnectError::Refused { status, body, relay });
    }
    // Not upgraded: the body says why. A short, bounded read; on any trouble
    // the status line alone is reported.
    let body = tokio::time::timeout(Duration::from_secs(3), http::read_response(&mut tls, buf, 4096))
        .await
        .ok()
        .and_then(Result::ok)
        .map(|r| r.body_text(200))
        .filter(|b| !b.is_empty())
        .unwrap_or(reason);
    // The wait that a relay's brake asks for ([`ConnectError::retry_after`]).
    let wait = headers.iter().find(|(name, _)| name == "retry-after");
    let wait = wait.and_then(|(_, wait)| pod_core::clock::retry_after(wait, std::time::SystemTime::now()));
    let body = match wait {
        Some(wait) if status == 429 => super::refusal::with_wait(body, wait.as_secs()),
        _ => body,
    };
    Err(ConnectError::Refused { status, body, relay })
}
