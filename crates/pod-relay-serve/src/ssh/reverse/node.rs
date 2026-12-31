//! The node's socket at `/v1/node/<name>`: one for each pair, a
//! second one refused with `409` before the upgrade, so that the node that
//! holds the name and its sessions go on. With `?replace=1`, which a node
//! sends for its own older socket, the second one takes the name: the older
//! socket gets `1001 node replaced`, and its operators `1011 node
//! disconnected`, as when a node goes. The role sends `hello`, then
//! `open {id}` and `close {id}`, and reads the node's `ready`, `reject` and
//! `close` and its binary frames, each the session's 32 hex characters and
//! the payload; a fault of the node's bytes closes its socket with the row of
//! the contract's close table, and its operators hear that cause.
//! Beside the contract, a node registers tokens of one leg with `token`
//! frames, which the role's `hello` offers to the node of a pair, and
//! asks for sessions readied ahead with a `spares` frame.
//!
//! A socket whose read reset, whose write failed, or that answers nothing
//! ([`super::lost`]) is let go at once: the node that comes back finds its
//! name free, and each operator of it hears `1011 node disconnected`.
//! A carrier's node ([`carried`]) comes with no upgrade, on a stream of the
//! user's: its `hello` offers nothing, and its silence is the client's watch.

use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay::reverse::control;
use pod_relay::reverse::framing::legs::decode_node_frame;
use pod_relay::reverse::framing::{CONTROL_FRAME_MAX, CodecError, SESSION_ID_LEN, SessionId};
use pod_relay_core::contract::ssh::reverse::{NODE_AGE_HEADER, REPLACE, REPLACED, STOPPED};
use pod_relay_core::ssh::said::Of;
use pod_ws::Body;
use pod_ws::frame;
use pod_ws::server;
use pod_ws::session::RelaySession;
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::link::{Answer, Claim, Link, NodeLink, Pair, Session};
use super::outbox::{Outbox, frames_of};
use super::{CLOSE_WAIT, PING_EVERY, PINGS_ALLOWED, close, hello};
use crate::ssh::request::answer;
use crate::ssh::{Ssh, now_ms};

/// A fault of the node's bytes: the code and the reason of the table's row.
type Fault = (u16, &'static str);
/// What the operators of a node hear when its socket ended for no cause that
/// the role can name.
const GONE: Fault = (1011, "node disconnected");

/// How the node's socket came to the role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Came {
    /// By an upgrade of the road's: its `hello` offers the tokens of one leg,
    /// the rotation, the halt and the spares, and its silence is watched as a
    /// node's ([`super::lost`]).
    Upgraded,
    /// A carrier's, on a stream of the user's, which may be slow: it keeps
    /// the client's watch, which waits for a first Pong.
    Carried,
}

/// Join the node of `pair` on `stream`, and serve its socket until it ends.
pub async fn join<S>(mut stream: S, head: Request, pending: Vec<u8>, pair: Arc<Pair>, ssh: Arc<Ssh>, of: Of)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    let serial = ssh.pairs.serial();
    let claim = pair.lock().sockets.claim(serial, replaces(&head.target));
    match claim {
        Claim::Taken => {}
        // The age of the socket that holds the name, so that a node can tell
        // its own lost socket from another node.
        Claim::Held(age) => {
            let age = age.as_secs().to_string();
            let why = format!("reverse: a node holds this name; its socket is {age} s old");
            ssh.event_of(&of, &format!("refused 409 reverse: a node holds this name ({age} s)"));
            return answer(&mut stream, refusal(409, &why, &[(NODE_AGE_HEADER, age.as_str())])).await;
        }
        Claim::TooSoon(wait) => {
            let wait = wait.as_millis().div_ceil(1000).to_string();
            let why = format!("reverse: a node of this name was replaced a moment ago; ask again in {wait} s");
            ssh.event_of(&of, "refused 429 reverse: a node of this name was replaced a moment ago");
            return answer(&mut stream, refusal(429, &why, &[("Retry-After", wait.as_str())])).await;
        }
        Claim::Replaced(older, sessions) => {
            // The operators hear a node that went, and resume; the `1001` is
            // the older node's alone.
            let_go(sessions, GONE);
            // Before what waits for it: a frozen node takes none of it.
            if let Some(older) = older {
                older.abort(REPLACED.code, REPLACED.reason);
            }
            ssh.event_of(&of, "reverse node replaced");
        }
    }
    // The pair has the node's writer before the `101` goes out: a node is online at
    // its `101`, and an operator that comes at that moment finds it. What the pair
    // sends it meanwhile waits behind the `hello`.
    let (outbox, writer) = Outbox::unstarted(&ssh.pairs.writers);
    let joined = joined(&pair, serial, &outbox, greeting(&ssh, &pair, Came::Upgraded));
    // A client that takes no `101` holds its name, its operators and a planned stop
    // no longer than this.
    let answered = tokio::time::timeout(CLOSE_WAIT, stream.write_all(&server::switching(&key))).await;
    if !matches!(answered, Ok(Ok(()))) {
        detach(&pair, serial, None);
        return;
    }
    let session = Arc::new(super::outbox::session(stream, pending));
    // Until the node answered a Close, and before the writer can end: a planned stop
    // waits for it.
    let _live = ssh.pairs.live.counted();
    writer.write(session.clone());
    if !joined {
        // Stopped, expired or replaced before the upgrade was answered.
        let ended = pair.lock().ended;
        let why = match ended {
            true if ssh.pairs.is_stopped(&pair) => STOPPED.reason,
            true => "pair expired",
            false => REPLACED.reason,
        };
        outbox.close(1001, why);
        return;
    }
    socket(session, outbox, pair, ssh, serial, Came::Upgraded, of).await
}

/// Whether the upgrade of `target` asks to take the name of an older socket.
fn replaces(target: &str) -> bool {
    target.split_once('?').is_some_and(|(_, query)| query.split('&').any(|pair| pair == REPLACE))
}

/// Serve the node's socket on `session`, which came with no upgrade before
/// it: a carrier's, in the process of the carrier's client. It holds `pair`
/// at once, or is refused while a node holds it; then a task serves it as
/// [`join`] serves one.
pub fn carried<S>(session: Arc<RelaySession<S>>, pair: Arc<Pair>, ssh: Arc<Ssh>) -> Result<JoinHandle<()>, String>
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let serial = ssh.pairs.serial();
    {
        let mut state = pair.lock();
        if state.ended || state.sockets.node.is_some() {
            return Err("a node holds the carrier's role".into());
        }
        state.sockets.node = Some(NodeLink::new(serial, None));
    }
    let outbox = Outbox::start(session.clone(), ssh.pairs.writers.clone());
    if !joined(&pair, serial, &outbox, greeting(&ssh, &pair, Came::Carried)) {
        outbox.close(1001, "the carrier's role ended");
        return Err("the carrier's role ended".into());
    }
    // A carrier's legs take no token: its `hello` offers none.
    let of = Of::client(None).with_pair(&pair.name);
    let live = ssh.pairs.live.counted();
    Ok(tokio::spawn(async move {
        let _live = live;
        socket(session, outbox, pair, ssh, serial, Came::Carried, of).await
    }))
}

/// The `hello` to the node of `pair`, which came as `came` says.
fn greeting(ssh: &Ssh, pair: &Pair, came: Came) -> String {
    // A pair of a net has no token of one leg of its node's: the role could
    // not know whose it is.
    hello(came == Came::Upgraded, pair.net().is_none(), super::limits_of(ssh, pair))
}

/// Give the node's socket under `serial` its writer, unless the pair ended,
/// or another socket took its place, meanwhile. `hello` is the first frame that
/// waits for it: under the pair's lock, so that no `open` goes before it. A node
/// that joins a halted pair hears so at once, and one time.
fn joined(pair: &Pair, serial: u64, outbox: &Outbox, hello: String) -> bool {
    let mut guard = pair.lock();
    let state = &mut *guard;
    match state.sockets.node.as_mut() {
        Some(link) if link.serial == serial && !state.ended => {
            outbox.text(hello);
            if let Some(halt) = &state.sockets.halted {
                outbox.text(halt.frame());
            }
            link.outbox = Some(outbox.clone());
            true
        }
        _ => false,
    }
}

/// Serve the node's socket of `pair`, joined under `serial` with its writer
/// `outbox`, until it ends; `came` says how it came.
async fn socket<S>(
    session: Arc<RelaySession<S>>,
    outbox: Outbox,
    pair: Arc<Pair>,
    ssh: Arc<Ssh>,
    serial: u64,
    came: Came,
    of: Of,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    ssh.event_of(&of, "reverse node");

    let (mut frames, reader) = frames_of(session.clone());
    let watched = session.clone();
    let liveness = async move {
        match came {
            Came::Upgraded => super::lost::silent(&watched, super::lost::EVERY, super::lost::ALLOWED).await,
            Came::Carried => watched.watch_liveness(PING_EVERY, PINGS_ALLOWED).await.to_string(),
        }
    };
    tokio::pin!(liveness);
    // Why the link was lost, when it was: the role's line says it.
    let mut lost: Option<String> = None;
    let left = Duration::from_millis(pair.expires_ms().saturating_sub(now_ms()));
    let expiry = tokio::time::sleep(left);
    tokio::pin!(expiry);
    let (mut expired, mut cause): (bool, Option<Fault>) = (false, None);
    let mut closing: Option<Instant> = None;
    // A look at the sessions readied ahead, which a node may ask for.
    let mut ahead = tokio::time::interval(ssh.pairs.spacing().check);
    ahead.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let give_up = closing.map(|at| at + CLOSE_WAIT);
        tokio::select! {
            read = frames.recv() => match read {
                Some(Ok(f)) if cause.is_none() => {
                    let fault = match f.opcode {
                        frame::OPCODE_CLOSE => break,
                        // A newer socket has the name: this one's frames are
                        // for nobody.
                        _ if !pair.lock().sockets.holds(serial) => Ok(()),
                        frame::OPCODE_TEXT => control_frame(&pair, serial, &f.body, &ssh, &of),
                        frame::OPCODE_BINARY => data(&pair, serial, &outbox, f.body, &ssh, &of),
                        _ => Ok(()),
                    };
                    if let Err((code, why)) = fault {
                        ssh.event_of(&of, &format!("reverse node closed {code} {why}"));
                        // Before what waits: a node whose bytes broke the
                        // contract hears why at once.
                        outbox.abort(code, why);
                        cause = Some((code, why));
                        closing.get_or_insert_with(Instant::now);
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => break,
                Some(Ok(_)) => {}
                // A reset, or an end with no Close: the name is free now.
                Some(Err(e)) => {
                    // After the role's own Close, the end of the link is
                    // expected, not a loss.
                    if closing.is_none() {
                        lost = Some(pod_core::text::plain(&e.to_string()));
                    }
                    break;
                }
                None => break,
            },
            why = &mut liveness => {
                lost = Some(why);
                break;
            }
            () = &mut expiry, if !expired => {
                // A renewal moved the end: its new time is waited for.
                match renewed(&pair) {
                    Some(at) => expiry.as_mut().reset(at),
                    None => {
                        expired = true;
                        ssh.pairs.end(&pair.name, 1001, "pair expired");
                        ssh.event_of(&of, "reverse expired");
                    }
                }
            }
            () = outbox.ended(), if closing.is_none() => {
                // A write that failed: no Close of the node's comes, and to
                // wait for one would hold its name for nothing.
                if outbox.broke() {
                    // A write after the answer to the node's Close fails too.
                    if !session.close_sent() {
                        lost = Some("a write to the node failed".into());
                    }
                    break;
                }
                closing = Some(Instant::now());
            }
            () = sleep_until(give_up), if give_up.is_some() => break,
            _ = ahead.tick() => super::spares::keep(&pair, ssh.pairs.spacing()),
        }
    }
    reader.abort();
    detach(&pair, serial, cause);
    outbox.abort(1011, "socket error");
    if let Some(why) = lost {
        ssh.event_of(&of, &format!("reverse node lost: {why}"));
    }
    ssh.event_of(&of, "reverse node gone");
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// When the timer of `pair`'s expiry fires: the instant of its new end, when
/// a renewal moved it; `None` when it ends now. Read by the node's
/// socket and by each operator's leg.
pub(super) fn renewed(pair: &Pair) -> Option<Instant> {
    let left = pair.expires_ms().saturating_sub(now_ms());
    (left > 0).then(|| Instant::now() + Duration::from_millis(left))
}

/// The node's socket ended: its sessions end with it, each operator hearing
/// the cause when the role closed the node for one, else `1011 node
/// disconnected`, after what waits for it.
fn detach(pair: &Pair, serial: u64, cause: Option<Fault>) {
    let sessions = {
        let mut state = pair.lock();
        if !state.sockets.holds(serial) {
            return;
        }
        state.sockets.node = None;
        state.sockets.orphans()
    };
    let_go(sessions, cause.unwrap_or(GONE));
}

/// Close each operator of `sessions` with `why`, after what waits for it.
fn let_go(sessions: Vec<Session>, (code, why): Fault) {
    for session in sessions {
        session.operator.close(code, why);
    }
}

/// A text frame of the node: `ready`, `reject` or `close`, each with a
/// session's id.
fn control_frame(pair: &Pair, serial: u64, text: &[u8], ssh: &Ssh, of: &Of) -> Result<(), Fault> {
    if text.len() > CONTROL_FRAME_MAX {
        return Err((1009, "control frame byte cap"));
    }
    let message: Value = serde_json::from_slice(text).map_err(|_| (1003, "invalid control json"))?;
    let kind = message.get("type").and_then(Value::as_str).unwrap_or_default();
    // A token of one leg that the node registers, or withdraws.
    if kind == "token" && pair.net().is_none() {
        return register(pair, &message);
    }
    // The sessions that the node asks the role to ready ahead.
    if kind == super::spares::ASK {
        let want = super::spares::asked(pair, &message)?;
        ssh.event_of(of, &format!("reverse spares {want}"));
        return Ok(());
    }
    if !matches!(kind, "ready" | "reject" | "close") {
        return Err((1003, "unknown control type"));
    }
    let id = message.get("id").and_then(Value::as_str).map(|id| SessionId::parse(id.as_bytes()));
    let Some(Ok(id)) = id else { return Err((1003, "invalid session id")) };
    // The node's own words; the literal type when it sent none.
    let reason = message.get("reason").and_then(Value::as_str).filter(|r| !r.is_empty()).unwrap_or(kind).to_string();
    let mut state = pair.lock();
    if !state.sockets.holds(serial) {
        return Ok(());
    }
    // A session readied ahead, which no leg took.
    if state.sockets.spares.holds(&id) {
        super::spares::answered(&mut state, &id, kind);
        return Ok(());
    }
    let Some(session) = state.sockets.sessions.get_mut(&id) else {
        // A `reject` or a `close` of an id that the relay forgot is the race of
        // a teardown, and only that; a `ready` that crossed the relay's close
        // names an id that the relay gave.
        return if kind == "ready" { in_flight(&mut state.sockets, &id, 0, ssh, of) } else { Ok(()) };
    };
    if kind == "ready" {
        if !session.ready {
            session.ready = true;
            // On the operator's socket before any byte of the session.
            session.operator.text(super::ready(&id, super::limits_of(ssh, pair)));
            if let Some(answer) = session.answer.take() {
                let _ = answer.send(Answer::Ready);
            }
        }
        return Ok(());
    }
    let Some(session) = state.sockets.forget(&id) else { return Ok(()) };
    let node = state.sockets.node_outbox();
    drop(state);
    // The operator's bytes that wait for it are for an id that the node
    // ended.
    if let Some(node) = &node {
        node.drop_session(&id);
    }
    let shown = control::truncate_reason(&reason);
    if kind == "reject" {
        // The `reject` frame keeps the whole reason; the Close, its cut.
        if let Ok(reject) = control::reject(&id, &reason) {
            session.operator.text(String::from_utf8_lossy(&reject).into_owned());
        }
        session.operator.close(1011, &shown);
    } else {
        let code = if control::interrupted(&reason) { 1011 } else { 1000 };
        session.operator.close(code, &shown);
    }
    // The node hears the session's end too, as from the default relay once
    // the operator's leg closed.
    if let Some(node) = node {
        node.text_after(id, super::close(&id, None));
    }
    Ok(())
}

/// A node's `{"type":"token","digest":HEX,"expires":MS}`: a token of
/// one leg that an upgrade of its operators may take, by its SHA-256, until
/// MS, or withdrawn with an end that passed.
fn register(pair: &Pair, message: &Value) -> Result<(), Fault> {
    let digest = message.get("digest").and_then(Value::as_str);
    let expires = message.get("expires").and_then(Value::as_u64);
    match (digest, expires) {
        (Some(digest), Some(expires)) if pair.register_leg(digest, expires, now_ms()) => Ok(()),
        _ => Err((1003, "invalid token frame")),
    }
}

/// A binary frame of the node: the session's id, then its payload, for the
/// session's operator, in the buffer in which it came.
fn data(pair: &Pair, serial: u64, node: &Outbox, mut payload: Body, ssh: &Ssh, of: &Of) -> Result<(), Fault> {
    let (id, _) = decode_node_frame(&payload).map_err(|e| match e {
        CodecError::FrameTooShort { .. } | CodecError::FrameTooLong { .. } => (1009, "bad multiplex frame"),
        _ => (1003, "bad multiplex id"),
    })?;
    payload.skip(SESSION_ID_LEN);
    let mut state = pair.lock();
    if !state.sockets.holds(serial) {
        return Ok(());
    }
    // A spare's bytes before a leg took it, which that leg reads.
    if state.sockets.spares.holds(&id) {
        return super::spares::data(&mut state, node, &id, payload);
    }
    let Some(session) = state.sockets.sessions.get_mut(&id) else {
        return in_flight(&mut state.sockets, &id, payload.len(), ssh, of);
    };
    if !session.ready {
        return Err((1003, "data before ready"));
    }
    if payload.is_empty() {
        return Ok(());
    }
    session.bytes += payload.len() as u64;
    if session.bytes > pair.session_bytes {
        let session = state.sockets.forget(&id);
        drop(state);
        if let Some(session) = session {
            session.operator.close(1009, "session byte cap");
        }
        node.text_after(id, close(&id, Some("session byte cap")));
        return Ok(());
    }
    if session.operator.binary_or_full(payload).is_err() {
        // The operator reads too slowly: its session ends, the frame is
        // dropped, and the node's socket, which carries each other session,
        // goes on.
        let session = state.sockets.forget(&id);
        drop(state);
        if let Some(session) = session {
            session.operator.abort(1011, "relay backpressure");
        }
        node.text_after(id, close(&id, Some("relay backpressure")));
        ssh.event_of(of, "reverse backpressure");
    }
    Ok(())
}

/// A frame of `id`, which no session has: dropped when the relay gave the id on
/// this socket, else the fault of an id that a node made up.
fn in_flight(link: &mut Link, id: &SessionId, bytes: usize, ssh: &Ssh, of: &Of) -> Result<(), Fault> {
    let Some(says) = link.in_flight(id) else { return Err((1003, "unknown session id")) };
    if says {
        ssh.event_of(of, &format!("reverse in flight: a frame of a closed session dropped ({bytes} bytes)"));
    }
    Ok(())
}

#[cfg(test)]
#[path = "node_tests.rs"]
mod tests;
