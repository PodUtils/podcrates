//! Connecting to the relay: TCP through the caller's way out ([`Way`]), TLS
//! with the caller's context, and the WebSocket upgrade. Every step is
//! bounded, and every failure says which step failed and why.
//!
//! Verdicts from [`doctor`] are three-valued (`ok`, `FAIL`, `????`): a check
//! that could not run is never reported as passing.

use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_proxy::http;
use pod_proxy::{Cut, DialError, authority};
use pod_tls::Trust;
use tokio::io::AsyncReadExt;

use crate::error::{Verdict, WsError};
use crate::frame::{self, Frame};
use crate::handshake;
use crate::limits::Limits;
pub use crate::session::{RelaySession, RelayStream};
use crate::way::Way;

// The failure of a request of pod-proxy's client, as a ConnectError.
mod get;
pub use get::request_error;
// The WebSocket upgrade over a stream of the caller.
mod refusal;
pub use refusal::{ANSWER, ANSWER_HEADER, is_policy_refusal, markup, plain_words, relay_words};
mod upgrade;
pub use upgrade::{upgrade, upgrade_answering, upgrade_carrying, upgrade_with};

#[cfg(test)]
mod cut_tests;
#[cfg(test)]
mod ended_tests;
#[cfg(test)]
mod roots_tests;

/// Default bound on connecting: proxy exchange, TCP, TLS and the upgrade.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(20);

/// Default bound on waiting for the next frame. The relay sends a keepalive
/// every 25 s, so this only fires when the link is dead.
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(90);

/// How often a session pings the relay, and how many silent intervals in a
/// row mean the link is dead ([`crate::RelaySession::watch_liveness`]): 30 s
/// of nothing at all, while a healthy relay sends at least a keepalive every
/// 25 s (the relay answered every Ping, measured 2026-10-08).
pub const LIVENESS_EVERY: Duration = Duration::from_secs(10);
pub const LIVENESS_ALLOWED: u32 = 3;

/// Bound on one write to an open session.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(60);

/// The largest head of the relay's answer to the upgrade.
pub const UPGRADE_HEAD: usize = 16 * 1024;

/// What to connect to.
#[derive(Debug, Clone)]
pub struct Endpoint {
    pub host: String,
    pub port: u16,
    /// The relay's WebSocket path, e.g. `/connect/example.org/22`.
    pub path: String,
}

/// How to connect. (Named so it is not confused with `rustls::ClientConfig`.)
#[derive(Debug, Clone)]
pub struct WsClientConfig {
    pub endpoint: Endpoint,
    /// Trust anchors for the relay's certificate.
    pub trust: Trust,
    /// The name the certificate must carry. Required: there is no way to
    /// skip hostname verification.
    pub server_name: String,
    /// Bound on connecting (proxy, TCP, TLS, upgrade).
    pub timeout: Duration,
    /// Bound on waiting for each frame once connected (`None`: no bound).
    pub idle_timeout: Option<Duration>,
    /// The way out and the TLS context.
    pub way: Way,
    /// The largest frame and message that the session takes in.
    pub limits: Limits,
}

impl WsClientConfig {
    /// Refuses a path whose query string is anything but the relay's connect
    /// knobs: the token travels in a header, and a query string ends up in
    /// proxy and access logs. The path is not echoed, in case a token is what
    /// it carries.
    pub fn validate(&self) -> Result<(), String> {
        check_path(&self.endpoint.path, &self.server_name)
    }
}

/// The checks of [`WsClientConfig::validate`] on a path of the relay and the
/// name that its certificate must carry.
pub fn check_path(path: &str, server_name: &str) -> Result<(), String> {
    if let Some((_, query)) = path.split_once('?')
        && !relay_knobs_only(query)
    {
        return Err("the WebSocket path carries a query string other than the relay's connect \
             knobs; the token belongs in the X-Relay-Token header, and a query string \
             ends up in proxy access logs"
            .to_string());
    }
    if !path.starts_with('/') {
        return Err(format!("the WebSocket path must begin with '/': {path:?}"));
    }
    if path.contains(['\r', '\n', ' ']) {
        return Err("the WebSocket path contains whitespace".into());
    }
    if server_name.is_empty() {
        return Err("a server name is required: hostname verification has no bypass".into());
    }
    Ok(())
}

/// Whether `query` holds only the relay's documented connect knobs
/// (`family=4|6`, `dial=lazy`, `path=vpc|direct`, `precheck=<ms>`, and a
/// node's `replace=1`), none of which can carry a secret.
pub fn relay_knobs_only(query: &str) -> bool {
    !query.is_empty()
        && query.split('&').all(|pair| match pair.split_once('=') {
            Some(("family", v)) => v == "4" || v == "6",
            Some(("dial", v)) => v == "lazy",
            Some(("path", v)) => v == "vpc" || v == "direct",
            Some(("replace", v)) => v == "1",
            Some(("precheck", v)) => !v.is_empty() && v.len() <= 7 && v.bytes().all(|b| b.is_ascii_digit()),
            _ => false,
        })
}

/// Why [`connect`] failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectError {
    /// The configuration or the request is unusable.
    Config(String),
    /// The TLS configuration of the trust does not load: a roots file that
    /// cannot be read or holds no certificate, as `pod-tls` names it.
    Roots(pod_tls::Error),
    /// The TCP connection (direct or through the proxy) could not be opened.
    Dial(DialError),
    /// The TLS handshake failed: certificate, hostname or protocol, or the
    /// far end cut it, whose kind it keeps.
    Tls(pod_proxy::TlsFailure),
    /// A step did not finish in time.
    Timeout { step: &'static str, after: Duration },
    /// The relay, or a hop on the way, answered the upgrade with an HTTP
    /// status instead of `101`. `body` is the start of the explanation, e.g.
    /// `missing or wrong token` or `not in the ALLOW list`; `relay` where the
    /// answer carries the relay role's mark ([`ANSWER_HEADER`]), so that it
    /// is the relay's own and no proxy's.
    Refused { status: u16, body: String, relay: bool },
    /// The relay answered `101` but not a valid WebSocket upgrade.
    Upgrade(String),
    /// A plain HTTPS request (such as minting a token) failed after TLS.
    Http(String),
    /// A stream ended for good with no relay and no HTTP in the cause, for
    /// example a carrier's stream that cannot start again. It is final as
    /// `Refused { 404 | 410 }` is: a new try meets the same end. The words
    /// are the whole line.
    Ended(String),
}

impl std::fmt::Display for ConnectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConnectError::Config(why) => write!(f, "{why}"),
            ConnectError::Roots(e @ (pod_tls::Error::Bundle { .. } | pod_tls::Error::Config(_))) => write!(f, "{e}"),
            ConnectError::Roots(e) => write!(f, "TLS configuration: {e}"),
            ConnectError::Dial(e) => write!(f, "{e}"),
            ConnectError::Tls(why) => write!(f, "TLS with the relay failed: {why}"),
            ConnectError::Timeout { step, after } => {
                write!(f, "{step} timed out after {}s", after.as_secs())
            }
            // A page's markup is never said: its title, or the status alone.
            ConnectError::Refused { status, body, .. } => match plain_words(body) {
                Some(words) => write!(f, "the relay refused the session: HTTP {status}: {words}"),
                None => write!(f, "the relay refused the session: HTTP {status}"),
            },
            ConnectError::Upgrade(why) => write!(f, "the WebSocket upgrade failed: {why}"),
            ConnectError::Http(why) => write!(f, "the HTTPS request failed: {why}"),
            ConnectError::Ended(why) => write!(f, "{why}"),
        }
    }
}

impl std::error::Error for ConnectError {
    // A reader of the chain finds the dial (`pod_proxy::Cut::of_failure`).
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ConnectError::Dial(e) => Some(e),
            ConnectError::Roots(e) => Some(e),
            _ => None,
        }
    }
}

impl ConnectError {
    /// How the connection ended, where an error of I/O or a bound ended it:
    /// the dial's, the handshake's, or the bound of a step.
    pub fn cut(&self) -> Option<Cut> {
        match self {
            ConnectError::Dial(e) => e.cut(),
            ConnectError::Tls(failure) => failure.cut,
            ConnectError::Timeout { .. } => Some(Cut::TimedOut),
            _ => None,
        }
    }

    /// The stage and the class of the failure.
    pub fn stage_and_class(&self) -> (Stage, Class) {
        match self {
            ConnectError::Config(_) => (Stage::WebSocket, Class::Config),
            ConnectError::Roots(_) => (Stage::Tls, Class::Config),
            ConnectError::Dial(e) => e.stage_and_class(),
            ConnectError::Tls(failure) if failure.cut.is_some() => (Stage::Network, Class::Unavailable),
            ConnectError::Tls(_) => (Stage::Tls, Class::Refused),
            ConnectError::Timeout { step, .. } if step.contains("TLS") => (Stage::Tls, Class::Timeout),
            ConnectError::Timeout { .. } => (Stage::WebSocket, Class::Timeout),
            ConnectError::Refused { status: 401 | 403 | 407, .. } => (Stage::WebSocket, Class::Refused),
            ConnectError::Refused { status: 404 | 410, .. } => (Stage::WebSocket, Class::NotFound),
            ConnectError::Refused { status: 429 | 503, .. } => (Stage::WebSocket, Class::TempFail),
            ConnectError::Refused { .. } => (Stage::WebSocket, Class::Unavailable),
            ConnectError::Upgrade(_) => (Stage::WebSocket, Class::Protocol),
            ConnectError::Http(_) => (Stage::Connect, Class::Unavailable),
            // Out of reach for good: exit code 69, as the table of podssh
            // gives to `Refused { 404 | 410 }`.
            ConnectError::Ended(_) => (Stage::Session, Class::Unavailable),
        }
    }
}

impl From<ConnectError> for Failure {
    fn from(e: ConnectError) -> Failure {
        let (stage, class) = e.stage_and_class();
        Failure::caused(stage, class, e.to_string(), e)
    }
}

/// Connect, verify the relay's certificate and hostname, and upgrade.
///
/// The token goes into the `X-Relay-Token` header and nowhere else; it is not
/// stored, formatted or logged. The headers of the caller for the host
/// ([`Way::extra`]) go after it.
pub async fn connect(config: &WsClientConfig, token: &str) -> Result<RelaySession, ConnectError> {
    config.validate().map_err(ConnectError::Config)?;
    if token.contains(['\r', '\n']) {
        return Err(ConnectError::Config("the relay token contains a line break".into()));
    }
    let at = &config.endpoint;
    let way = &config.way;
    // Checked before anything connects.
    let extra = way.extra(&at.host)?;
    let (tls, peer) = way.open_tls(&at.host, at.port, &config.server_name, &config.trust, config.timeout, &[]).await?;
    let host_header = authority(&at.host, at.port);
    let upgraded = upgrade_carrying(tls, &host_header, &at.path, token, &extra);
    let (tls, pending) = tokio::time::timeout(config.timeout, upgraded)
        .await
        .map_err(|_| ConnectError::Timeout { step: "the WebSocket upgrade", after: config.timeout })??;
    Ok(RelaySession::over_tls(tls, peer, pending, config.idle_timeout, WRITE_TIMEOUT).with_limits(config.limits))
}

/// TCP through `way` and a verified TLS handshake.
pub async fn open_tls(
    way: &Way,
    host: &str,
    port: u16,
    server_name: &str,
    trust: &Trust,
    timeout: Duration,
) -> Result<RelayStream, ConnectError> {
    way.open_tls(host, port, server_name, trust, timeout, &[]).await.map(|(tls, _)| tls)
}

/// POST a JSON body over HTTPS and return the response, through the same
/// way out and the same verified path as [`connect`], with the headers of
/// the caller for the host. Used to mint relay tokens.
pub async fn https_post_json(
    way: &Way,
    host: &str,
    port: u16,
    path: &str,
    body: &[u8],
    trust: &Trust,
    timeout: Duration,
) -> Result<http::Response, ConnectError> {
    https_post_json_up_to(way, host, port, path, body, 64 * 1024, trust, timeout).await
}

/// [`https_post_json`] whose answer has a body of `max_body` bytes at most.
#[allow(clippy::too_many_arguments)]
pub async fn https_post_json_up_to(
    way: &Way,
    host: &str,
    port: u16,
    path: &str,
    body: &[u8],
    max_body: usize,
    trust: &Trust,
    timeout: Duration,
) -> Result<http::Response, ConnectError> {
    let headers = [("Content-Type", "application/json"), ("Accept", "application/json")];
    https_request(way, "POST", host, port, path, &headers, body, max_body, trust, timeout).await
}

/// A request over HTTPS with a relay token in its `X-Relay-Token` header, as
/// the pairing calls need (`/v1/status/<name>`, `/v1/stop/<name>`), through
/// the same way out and verified path as [`connect`]. The token goes into the
/// header and nowhere else: no error of this path quotes a header.
#[allow(clippy::too_many_arguments)]
pub async fn https_with_token(
    way: &Way,
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    body: &[u8],
    token: &str,
    max_body: usize,
    trust: &Trust,
    timeout: Duration,
) -> Result<http::Response, ConnectError> {
    if token.contains(['\r', '\n']) {
        return Err(ConnectError::Config("the relay token contains a line break".into()));
    }
    let headers = [
        ("Content-Type", "application/json"),
        ("Accept", "application/json"),
        (handshake::credential_header(token), token),
    ];
    https_request(way, method, host, port, path, &headers, body, max_body, trust, timeout).await
}

/// The `Host` of an HTTPS request: an IPv6 address in brackets, on 443 too.
pub(crate) fn https_host(host: &str, port: u16) -> String {
    pod_proxy::host::host_header(host, port)
}

#[allow(clippy::too_many_arguments)]
async fn https_request(
    way: &Way,
    method: &str,
    host: &str,
    port: u16,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
    max_body: usize,
    trust: &Trust,
    timeout: Duration,
) -> Result<http::Response, ConnectError> {
    let extra = way.extra(host)?;
    let mut tls = open_tls(way, host, port, host, trust, timeout).await?;
    let host_header = https_host(host, port);
    let ua = &way.user_agent;
    let mut all: Vec<(&str, &str)> = headers.to_vec();
    for (name, value) in extra.iter() {
        all.push((name, value));
    }
    let headers = all;
    let asked = http::exchange(&mut tls, ua, method, &host_header, path, &headers, body, max_body);
    let mut response = tokio::time::timeout(timeout, asked)
        .await
        .map_err(|_| ConnectError::Timeout { step: "the HTTPS request", after: timeout })?
        .map_err(|e| extra.masked(ConnectError::Http(e.to_string())))?;
    // A refusal may quote a value back, and its caller may show the body.
    if !(200..300).contains(&response.status) && !extra.is_empty() {
        response.body = extra.mask(&String::from_utf8_lossy(&response.body)).into_bytes();
    }
    Ok(response)
}

/// Read one frame from a stream that is both the read and the write side,
/// answering Pings on it. The session uses split halves instead; this
/// single-stream form is kept for tests that script the peer's bytes.
///
/// A control frame that RFC 6455 section 5.5 forbids (fragmented, or over 125
/// bytes) is refused by the decoder: the read fails after a Close 1002, as
/// the session's does, and nothing is echoed. No Pong is sent once a Close
/// has been received.
pub async fn read_frame_over<S>(
    stream: &mut S,
    pending: &mut Vec<u8>,
    close_received: &mut bool,
    timeout: Duration,
) -> Result<Frame, String>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut chunk = [0u8; 4096];
    loop {
        let event = match next_event(pending) {
            Ok(event) => event,
            Err(e) => {
                let _ =
                    write_frame_over(stream, frame::OPCODE_CLOSE, &crate::session::close_payload(Some(1002), "")).await;
                return Err(format!("{e}"));
            }
        };
        match event {
            Some(Event::Pong(payload)) => {
                if payload.len() <= frame::MAX_CONTROL_PAYLOAD && !*close_received {
                    write_frame_over(stream, frame::OPCODE_PONG, &payload).await?;
                }
            }
            Some(Event::Frame(frame)) => {
                if frame.opcode == frame::OPCODE_CLOSE {
                    *close_received = true;
                }
                return Ok(frame);
            }
            None => {
                let n = tokio::time::timeout(timeout, stream.read(&mut chunk))
                    .await
                    .map_err(|_| "reading a WebSocket frame timed out".to_string())?
                    .map_err(|e| format!("{e}"))?;
                if n == 0 {
                    return Err("the relay closed the connection".into());
                }
                pending.extend_from_slice(&chunk[..n]);
            }
        }
    }
}

/// What the reader found in its buffer. A Ping is an event to answer, not a
/// frame to return.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Frame(Frame),
    Pong(Vec<u8>),
}

/// Decode at most one frame from the front of `buf`, leaving exactly the bytes
/// not yet consumed (one read can carry several frames).
pub fn next_event(buf: &mut Vec<u8>) -> Result<Option<Event>, WsError> {
    next_event_capped(buf, frame::FORWARD_MAX_FRAME)
}

/// [`next_event`], with `cap` on a received frame: a server's frame,
/// as a client reads it.
pub fn next_event_capped(buf: &mut Vec<u8>, cap: usize) -> Result<Option<Event>, WsError> {
    crate::wire::next_event_from(buf, frame::Role::Server, cap)
}

/// Write one frame of a client's, masked with a fresh key (RFC 6455 §5.3
/// requires a new key per frame). Client frames are always masked; there is
/// no unmasked path for a client ([`crate::wire::write_frame_as`]).
pub(crate) async fn write_frame_over<S>(
    stream: &mut S,
    opcode: u8,
    payload: &[u8],
) -> Result<(), crate::error::SessionError>
where
    S: tokio::io::AsyncWrite + Unpin,
{
    crate::wire::write_frame_as(stream, frame::Role::Client, false, opcode, payload).await
}

/// What can be checked without a token: the trust store. The TLS handshake
/// is reported as not attempted (`????`), never as passing, because a
/// session needs a minted token. The check of the crypto provider is the
/// binary's, which chose it.
pub async fn doctor(config: &WsClientConfig) -> Vec<(String, Verdict)> {
    let mut out = Vec::new();
    match config.way.tls.roots_for(&config.trust) {
        Err(_) if matches!(config.trust, Trust::Caller(_)) => out.push((
            "trust store".to_string(),
            Verdict::Unknown {
                why: "the caller's own TLS configuration: its roots and its verifier are the \
                      caller's, and they cannot be checked here"
                    .into(),
            },
        )),
        Ok(r) => out.push((
            "trust store".to_string(),
            Verdict::Ok { detail: format!("{} trust anchors: {}", r.count, r.source) },
        )),
        Err(e) => {
            out.push(("trust store".to_string(), Verdict::Failed { detail: WsError::from(e).to_string() }));
            out.push((
                "TLS handshake".to_string(),
                Verdict::Unknown {
                    why: "not attempted: the trust store could not be loaded, so there is no \
                          anchor to verify a chain against"
                        .into(),
                },
            ));
            return out;
        }
    }
    out.push((
        "TLS handshake".to_string(),
        Verdict::Unknown { why: "not attempted here: a session needs a minted relay token".into() },
    ));
    out
}
