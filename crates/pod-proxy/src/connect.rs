//! The tunnel through an HTTP proxy: `CONNECT name:port`, with the user and
//! the password of the proxy URL as Basic, and the head of the answer read
//! to its end and no further. A `407` with a Digest challenge gets the
//! Digest answer on a new connection. A refusal keeps the proxy's reason
//! phrase and the first line of its body.

use std::time::Duration;

use base64::Engine as _;
use pod_core::Stage;
use pod_core::entropy::OsEntropy;
use pod_core::text::one_line;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

use crate::child::or_exited;
use crate::error::DialError;
use crate::host::authority;
use crate::proxy::Proxy;
use crate::proxy_auth::Sent;
use crate::race::Leg;
use crate::stream::{Stream, open_proxy};

/// The longest CONNECT response head that is read before giving up.
pub const MAX_PROXY_RESPONSE: usize = 16 * 1024;

/// The most bytes of the body of a refusal that are read for its first line.
const MAX_REASON_BODY: usize = 512;

/// The words of the consumer in a CONNECT and in its refusal.
#[derive(Clone, Copy)]
pub struct Ask<'a> {
    /// The program, in the words of a 407.
    pub app: &'a str,
    /// The `User-Agent` of the request; none is sent with `None`.
    pub user_agent: Option<&'a str>,
}

/// How one CONNECT ended, short of an error.
enum Answer {
    /// 2xx: the tunnel is open.
    Open,
    /// A 407 with a Digest challenge that the credentials can answer.
    Digest(crate::digest::Challenge),
}

/// The CONNECT of `host:port` on `stream`, a connection to `proxy` that
/// the caller holds (a hop of a chain, PodUtils/podnet#652), with the Basic
/// credentials of `proxy`, within `within`. A proxy that asks for Digest is
/// a refusal that says so: its answer goes on a new connection, which only
/// the caller of the hop can open.
pub async fn handshake<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    ask: Ask<'_>,
    proxy: &Proxy,
    host: &str,
    port: u16,
    within: Duration,
) -> Result<(), DialError> {
    let target = authority(host, port);
    let basic = proxy.credentials().map(|(user, password)| {
        let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}").as_bytes());
        format!("Basic {encoded}")
    });
    let bound = (tokio::time::Instant::now() + within, within);
    match exchange(stream, bound, ask, proxy, &target, basic.as_deref(), Sent::Basic).await? {
        Answer::Open => Ok(()),
        Answer::Digest(_) => Err(DialError::ProxyRefused {
            proxy: proxy.to_string(),
            target,
            status: 407,
            reason: "the proxy asks for Digest, which needs a new connection: a hop answers Basic only".into(),
        }),
    }
}

/// Connect to the proxy and ask it for a tunnel to `host:port`.
pub(crate) async fn connect_via(
    leg: Leg<'_>,
    ask: Ask<'_>,
    proxy: &Proxy,
    host: &str,
    port: u16,
) -> Result<Stream, DialError> {
    let target = authority(host, port);
    let basic = proxy.credentials().map(|(user, password)| {
        let encoded = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}").as_bytes());
        format!("Basic {encoded}")
    });
    let mut stream = open_proxy(leg, proxy).await?;
    let challenge =
        match exchange(&mut stream, (leg.deadline, leg.budget), ask, proxy, &target, basic.as_deref(), Sent::Basic)
            .await
        {
            Ok(Answer::Open) => return Ok(stream),
            Ok(Answer::Digest(challenge)) => challenge,
            Err(e) => return Err(or_exited(&mut stream, proxy, leg.deadline, e).await),
        };
    // A Digest proxy: the answer to its challenge goes on a new connection.
    // A challenge comes only after Basic, which only credentials send.
    let (user, password) = proxy.credentials().unwrap_or_default();
    let nonce = crate::digest::cnonce(&mut OsEntropy).map_err(|e| DialError::ProxyProtocol {
        proxy: proxy.to_string(),
        detail: format!("the Digest answer needs a client nonce: {e}"),
    })?;
    let answer = crate::digest::authorization(&challenge, user, password, "CONNECT", &target, &nonce, 1);
    let mut stream = open_proxy(leg, proxy).await?;
    match exchange(&mut stream, (leg.deadline, leg.budget), ask, proxy, &target, Some(&answer), Sent::Digest).await {
        Err(e) => Err(or_exited(&mut stream, proxy, leg.deadline, e).await),
        Ok(Answer::Open) => Ok(stream),
        // A Digest answer gets no challenge back; a 407 is a refusal.
        Ok(Answer::Digest(_)) => Err(DialError::ProxyRefused {
            proxy: proxy.to_string(),
            target,
            status: 407,
            reason: "the proxy refused the Digest answer".into(),
        }),
    }
}

/// One CONNECT with `authorization`, the value of `Proxy-Authorization`,
/// which is `sent`. A 407 with a Digest challenge, after Basic with the
/// credentials of the URL, gives the challenge.
#[allow(clippy::too_many_arguments)]
async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    stream: &mut S,
    (deadline, budget): (tokio::time::Instant, Duration),
    ask: Ask<'_>,
    proxy: &Proxy,
    target: &str,
    authorization: Option<&str>,
    sent: Sent,
) -> Result<Answer, DialError> {
    let proxy_name = proxy.to_string();
    let mut request = format!("CONNECT {target} HTTP/1.1\r\nHost: {target}\r\nProxy-Connection: keep-alive\r\n");
    if let Some(agent) = ask.user_agent {
        request.push_str(&format!("User-Agent: {agent}\r\n"));
    }
    if let Some(value) = authorization {
        request.push_str(&format!("Proxy-Authorization: {value}\r\n"));
    }
    request.push_str("\r\n");

    let exchange = async {
        stream.write_all(request.as_bytes()).await?;
        stream.flush().await?;
        crate::http::read_head_exact(stream, MAX_PROXY_RESPONSE).await
    };
    let head = tokio::time::timeout_at(deadline, exchange)
        .await
        .map_err(|_| DialError::Timeout {
            step: format!("the CONNECT exchange with {proxy_name}"),
            after: budget,
            stage: Stage::Proxy,
        })?
        .map_err(|e| DialError::ProxyProtocol { proxy: proxy_name.clone(), detail: e.to_string() })?;

    let (status, reason) = crate::http::parse_status_line(&head)
        .map_err(|detail| DialError::ProxyProtocol { proxy: proxy_name.clone(), detail })?;
    if (200..300).contains(&status) {
        return Ok(Answer::Open);
    }
    let reason = if status == 407 {
        let sent = if authorization.is_none() { Sent::Nothing } else { sent };
        if sent == Sent::Basic
            && let Some(challenge) = crate::digest::challenge_in(&head)
        {
            return Ok(Answer::Digest(challenge));
        }
        // A 407 says why with the schemes that the proxy takes.
        crate::proxy_auth::explain(&reason, &head, sent, ask.app)
    } else {
        // The proxy's own words, as "not on the egress allowlist", are
        // often in its body.
        let body = tokio::time::timeout_at(deadline, first_line_of_body(stream, &head)).await.unwrap_or_default();
        let mut parts: Vec<String> = Vec::new();
        for part in [reason, body] {
            if !part.is_empty() && !parts.contains(&part) {
                parts.push(part);
            }
        }
        parts.join(": ")
    };
    Err(DialError::ProxyRefused { proxy: proxy_name, target: target.to_string(), status, reason })
}

/// The time for a body that the head announces, from the head on.
const ANNOUNCED_BODY: Duration = Duration::from_secs(2);

/// The time for a body with no length: only bytes that came with the head, or
/// close behind it. The status decides the refusal, and a proxy that keeps
/// its connection open may send no body at all (PodUtils/podnet@T-975).
const LOOK_FOR_BODY: Duration = Duration::from_millis(20);

/// The first line of the body of a refusal, made safe to print: at most
/// [`MAX_REASON_BODY`] bytes, by its `Content-Length` or its first chunk when
/// it has one. The read ends at the first line that is whole.
async fn first_line_of_body<S: AsyncRead + Unpin>(stream: &mut S, head: &str) -> String {
    let header = |wanted: &str| {
        head.split("\r\n").skip(1).find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim().eq_ignore_ascii_case(wanted).then(|| value.trim())
        })
    };
    let chunked = header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let length = header("content-length").and_then(|v| v.parse::<usize>().ok()).filter(|_| !chunked);
    let want = length.unwrap_or(MAX_REASON_BODY).min(MAX_REASON_BODY);
    let within = if chunked || length.is_some() { ANNOUNCED_BODY } else { LOOK_FOR_BODY };
    let mut body = Vec::new();
    let read = async {
        let mut piece = [0u8; MAX_REASON_BODY];
        while body.len() < want && line_of(&body, chunked, false).is_none() {
            match stream.read(&mut piece).await {
                Ok(n) if n > 0 => body.extend_from_slice(&piece[..n]),
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(within, read).await;
    body.truncate(want);
    line_of(&body, chunked, true).unwrap_or_default()
}

/// The first line of `body` with words, safe to print; a line with no end
/// only when `cut` allows it. Of a chunked body, the first chunk alone, which
/// ends its last line.
fn line_of(body: &[u8], chunked: bool, cut: bool) -> Option<String> {
    let (text, whole) = if chunked { first_chunk(body)? } else { (body, false) };
    let lines = match cut || whole {
        true => text,
        false => &text[..text.iter().rposition(|&b| b == b'\n')?],
    };
    String::from_utf8_lossy(lines).lines().map(one_line).find(|line| !line.is_empty())
}

/// What is there of the data of the first chunk, and whether it is all.
fn first_chunk(raw: &[u8]) -> Option<(&[u8], bool)> {
    let end = raw.windows(2).position(|w| w == b"\r\n")?;
    let size = std::str::from_utf8(&raw[..end]).ok()?.split(';').next()?.trim();
    let size = usize::from_str_radix(size, 16).ok()?;
    let data = &raw[end + 2..];
    Some((&data[..data.len().min(size)], data.len() >= size))
}

#[cfg(test)]
#[path = "connect_tests.rs"]
mod tests;
