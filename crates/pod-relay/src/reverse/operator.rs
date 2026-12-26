//! The operator of a pair: one WebSocket to `/v1/connect/<name>`, for one
//! session to the node's local side. The relay readies it with a text
//! `ready`; after that, binary frames carry the bytes with no framing, and
//! the operator never sends a text frame (`docs/reverse.md`, "Operator").

use std::sync::Arc;
use std::time::Duration;

use pod_ws::client::{ConnectError, Endpoint, WsClientConfig};
use pod_ws::frame;
use pod_ws::session::{RelaySession, close_code_and_reason};
use pod_ws::{SessionError, Trust};

use crate::context::Context;
use pod_core::abort::AbortOnDrop;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::control::{self, NodeOutbound};
use super::framing::legs::chunk_for_bare;
use super::said::Said;
use super::wire::{self, Socket, Wire};
use crate::relay::Relay;

/// The most input kept before `ready`; more fails the session.
pub const QUEUE_BEFORE_READY: usize = 1024 * 1024;
/// The largest payload of an operator frame (spec line 184).
const FRAME_PAYLOAD: usize = 65536;

/// The limits of one operator session.
#[derive(Debug, Clone, Copy)]
pub struct OperatorLimits {
    /// How long to wait for `ready`: more than the relay's 15 s, after which
    /// it ends a session that the node did not answer.
    pub ready_limit: Duration,
    /// How long to wait for the relay's answer to the Close sent at the end
    /// of the input, so the last bytes arrive.
    pub close_limit: Duration,
    /// The relay answers a Ping on the operator's socket (as measured): ping
    /// every so often, and give up after so many silent
    /// intervals.
    pub ping_every: Duration,
    pub pings_allowed: u32,
    /// With the resumable layer, the node ends each session itself: after a
    /// `RETIRE`, a `CLOSE` or a handshake that failed, within the far end's
    /// 30 s. Then the end of the input waits so long for the node's close,
    /// which follows the node's last bytes, and sends this side's Close only
    /// after it: a Close of this side's crosses the node's bytes still on
    /// their way, and the relay ends the node's whole socket for a frame of
    /// an id that it forgot (`1003 unknown session id`, podssh T-388). `None`: the
    /// Close goes at once, as a plain session's must.
    pub node_ends: Option<Duration>,
    /// Called as `ready` comes, before any byte: a caller's bound on the
    /// open learns its step (podssh T-589).
    pub on_ready: Option<fn()>,
    /// The plain mode of podnet (its issue 109): the end of the input sends
    /// no Close, as the road has no half close and a Close loses the
    /// target's answer that is still on its way. The session ends at the
    /// relay's Close, or once no byte of the node came for this long
    /// ([`EOF_IDLE`] in podnet); then this side's Close goes. `None`: the
    /// Close goes at the end of the input, or as `node_ends` says.
    pub eof_idle: Option<Duration>,
    /// The most bytes of the input in one frame to the relay: 65536, or
    /// `pod_session::SLOW_CHUNK` (8 KiB) on a slow link, where the node
    /// takes a frame whole and a key behind a large frame waits for it
    /// (PodUtils/podssh#369). A chunk of 0 is 1, and one above 65536 is
    /// 65536.
    pub chunk: usize,
}

/// The wait of podnet's plain mode for the node's last bytes after the end
/// of the input ([`OperatorLimits::eof_idle`]): the idle time of the
/// default relay's reverse sockets, so that a slow answer still comes.
pub const EOF_IDLE: Duration = Duration::from_secs(15);

impl Default for OperatorLimits {
    fn default() -> Self {
        OperatorLimits {
            ready_limit: Duration::from_secs(20),
            close_limit: Duration::from_secs(10),
            ping_every: pod_ws::LIVENESS_EVERY,
            pings_allowed: pod_ws::LIVENESS_ALLOWED,
            node_ends: None,
            on_ready: None,
            eof_idle: None,
            chunk: FRAME_PAYLOAD,
        }
    }
}

/// Where an operator connects, and how.
pub struct OperatorConfig<'a> {
    pub relay: &'a Relay,
    pub name: &'a str,
    pub connect_token: &'a str,
    pub trust: &'a Trust,
    /// The way out, the cache and the settings.
    pub ctx: &'a Context,
    /// Bound on connecting.
    pub timeout: Duration,
    pub limits: OperatorLimits,
    /// TLS, except in the tests of an embedder.
    pub wire: Wire,
}

/// How an operator session ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The node never readied the session; `reason` is a `reject`'s whole
    /// reason when one came. Always a failure.
    NeverReady { code: Option<u16>, reason: String },
    /// The relay ended the session after `ready`. `1000` is a success; each
    /// other code is a failure that names the code and the reason.
    Ended { code: u16, reason: String },
    /// The input ended, and the relay answered the Close.
    LocalEnd,
}

impl Outcome {
    /// Whether the session did what it was opened for.
    pub fn is_success(&self) -> bool {
        matches!(self, Outcome::Ended { code: 1000, .. } | Outcome::LocalEnd)
    }
}

/// Connect to the pair's name and carry `io` until the session ends.
pub async fn run<IO>(config: &OperatorConfig<'_>, io: IO) -> Result<Outcome, ConnectError>
where
    IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    Ok(match wire::open(config.wire, &socket_config(config)?, config.connect_token).await? {
        Socket::Tls(session) => exchange(session, io, config.limits).await,
        #[cfg(feature = "plain-ws")]
        Socket::Plain(session) => exchange(session, io, config.limits).await,
        Socket::Carrier(session) => exchange(session, io, config.limits).await,
    })
}

/// Connect, then carry `io` in a task of its own: a connection that fails is
/// known before anything uses `io` (an SSH client over it, for one), and the
/// task gives the outcome. Inside a tokio runtime.
pub async fn start<IO>(config: &OperatorConfig<'_>, io: IO) -> Result<JoinHandle<Outcome>, ConnectError>
where
    IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    start_hearing(config, io).await.map(|(leg, _)| leg)
}

/// [`start`], with what the relay says of its limits in `ready`: it comes
/// before the first byte of the node goes to `io`, so a caller that read one
/// has it. A session that never gets ready drops the sender.
pub async fn start_hearing<IO>(
    config: &OperatorConfig<'_>,
    io: IO,
) -> Result<(JoinHandle<Outcome>, oneshot::Receiver<Said>), ConnectError>
where
    IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let (limits, (tell, heard)) = (config.limits, oneshot::channel());
    let leg = match wire::open(config.wire, &socket_config(config)?, config.connect_token).await? {
        Socket::Tls(session) => tokio::spawn(exchange_telling(session, io, limits, tell)),
        #[cfg(feature = "plain-ws")]
        Socket::Plain(session) => tokio::spawn(exchange_telling(session, io, limits, tell)),
        Socket::Carrier(session) => tokio::spawn(exchange_telling(session, io, limits, tell)),
    };
    Ok((leg, heard))
}

/// The socket to `/v1/connect/<name>`.
fn socket_config(config: &OperatorConfig<'_>) -> Result<WsClientConfig, ConnectError> {
    let path = crate::relay::operator_path(config.name).map_err(ConnectError::Config)?;
    Ok(WsClientConfig {
        endpoint: Endpoint { host: config.relay.host.clone(), port: config.relay.port, path },
        trust: config.trust.clone(),
        server_name: config.relay.host.clone(),
        timeout: config.timeout,
        // The relay sends no keepalives on a reverse socket; pings find a
        // dead one instead of an idle read limit.
        idle_timeout: None,
        way: config.ctx.way.clone(),
        limits: pod_ws::Limits::RELAY,
    })
}

/// Carry `io` over a connected operator socket (any stream, for tests). At
/// each end, the write side of `io` is shut, so its reader sees the end, and
/// the tasks that read stop. A drop of the future (an abort of its task)
/// stops those tasks too: the socket and `io` close at once.
pub async fn exchange<S, IO>(session: RelaySession<S>, io: IO, limits: OperatorLimits) -> Outcome
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    exchange_telling(session, io, limits, oneshot::channel().0).await
}

/// [`exchange`], which sends what the relay said in `ready` to `tell`.
async fn exchange_telling<S, IO>(
    session: RelaySession<S>,
    io: IO,
    limits: OperatorLimits,
    tell: oneshot::Sender<Said>,
) -> Outcome
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    IO: AsyncRead + AsyncWrite + Send + Unpin + 'static,
{
    let session = Arc::new(session);
    let (local_read, mut local_write) = tokio::io::split(io);
    let (frames, frames_task) = frames_of(session.clone());
    let (input, input_task) = input_of(local_read, limits.chunk);
    // A drop of this future (its task aborted) stops both tasks too: else the
    // frames' task keeps the socket and answers the role's pings, and the
    // input's task keeps the local stream, so the leg is dead but open.
    let tasks = (AbortOnDrop::new(input_task), AbortOnDrop::new(frames_task));
    let outcome = carry(&session, frames, input, &mut local_write, limits, tell).await;
    drop(tasks);
    let _ = local_write.shutdown().await;
    outcome
}

/// The session from the first frame to its end.
async fn carry<S, IO>(
    session: &RelaySession<S>,
    mut frames: mpsc::Receiver<Result<frame::Frame, SessionError>>,
    mut input: mpsc::Receiver<Vec<u8>>,
    local_write: &mut WriteHalf<IO>,
    limits: OperatorLimits,
    tell: oneshot::Sender<Said>,
) -> Outcome
where
    S: AsyncRead + AsyncWrite + Send + 'static,
    IO: AsyncRead + AsyncWrite,
{
    let liveness = session.watch_liveness(limits.ping_every, limits.pings_allowed);
    tokio::pin!(liveness);

    // Before `ready`: keep the input, send nothing.
    let mut queue: Vec<u8> = Vec::new();
    let mut input_open = true;
    let mut rejected: Option<String> = None;
    let deadline = Instant::now() + limits.ready_limit;
    let said = loop {
        tokio::select! {
            frame = frames.recv() => match frame {
                Some(Ok(f)) if f.opcode == frame::OPCODE_TEXT => match control::parse_operator_control(&f.payload) {
                    Ok(NodeOutbound::Ready { .. }) => {
                        // A relay that sleeps between frames names a slower
                        // Ping in `ready` (podssh T-712).
                        if let Some(every) = super::liveness::pace_in(&f.payload) {
                            liveness.set(session.watch_liveness(every, limits.pings_allowed));
                        }
                        break Said::in_frame(&f.payload);
                    }
                    Ok(NodeOutbound::Reject { reason, .. }) => rejected = Some(reason),
                    Ok(NodeOutbound::Close { reason, .. }) => rejected = rejected.or(reason),
                    Err(_) => {}
                },
                Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => {
                    let (code, reason) = close_code_and_reason(&f.payload);
                    return Outcome::NeverReady { code, reason: rejected.unwrap_or(reason) };
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Outcome::NeverReady { code: None, reason: rejected.unwrap_or_else(|| e.to_string()) },
                None => return Outcome::NeverReady { code: None, reason: rejected.unwrap_or_else(|| "the relay ended the session".into()) },
            },
            bytes = input.recv(), if input_open => match bytes {
                Some(bytes) => {
                    queue.extend_from_slice(&bytes);
                    if queue.len() > QUEUE_BEFORE_READY {
                        let _ = session.send_close(1000, "").await;
                        return Outcome::NeverReady {
                            code: None,
                            reason: format!("more than {QUEUE_BEFORE_READY} bytes of input came before the node was ready"),
                        };
                    }
                }
                None => input_open = false,
            },
            () = tokio::time::sleep_until(deadline) => {
                let _ = session.send_close(1000, "").await;
                return Outcome::NeverReady {
                    code: None,
                    reason: format!("the node did not answer ready within {} s", limits.ready_limit.as_secs()),
                };
            }
            dead = &mut liveness => return Outcome::NeverReady { code: None, reason: dead.to_string() },
        }
    };
    // Before any byte of the node.
    let _ = tell.send(said);
    if let Some(ready) = limits.on_ready {
        ready();
    }

    // `ready`: the queue first, in order, then both ways.
    // The queue goes in frames of the chunk too: a frame carries no more
    // than the operator asked, also for the input that came before `ready`.
    if send_bytes(session, &queue, limits.chunk).await.is_err() {
        return broken(&mut frames, None).await;
    }
    drop(queue);
    let mut closing: Option<Instant> = None;
    // Bytes of the node's that nobody takes: the input ended, and the node
    // ends the session (`node_ends`).
    let mut draining = false;
    // The input ended with `eof_idle`: when the node's last byte came.
    let mut quiet_since: Option<Instant> = None;
    if !input_open {
        input_ended(session, limits, &mut closing, &mut quiet_since, &mut draining).await;
    }
    let mut text_reason: Option<String> = None;
    loop {
        let close_deadline = closing.unwrap_or_else(|| Instant::now() + Duration::from_secs(3600));
        tokio::select! {
            frame = frames.recv() => match frame {
                Some(Ok(f)) if f.opcode == frame::OPCODE_BINARY => {
                    // An empty frame carries nothing.
                    if let Some(since) = quiet_since.as_mut() {
                        *since = Instant::now();
                    }
                    // A flush after each frame: a local side with a buffer
                    // (a process's stdout) holds bytes after its last newline,
                    // and SSH waits for the server's binary KEXINIT.
                    if !draining && !f.payload.is_empty() && write_now(local_write, &f.payload).await.is_err() {
                        // The local side is gone: there is nobody to give bytes to.
                        let deadline = end_of_input(session, limits, &mut draining).await;
                        closing.get_or_insert(deadline);
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_TEXT => {
                    if let Ok(NodeOutbound::Close { reason: Some(reason), .. }) = control::parse_operator_control(&f.payload) {
                        text_reason = Some(reason);
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => {
                    let (code, reason) = close_code_and_reason(&f.payload);
                    // The answer to this side's Close echoes 1000; another code
                    // crossed it, and names a failure.
                    if closing.is_some() && matches!(code, None | Some(1000)) {
                        return Outcome::LocalEnd;
                    }
                    return Outcome::Ended { code: code.unwrap_or(1005), reason: text_reason.unwrap_or(reason) };
                }
                Some(Ok(_)) => {}
                Some(Err(e)) => return Outcome::Ended { code: 1006, reason: e.to_string() },
                None => return Outcome::Ended { code: 1006, reason: "the relay ended the session with no Close".into() },
            },
            bytes = input.recv(), if closing.is_none() && quiet_since.is_none() => match bytes {
                Some(bytes) => {
                    if send_bytes(session, &bytes, limits.chunk).await.is_err() {
                        return broken(&mut frames, text_reason).await;
                    }
                }
                None => input_ended(session, limits, &mut closing, &mut quiet_since, &mut draining).await,
            },
            // No byte of the node's for `eof_idle` after the end of the
            // input: this side's Close, and its answer.
            () = tokio::time::sleep_until(quiet_since.unwrap_or_else(Instant::now) + limits.eof_idle.unwrap_or_default()),
                if closing.is_none() && quiet_since.is_some() => {
                let _ = session.send_close(1000, "").await;
                closing = Some(Instant::now() + limits.close_limit);
            }
            () = tokio::time::sleep_until(close_deadline), if closing.is_some() => {
                // The node did not end the session in its time: this side's
                // Close, and its answer.
                if std::mem::take(&mut draining) {
                    let _ = session.send_close(1000, "").await;
                    closing = Some(Instant::now() + limits.close_limit);
                    continue;
                }
                return Outcome::LocalEnd;
            }
            dead = &mut liveness => return Outcome::Ended { code: 1006, reason: dead.to_string() },
        }
    }
}

/// Write `bytes` to the local side and flush it.
async fn write_now<W: AsyncWrite + Unpin>(local: &mut W, bytes: &[u8]) -> std::io::Result<()> {
    local.write_all(bytes).await?;
    local.flush().await
}

/// How long a send that failed waits for the relay's Close that may have
/// crossed it.
const CLOSE_CROSSED: Duration = Duration::from_millis(500);

/// A send that failed: the relay's Close, when one came before the link
/// ended, so that a planned stop (`1012`) is not taken for a lost link;
/// else a link that broke.
async fn broken(
    frames: &mut mpsc::Receiver<Result<frame::Frame, SessionError>>,
    mut text_reason: Option<String>,
) -> Outcome {
    let until = Instant::now() + CLOSE_CROSSED;
    while let Ok(Some(Ok(f))) = tokio::time::timeout_at(until, frames.recv()).await {
        if f.opcode == frame::OPCODE_TEXT {
            if let Ok(NodeOutbound::Close { reason: Some(reason), .. }) = control::parse_operator_control(&f.payload) {
                text_reason = Some(reason);
            }
        } else if f.opcode == frame::OPCODE_CLOSE {
            let (code, reason) = close_code_and_reason(&f.payload);
            return Outcome::Ended { code: code.unwrap_or(1005), reason: text_reason.unwrap_or(reason) };
        }
    }
    Outcome::Ended { code: 1006, reason: "the relay connection broke".into() }
}

/// The input ended: with `eof_idle`, the node's bytes go on, and the wait
/// for its last starts (`quiet_since`); else as [`end_of_input`] says.
async fn input_ended<S>(
    session: &RelaySession<S>,
    limits: OperatorLimits,
    closing: &mut Option<Instant>,
    quiet_since: &mut Option<Instant>,
    draining: &mut bool,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    match limits.eof_idle {
        Some(_) => *quiet_since = Some(Instant::now()),
        None => *closing = Some(end_of_input(session, limits, draining).await),
    }
}

/// The input ended: with the layer, the node's close is awaited until the
/// result (`draining` set); else this side's Close goes now, and its answer
/// is awaited until the result.
async fn end_of_input<S>(session: &RelaySession<S>, limits: OperatorLimits, draining: &mut bool) -> Instant
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    if let Some(wait) = limits.node_ends {
        *draining = true;
        return Instant::now() + wait;
    }
    let _ = session.send_close(1000, "").await;
    Instant::now() + limits.close_limit
}

/// Send `bytes` in frames of at most `chunk` (and 64 KiB), bare: the operator adds no id.
async fn send_bytes<S>(session: &RelaySession<S>, bytes: &[u8], chunk: usize) -> Result<(), SessionError>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    if bytes.is_empty() {
        return Ok(());
    }
    let Ok(chunks) = chunk_for_bare(bytes, chunk.clamp(1, FRAME_PAYLOAD)) else { return Ok(()) };
    for chunk in chunks {
        session.send_binary(&chunk).await?;
    }
    Ok(())
}

/// The socket's frames, read by their own task, so that waiting for one
/// never stands in the way of the input.
fn frames_of<S>(session: Arc<RelaySession<S>>) -> (mpsc::Receiver<Result<frame::Frame, SessionError>>, JoinHandle<()>)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (tx, rx) = mpsc::channel(32);
    let task = tokio::spawn(async move {
        loop {
            let frame = session.read_frame().await;
            let last = !matches!(&frame, Ok(f) if f.opcode != frame::OPCODE_CLOSE);
            if tx.send(frame).await.is_err() || last {
                return;
            }
        }
    });
    (rx, task)
}

/// The local input, read by its own task; `None` at its end.
fn input_of<IO>(mut local: ReadHalf<IO>, chunk: usize) -> (mpsc::Receiver<Vec<u8>>, JoinHandle<()>)
where
    IO: AsyncRead + Send + 'static,
{
    let (tx, rx) = mpsc::channel(32);
    let task = tokio::spawn(async move {
        let mut buf = vec![0u8; chunk.clamp(1, FRAME_PAYLOAD)];
        loop {
            match local.read(&mut buf).await {
                Ok(0) | Err(_) => return,
                Ok(n) => {
                    if tx.send(buf[..n].to_vec()).await.is_err() {
                        return;
                    }
                }
            }
        }
    });
    (rx, task)
}
