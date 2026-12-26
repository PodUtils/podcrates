//! An operator's socket at `/v1/connect/<name>`: one session to the
//! pair's node. The role gives the session its id, sends the node `open`,
//! and the operator `ready` once the node readied it; after that the
//! operator's binary frames are the payload alone, with no framing, and the
//! role puts the id before each for the node. A text frame of the operator
//! closes its socket with `1003`. A leg that a
//! token of one leg opened tells the node which one, before its `open`.
//! A leg takes a session that the node readied ahead first, where
//! the node asked for them, with no `open` (`super::spares`).

use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::Request;
use pod_relay::reverse::framing::legs::encode_node_frame;
use pod_relay::reverse::framing::{OPERATOR_PAYLOAD_MAX, SessionId};
use pod_relay_core::ssh::nets::{GONE, GONE_CODE};
use pod_relay_core::ssh::said::Of;
use pod_ws::frame;
use pod_ws::server;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio::time::Instant;

use super::link::Pair;
use super::outbox::{Outbox, frames_of};
use super::{CLOSE_WAIT, OPEN_WAIT, PING_EVERY, PINGS_ALLOWED, close, new_id, open};
use crate::ssh::request::answer;
use crate::ssh::{Ssh, now_ms};

/// Where a session stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// `open` went to the node, which has not answered.
    Opening,
    Ready,
    /// The role or the node closed it: what waits goes out, then the Close.
    Closing,
}

/// The token that an operator's upgrade took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Took {
    /// The pair's connect token, or none, for a leg of the road's own.
    Pair,
    /// The token of one leg of this digest, which the node registered: the
    /// node hears it before the session's `open`, and registers the next.
    Leg([u8; 32]),
    /// A token that the member of this key drew: the leg ends when the key
    /// leaves the net.
    Member([u8; 32]),
}

/// Join an operator of `pair` on `stream`, and carry its session until it
/// ends; `took`, the token that its upgrade took;
/// its lines are `of`'s, its client and pair.
pub async fn join<S>(mut stream: S, head: Request, pending: Vec<u8>, pair: Arc<Pair>, ssh: Arc<Ssh>, took: Took, of: Of)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let key = match server::check_upgrade(&head) {
        Ok(key) => key,
        Err(refused) => return answer(&mut stream, refused.answer()).await,
    };
    if stream.write_all(&server::switching(&key)).await.is_err() {
        return;
    }
    leg_spent(Arc::new(super::outbox::session(stream, pending)), pair, ssh, took, of).await
}

/// The session of an operator of the road's own, after an upgrade that took
/// no token of one leg: a published name's leg, whose far end the road
/// carries in its process.
pub(crate) async fn leg_of<S>(session: Arc<RelaySession<S>>, pair: Arc<Pair>, ssh: Arc<Ssh>, of: Of)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    leg_spent(session, pair, ssh, Took::Pair, of).await
}

/// The session of an operator after its upgrade, which took `took`.
async fn leg_spent<S>(session: Arc<RelaySession<S>>, pair: Arc<Pair>, ssh: Arc<Ssh>, took: Took, of: Of)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    // Until the operator answered a Close: a planned stop waits for it.
    let _live = ssh.pairs.live.counted();
    let outbox = Outbox::to_operator(session.clone(), ssh.pairs.writers.clone(), ssh.pairs.queues.clone());
    let Some(id) = new_id() else {
        outbox.close(1011, "socket error");
        return;
    };
    let (told, answered) = oneshot::channel();
    // A session that the node readied ahead, else a new one.
    let (id, node, spare) = match super::spares::admit(&pair, &outbox, id, told, super::limits_of(&ssh, &pair)) {
        Ok(admitted) => admitted,
        // No node, or no room on it: the `open` could not be queued.
        Err(why) => {
            outbox.close(1011, why);
            let _ = tokio::time::timeout(CLOSE_WAIT, outbox.ended()).await;
            return;
        }
    };
    match took {
        Took::Pair => {}
        Took::Leg(digest) => node.text(super::spent(&digest)),
        Took::Member(key) => {
            if let Some(session) = pair.lock().sockets.sessions.get_mut(&id) {
                session.by = Some(key);
            }
            // The session is in the table with its key: a list that comes from
            // here on finds it, and one that came before is seen here.
            if !crate::ssh::nets::stays(&ssh, &pair, &key) {
                pair.lock().sockets.forget(&id);
                if spare {
                    node.text(close(&id, Some(GONE)));
                }
                outbox.abort(GONE_CODE, GONE);
                let _ = tokio::time::timeout(CLOSE_WAIT, outbox.ended()).await;
                return;
            }
        }
    }
    // A spare's `ready` went to the operator already, before its bytes.
    if !spare {
        crate::ssh::nets::open_unless_gone(&pair, &node, &id, open(&id));
    }
    ssh.event_of(&of, if spare { "reverse spare taken" } else { "reverse open" });
    // The spare that the take used, or one more for a leg that found none.
    super::spares::refill(&pair);

    let (mut frames, reader) = frames_of(session.clone());
    let liveness = session.watch_liveness(PING_EVERY, PINGS_ALLOWED);
    tokio::pin!(liveness);
    let left = Duration::from_millis(pair.expires_ms().saturating_sub(now_ms()));
    let expiry = tokio::time::sleep(left);
    tokio::pin!(expiry);
    let open_by = tokio::time::sleep(OPEN_WAIT);
    tokio::pin!(open_by);
    tokio::pin!(answered);
    let mut phase = if spare { Phase::Ready } else { Phase::Opening };
    let mut closing: Option<Instant> = None;
    let mut expired = false;
    loop {
        let give_up = closing.map(|at| at + CLOSE_WAIT);
        tokio::select! {
            read = frames.recv() => match read {
                Some(Ok(f)) if f.opcode == frame::OPCODE_CLOSE => break,
                Some(Ok(_)) if phase == Phase::Closing => {}
                Some(Ok(f)) if f.opcode == frame::OPCODE_TEXT => {
                    // The operator's leg is binary alone.
                    end(&pair, &id, &outbox, (1003, "binary frames required"));
                    phase = Phase::Closing;
                }
                // The node's `ready` went to the operator, under the pair's
                // lock, before this loop heard the answer: an operator that
                // writes at once is in time, and its bytes are the session's.
                Some(Ok(f)) if f.opcode == frame::OPCODE_BINARY && phase == Phase::Opening && readied(&pair, &id) => {
                    phase = Phase::Ready;
                    if let Err(why) = carry(&pair, &id, &f.payload).await {
                        end(&pair, &id, &outbox, why);
                        phase = Phase::Closing;
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_BINARY && phase == Phase::Opening => {
                    if !f.payload.is_empty() {
                        end(&pair, &id, &outbox, (1008, "wait for ready"));
                        phase = Phase::Closing;
                    }
                }
                Some(Ok(f)) if f.opcode == frame::OPCODE_BINARY => {
                    if let Err(why) = carry(&pair, &id, &f.payload).await {
                        end(&pair, &id, &outbox, why);
                        phase = Phase::Closing;
                    }
                }
                Some(Ok(_)) => {}
                // The link was lost, not closed.
                _ => break,
            },
            answer = &mut answered, if phase == Phase::Opening => {
                // `Ok`: the node readied it, and the operator heard `ready`
                // first; `Err`: the node refused it, or went away, and the
                // operator hears why.
                phase = if answer.is_ok() { Phase::Ready } else { Phase::Closing };
            }
            () = &mut open_by, if phase == Phase::Opening => {
                end(&pair, &id, &outbox, (1013, "node open timeout"));
                phase = Phase::Closing;
            }
            _ = &mut liveness => break,
            () = &mut expiry, if !expired => {
                // A renewal moved the end: its new time is waited for.
                match super::node::renewed(&pair) {
                    Some(at) => expiry.as_mut().reset(at),
                    None => {
                        expired = true;
                        ssh.pairs.end(&pair.name, 1001, "pair expired");
                        phase = Phase::Closing;
                    }
                }
            }
            () = outbox.ended(), if closing.is_none() => {
                closing = Some(Instant::now());
                phase = Phase::Closing;
            }
            () = sleep_until(give_up), if give_up.is_some() => break,
        }
    }
    reader.abort();
    // The node hears of the end at once, unless the session ended there.
    let (gone, node) = {
        let mut state = pair.lock();
        (state.sockets.forget(&id).is_some(), state.sockets.node_outbox())
    };
    if let (true, Some(node)) = (gone, node) {
        // After the session's last bytes.
        node.text_after(id, close(&id, None));
    }
    outbox.abort(1011, "socket error");
}

async fn sleep_until(at: Option<Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

/// Whether the node readied session `id`, and so the operator heard its
/// `ready`.
fn readied(pair: &Pair, id: &SessionId) -> bool {
    pair.lock().sockets.sessions.get(id).is_some_and(|session| session.ready)
}

/// End the session for `why`: the node hears `close {id}` with the reason,
/// and the operator the Close.
fn end(pair: &Pair, id: &SessionId, operator: &Outbox, why: (u16, &str)) {
    let (session, node) = {
        let mut state = pair.lock();
        (state.sockets.forget(id), state.sockets.node_outbox())
    };
    if let (Some(_), Some(node)) = (session, node) {
        node.text_after(*id, close(id, Some(why.1)));
    }
    operator.close(why.0, why.1);
}

/// One frame of the operator's payload, to the node with the session's id.
/// The node is the receiver of each session, so the role waits for room in
/// its queue rather than lose a session's bytes: a slow node slows its
/// operators, and no queue for it passes the bound. The wait is in the
/// session's own line, a turn each.
async fn carry(pair: &Pair, id: &SessionId, payload: &[u8]) -> Result<(), (u16, &'static str)> {
    if payload.is_empty() {
        return Ok(());
    }
    if payload.len() > OPERATOR_PAYLOAD_MAX {
        return Err((1009, "frame byte cap"));
    }
    let node = {
        let mut guard = pair.lock();
        let state = &mut *guard;
        let Some(session) = state.sockets.sessions.get_mut(id) else {
            // The node or the role ended it already: its Close is on its way.
            return Ok(());
        };
        session.bytes += payload.len() as u64;
        if session.bytes > pair.session_bytes {
            return Err((1009, "session byte cap"));
        }
        state.sockets.node_outbox()
    };
    let Some(node) = node else { return Err((1011, "node offline")) };
    let frame = encode_node_frame(id, payload).map_err(|_| (1009, "frame byte cap"))?;
    // A node gone in the wait closes this session with its cause.
    let _ = node.binary_waiting(*id, frame).await;
    Ok(())
}
