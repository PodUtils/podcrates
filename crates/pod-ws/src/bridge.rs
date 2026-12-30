//! Raw streams carried by WebSockets: the bridge of a session and a raw
//! stream (TCP or Unix), both ways, and the client WebSocket of a URL that
//! a bridge dials. A quick tunnel proxies WebSocket upgrades, and that is
//! enough to carry any stream: the origin serves a WebSocket, each of its
//! sessions is bridged to a raw stream, and a client on the far side turns
//! local sockets into WebSockets (the idea of websocat and wstunnel).
//!
//! One WebSocket message maps to one write, so binary framing is kept and
//! interactive protocols (SSH, RDP, databases, raw sockets) work unchanged.
//! A Close of the far end other than 1000 goes to `tracing` with its code,
//! its reason and [`close_hint`].

use std::future::poll_fn;
use std::time::Duration;

use pod_core::{Failure, Stage};
use pod_tls::Trust;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::sync::Notify;

use crate::client::{ConnectError, DEFAULT_TIMEOUT};
use crate::close::{close_code_and_reason, close_hint, code};
use crate::error::SessionError;
use crate::frame;
use crate::limits::Limits;
use crate::session::RelaySession;
use crate::url::{self, Asking, Stream, WsUrl};
use crate::way::Way;

/// The bound of each step (TCP, TLS, the upgrade) of a client WebSocket.
pub const DIAL_TIMEOUT: Duration = DEFAULT_TIMEOUT;

/// The size of one read of the raw stream, and so of one message, by
/// default.
const CHUNK: usize = 16 * 1024;

/// How [`bridge_with`] copies and ends. The default is what [`bridge`] does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copying {
    /// The most bytes of one read of the raw stream, and so of one message.
    /// The bridge holds one buffer of this size.
    pub chunk: usize,
    /// The longest time that one way goes on after the other way ended.
    ///
    /// With none, a Close of the far end stops the way out of the raw stream
    /// at once, and the Close that the end of the raw stream sends is waited
    /// for with no bound.
    ///
    /// With a time, the raw stream is read until its end or for this time
    /// after the far end ended: its last bytes still go to a far end that
    /// waits ([`RelaySession::holding_close_answer`]), and a socket that is
    /// read to its end is not reset, so that its peer keeps the bytes that it
    /// did not read yet. The Close of the far end is waited for as long.
    pub linger: Option<Duration>,
}

impl Default for Copying {
    fn default() -> Copying {
        Copying { chunk: CHUNK, linger: None }
    }
}

/// The counter of the bytes of a bridge: in from the WebSocket to the raw
/// stream, out from the raw stream to the WebSocket.
pub trait Tally: Send + Sync {
    fn add_in(&self, bytes: u64);
    fn add_out(&self, bytes: u64);
}

/// A counter that counts nothing.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoTally;

impl Tally for NoTally {
    fn add_in(&self, _: u64) {}
    fn add_out(&self, _: u64) {}
}

/// A client WebSocket to `url` (`ws://` or `wss://`) through `way`, as a
/// bridge dials it: `Authorization` when `authorization` is given, TLS that
/// offers `http/1.1` alone (a WebSocket upgrade does not go over HTTP/2),
/// and the limits of tokio-tungstenite. The time of each step goes to
/// `tracing`.
pub async fn dial(
    url: &str,
    way: &Way,
    trust: &Trust,
    timeout: Duration,
    authorization: Option<&str>,
) -> Result<RelaySession<Stream>, ConnectError> {
    let parsed = WsUrl::parse(url).map_err(ConnectError::Config)?;
    let asking = Asking { authorization, alpn: &[b"http/1.1"], limits: Limits::TUNGSTENITE, ..Asking::default() };
    url::dial_asking(&parsed, &asking, way, trust, timeout, None).await
}

/// Connect a raw stream to the WebSocket at `url`: [`dial`] within
/// [`DIAL_TIMEOUT`], then [`bridge`].
pub async fn connect_bridge<I>(
    url: &str,
    way: &Way,
    trust: &Trust,
    io: I,
    authorization: Option<&str>,
    tally: &dyn Tally,
) -> Result<(), Failure>
where
    I: AsyncRead + AsyncWrite + Send,
{
    let session = dial(url, way, trust, DIAL_TIMEOUT, authorization).await?;
    bridge(session, io, tally).await
}

/// The code and reason of a Close frame received from the far end of a bridge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseInfo {
    pub code: Option<u16>,
    pub reason: String,
}

impl CloseInfo {
    /// True when the far end sent a Close code other than 1000 (normal).
    pub fn is_abnormal(&self) -> bool {
        self.code.is_some_and(|c| c != code::NORMAL)
    }

    /// A single-line description naming the code, reason and relay hint.
    pub fn describe(&self) -> String {
        match (self.code, self.reason.is_empty()) {
            (Some(c), false) => format!("the relay closed the session ({c} {}){}", self.reason, close_hint(c)),
            (Some(c), true) => format!("the relay closed the session ({c}){}", close_hint(c)),
            (None, false) => format!("the relay closed the session ({})", self.reason),
            (None, true) => "the relay closed the session".to_string(),
        }
    }
}

/// Copy bytes both ways between a WebSocket session and a raw stream: each
/// data message to one write of `io`, each read of `io` to one binary
/// message. The end of `io` sends a Close 1000, and the bridge ends when the
/// far end's Close comes; a Close of the far end, or the end of the session,
/// shuts the write side of `io` and ends the bridge, also while `io` has
/// nothing to read. Pings are answered by the session. `io` is any stream:
/// a [`pod_core::BoxedIo`], a socket, or a boxed stream of the caller's own.
pub async fn bridge<S, I>(session: RelaySession<S>, io: I, tally: &dyn Tally) -> Result<(), Failure>
where
    S: AsyncRead + AsyncWrite + Send,
    I: AsyncRead + AsyncWrite + Send,
{
    bridge_observing(session, io, tally, |_| {}).await
}

/// [`bridge`], invoking `on_close` with the far end's [`CloseInfo`] before
/// shutting down the write side of `io`.
pub async fn bridge_observing<S, I, F>(
    session: RelaySession<S>,
    io: I,
    tally: &dyn Tally,
    on_close: F,
) -> Result<(), Failure>
where
    S: AsyncRead + AsyncWrite + Send,
    I: AsyncRead + AsyncWrite + Send,
    F: FnOnce(CloseInfo),
{
    bridge_with(&session, io, Copying::default(), tally, on_close).await
}

/// [`bridge_observing`] over a session that the caller keeps: it can ping,
/// close and watch the session in the meantime. `how` gives the size of a
/// message and the bound of the end. With a [`Copying::linger`], a session
/// that takes no more bytes is an error too.
pub async fn bridge_with<S, I, F>(
    session: &RelaySession<S>,
    io: I,
    how: Copying,
    tally: &dyn Tally,
    on_close: F,
) -> Result<(), Failure>
where
    S: AsyncRead + AsyncWrite + Send,
    I: AsyncRead + AsyncWrite + Send,
    F: FnOnce(CloseInfo),
{
    let (mut io_r, mut io_w) = tokio::io::split(io);
    // The end of the way from the WebSocket ends the other way too: a raw
    // stream that the far side holds open gives no end of its own.
    let ws_ended = Notify::new();
    // The end of the way to the WebSocket, for the bound of the other way.
    let io_ended = Notify::new();
    let mut on_close = Some(on_close);

    let ws_to_io = async {
        let copied = async {
            loop {
                let message = match session.read_message().await {
                    Ok(message) => message,
                    Err(e) => break Err(Failure::from(e)),
                };
                if message.opcode == frame::OPCODE_CLOSE {
                    let info = closed(&message.body);
                    if let Some(cb) = on_close.take() {
                        cb(info);
                    }
                    break Ok(());
                }
                if let Err(e) = io_w.write_all(&message.body).await {
                    break Err(Failure::io(Stage::Connect, "writing to the local stream", e));
                }
                tally.add_in(message.body.len() as u64);
            }
        };
        let ended = tokio::select! {
            ended = copied => ended,
            () = overdue(&io_ended, how.linger) => Ok(()),
        };
        let _ = io_w.shutdown().await;
        ws_ended.notify_one();
        ended
    };

    let io_to_ws = async {
        let chunk = how.chunk.max(1);
        // A short greeting must not dirty a whole chunk.
        let mut storage = Vec::with_capacity(chunk);
        let mut buf = ReadBuf::uninit(&mut storage.spare_capacity_mut()[..chunk]);
        let mut over = std::pin::pin!(overdue(&ws_ended, Some(how.linger.unwrap_or(Duration::ZERO))));
        // The session took no more: the bytes of `io` go nowhere from here.
        let mut lost: Option<SessionError> = None;
        // A message was cut in its middle.
        let mut cut = false;
        let ended = loop {
            buf.clear();
            let read = tokio::select! {
                read = poll_fn(|cx| std::pin::Pin::new(&mut io_r).poll_read(cx, &mut buf)) => read,
                () = &mut over => break Ok(()),
            };
            let bytes = match read {
                Ok(()) if buf.filled().is_empty() => break Ok(()),
                Ok(()) => buf.filled(),
                Err(e) => break Err(Failure::io(Stage::Connect, "reading the local stream", e)),
            };
            if lost.is_some() {
                continue;
            }
            tally.add_out(bytes.len() as u64);
            let send = session.send_binary(bytes);
            let sent = if how.linger.is_none() {
                send.await
            } else {
                tokio::select! {
                    sent = send => sent,
                    // A far end that ended takes no bytes: its time is over.
                    () = &mut over => {
                        cut = true;
                        break Ok(());
                    }
                }
            };
            // A session that ended (a Close came, or the link broke) takes
            // no more: the other way says why.
            if let Err(e) = sent {
                if how.linger.is_none() {
                    break Ok(());
                }
                lost = Some(e);
                io_ended.notify_one();
            }
        };
        // No Close goes after a part of a frame, and a session that took no
        // message takes no Close.
        if !cut && lost.is_none() {
            let _ = session.send_close(code::NORMAL, "").await;
        }
        io_ended.notify_one();
        match lost {
            Some(e) if ended.is_ok() => Err(Failure::from(e)),
            _ => ended,
        }
    };

    let (to_io, to_ws) = tokio::join!(ws_to_io, io_to_ws);
    to_io?;
    to_ws
}

/// Until `wait` passed after `ended`; for ever with no `wait`.
async fn overdue(ended: &Notify, wait: Option<Duration>) {
    let Some(wait) = wait else { return std::future::pending().await };
    ended.notified().await;
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
}

/// The code and the reason of the far end's Close, in the log: a warning
/// for a code other than 1000 (a relay at its limit: 1009).
fn closed(payload: &[u8]) -> CloseInfo {
    let (code, reason) = close_code_and_reason(payload);
    match code {
        Some(code) if code != code::NORMAL => {
            tracing::warn!(code, reason = %reason, "the far end closed the WebSocket{}", close_hint(code));
        }
        code => tracing::debug!(code, reason = %reason, "the WebSocket closed"),
    }
    CloseInfo { code, reason }
}

#[cfg(test)]
mod tests {
    use crate::handshake::accept_key;

    #[test]
    fn accept_key_matches_rfc_example() {
        // RFC 6455 section 1.3.
        assert_eq!(accept_key("dGhlIHNhbXBsZSBub25jZQ=="), "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
    }
}
