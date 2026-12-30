//! A node's channel held for the binary that takes its place
//! (podssh T-668). Each channel's task above the resumable layer registers a
//! [`Hold`] by the layer's id of its session ([`Holds::holding`]); a
//! handover asks it, reads what the channel still writes for the layer
//! meanwhile, so that no write of the channel waits on a layer that no
//! longer reads, and takes the channel's state and its target once both
//! directions stopped between two messages. The next binary carries the
//! channel on from that state ([`resume`]), so the operator's end, which
//! never knew, goes on.
//!
//! The holds of a node are a value of the caller ([`Holds`], in
//! [`crate::ends::Node::holds`]), not a process registry.
//!
//! The channel keeps its target whole while it runs. Only a move takes the
//! socket out of it: a tokio `TcpStream` or a `Prefixed` one here, and each
//! other kind by a [`Taker`] of the crate that knows it
//! ([`Holds::take_with`]).

mod resume;
mod socket;
pub mod state;

use std::any::Any;
use std::collections::HashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, DuplexStream};
use tokio::sync::{Notify, oneshot};

use crate::channel::{Carried, Channel, Held, Start};
use crate::ends::door::{self, Seat};
use crate::legs::Lease;
use pod_identity::PublicKey;
use pod_session::SessionId;
use pod_session::handover::{Moved, Moving};
pub use resume::resume;
pub use socket::{Socket, Taker, tcp, unprefixed};
pub use state::{ChannelState, Stay};

/// How long a channel has to stop between two messages: its write to the
/// target ends first, which a target that reads nothing holds.
pub const HOLD_LIMIT: Duration = Duration::from_secs(10);

/// What a held channel gives the handover: its state, its target, and the
/// lease of its tokens, which goes into the state once the target moved: a
/// session that does not move withdraws them.
struct Taken {
    state: ChannelState,
    target: Box<dyn Any + Send>,
    lease: Option<Lease>,
}

/// The way of a held channel to the handover that asked.
#[derive(Default)]
enum Reply {
    /// No handover asked, or it has its answer.
    #[default]
    None,
    Waits(oneshot::Sender<Taken>),
    /// The channel's task ended: a handover that asks now hears so at once.
    Gone,
}

/// The meeting of a channel's task and a handover.
#[derive(Default)]
pub struct Hold {
    asked: AtomicBool,
    wake: Notify,
    reply: Mutex<Reply>,
}

impl Hold {
    fn ask(&self, reply: oneshot::Sender<Taken>) {
        {
            let mut held = lock(&self.reply);
            if !matches!(*held, Reply::Gone) {
                *held = Reply::Waits(reply);
            }
        }
        self.asked.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
    }

    /// The reply that a handover waits for, taken once.
    fn reply(&self) -> Option<oneshot::Sender<Taken>> {
        match std::mem::take(&mut *lock(&self.reply)) {
            Reply::Waits(reply) => Some(reply),
            Reply::None | Reply::Gone => None,
        }
    }

    /// Whether a handover asked.
    pub fn is_asked(&self) -> bool {
        self.asked.load(Ordering::SeqCst)
    }

    async fn asked(&self) {
        loop {
            // Asked for before the look, so that a notice between the two
            // is not missed.
            let woken = self.wake.notified();
            if self.is_asked() {
                return;
            }
            woken.await;
        }
    }
}

/// Once `hold` is asked; never with none.
pub async fn held(hold: Option<&Hold>) {
    match hold {
        Some(hold) => hold.asked().await,
        None => std::future::pending().await,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The holds of the channels of one node, by the layer's id of their
/// session: a handover finds each channel here. One for each node: its
/// roads share it, and the move of each target asks it
/// ([`Holds::move_out`]).
#[derive(Default)]
pub struct Holds {
    by_id: Mutex<HashMap<SessionId, Arc<Hold>>>,
    /// The takers of the targets of other crates, in their order.
    takers: Mutex<Vec<Taker>>,
}

impl Holds {
    /// A new hold of the session `id`, in the place of one before it.
    fn register(&self, id: SessionId) -> Arc<Hold> {
        let hold = Arc::new(Hold::default());
        lock(&self.by_id).insert(id, hold.clone());
        hold
    }

    /// `taker` takes the socket out of each target of its kind at a move
    /// ([`Holds::move_out`]), after the takers before it. A taker given
    /// again stays one.
    pub fn take_with(&self, taker: Taker) {
        let mut takers = lock(&self.takers);
        if !takers.iter().any(|had| std::ptr::fn_addr_eq(*had, taker)) {
            takers.push(taker);
        }
    }

    /// The socket of `target`, for the next binary: this crate's taker
    /// first, then each one given.
    fn socket_of(&self, target: Box<dyn Any + Send>) -> Result<std::net::TcpStream, String> {
        let takers = lock(&self.takers).clone();
        let mut target = target;
        for taker in std::iter::once(socket::own as Taker).chain(takers) {
            match taker(target) {
                Socket::Moved(socket) => return Ok(socket),
                Socket::Refused(why) => return Err(why),
                Socket::Other(other) => target = other,
            }
        }
        Err(socket::NO_TAKER.to_string())
    }

    /// How many channels hold now.
    pub fn len(&self) -> usize {
        lock(&self.by_id).len()
    }

    /// Whether no channel holds now.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `task`, the channel's task of a session that the layer opens now,
    /// with a hold that a handover finds by the layer's id of the session;
    /// as it is where no layer opens it. Call it where the task is spawned,
    /// inside the layer's opening of the target
    /// (`pod_session::handover::scope`).
    pub fn holding<F>(self: &Arc<Self>, task: F) -> impl Future<Output = ()> + use<F>
    where
        F: Future<Output = ()>,
    {
        let held = pod_session::handover::current().map(|id| (self.clone(), id, self.register(id)));
        async move {
            match held {
                Some((holds, id, hold)) => scoped(holds, id, hold, task).await,
                None => task.await,
            }
        }
    }

    /// The move of the layer's side of a session's pipe to its channel: the
    /// channel stops between two messages, and moves with the socket of its
    /// target, which a taker gives ([`Holds::take_with`]). One that runs no
    /// channel of these holds (a pipe that copies a target as it is), and
    /// one whose target has no socket that can move, do not. The orphan rule keeps pod-session's `Movable`
    /// from tokio's `DuplexStream`: the caller gives this function to
    /// `Keeper::hand_over_with`, or to a `Movable` of its own.
    pub fn move_out(self: &Arc<Self>, pipe: DuplexStream, id: SessionId) -> Moving {
        let holds = self.clone();
        Box::pin(async move {
            let hold = lock(&holds.by_id).remove(&id).ok_or("no channel above its target can stop in this process")?;
            let (reply, taken) = oneshot::channel();
            hold.ask(reply);
            let (mut pipe, mut to_layer) = (pipe, Vec::new());
            let mut buf = vec![0u8; 64 * 1024];
            let waited = tokio::time::timeout(HOLD_LIMIT, async {
                tokio::pin!(taken);
                loop {
                    tokio::select! {
                        taken = &mut taken => return taken.ok(),
                        read = pipe.read(&mut buf) => match read {
                            Ok(n) if n > 0 => to_layer.extend_from_slice(&buf[..n]),
                            // The channel ended: its answer, if it gave one.
                            _ => return (&mut taken).await.ok(),
                        },
                    }
                }
            })
            .await;
            let Taken { mut state, target, lease } = match waited {
                Ok(Some(taken)) => taken,
                // Its own end, or the node's door, came first.
                Ok(None) => return Err("its channel ended before it could move".to_string()),
                Err(_) => {
                    let limit = HOLD_LIMIT.as_secs();
                    return Err(format!("its channel did not stop between two messages within {limit} s"));
                }
            };
            // What the channel wrote before its answer came.
            drain(&mut pipe, &mut to_layer).await;
            state.to_layer = to_layer;
            let socket = holds.socket_of(target)?;
            state.lease = lease.map(Lease::hand_over);
            Ok(Moved { socket, channel: Some(state.encode()) })
        })
    }
}

tokio::task_local! {
    /// The hold of the channel that runs in this task.
    static HOLD: Arc<Hold>;
}

/// The hold of the channel's task that runs now, if one.
pub fn current() -> Option<Arc<Hold>> {
    HOLD.try_with(Arc::clone).ok()
}

/// The hold of a task leaves its holds with the task, and its reply with
/// it, so that a handover that asks a task that ended learns so at once.
struct Gone {
    holds: Arc<Holds>,
    id: SessionId,
    hold: Arc<Hold>,
}

impl Drop for Gone {
    fn drop(&mut self) {
        let mut by_id = lock(&self.holds.by_id);
        if by_id.get(&self.id).is_some_and(|hold| Arc::ptr_eq(hold, &self.hold)) {
            by_id.remove(&self.id);
        }
        drop(by_id);
        *lock(&self.hold.reply) = Reply::Gone;
    }
}

/// Run `task`, the channel's task of a session, with `hold`.
async fn scoped<F: Future<Output = ()>>(holds: Arc<Holds>, id: SessionId, hold: Arc<Hold>, task: F) {
    let _gone = Gone { holds, id, hold: hold.clone() };
    HOLD.scope(hold, task).await
}

/// After a node's carry stopped for a handover: the bytes that the
/// layer had written and the channel not read go with the bytes cut short,
/// and the state and the target to the handover that asked. Nothing is
/// closed: the target is the next binary's. A change of the door from here on
/// is not lost: the next binary asks its admission as it takes the session.
async fn give<L, A>(hold: &Hold, held: Held<L, A>, session: Session)
where
    L: AsyncRead + Unpin,
    A: Send + 'static,
{
    let Session { peer, lease, seat, .. } = session;
    let Held { mut transport, app, sent, received, mut start, keys, net } = held;
    // A channel with no keys of its own (an operator's) cannot move: the
    // handover learns so at once.
    let Some(keys) = keys else {
        drop(hold.reply());
        return;
    };
    drain(&mut transport, &mut start.unread).await;
    let state = ChannelState {
        keys,
        sent,
        received,
        out_ended: start.out_ended,
        in_ended: start.in_ended,
        unread: std::mem::take(&mut start.unread),
        to_layer: Vec::new(),
        peer: peer.0,
        net: net.is_some(),
        lease: None,
        stay: seat.stay,
    };
    let taken = Taken { state, target: Box::new(app), lease };
    if let Some(reply) = hold.reply() {
        let _ = reply.send(taken);
    }
}

/// What waits in `pipe` now, read to `out` with no wait.
async fn drain<R: AsyncRead + Unpin>(pipe: &mut R, out: &mut Vec<u8>) {
    let mut buf = vec![0u8; 64 * 1024];
    while let Ok(Ok(n)) = tokio::time::timeout(Duration::ZERO, pipe.read(&mut buf)).await {
        if n == 0 {
            return;
        }
        out.extend_from_slice(&buf[..n]);
    }
}

/// A session of a node past its verdict, beside its channel and its target.
pub(crate) struct Session {
    pub peer: PublicKey,
    pub lease: Option<Lease>,
    pub seat: Seat,
    pub events: Arc<dyn pod_core::Events>,
}

impl Session {
    /// Carry `channel` above `target` to its end, until the node's door lets
    /// the session in no more, or until `hold` is asked: an event for an
    /// error and for the door's no, and for a hold, the state to the
    /// handover.
    pub(crate) async fn carry<L, A>(mut self, channel: Channel<L>, target: A, hold: Option<&Hold>, start: Start)
    where
        L: AsyncRead + AsyncWrite + Unpin,
        A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let carried = tokio::select! {
            // The door first, so that a session that a handover and a no
            // reach together ends here.
            biased;
            why = self.seat.lost() => Err(why),
            carried = channel.carry_held(target, hold, start) => Ok(carried),
        };
        // The carry is gone here, and with it the target and the pipe to the
        // layer, unless a hold gave them back.
        match (carried, hold) {
            (Err(why), _) => self.events.event(door::shut(self.peer, &why)),
            (Ok(Ok(Carried::Held(held))), Some(hold)) => give(hold, held, self).await,
            (Ok(Ok(_)), _) => {}
            (Ok(Err(e)), _) => {
                self.events.event(crate::ends::ended(format!("the session of {} ended: {e}", self.peer)));
            }
        }
    }
}

/// The channel of `held` again, for a carry that goes on in this process.
pub(crate) fn again<L: AsyncRead + AsyncWrite + Unpin>(
    transport: L,
    state: &ChannelState,
) -> Result<Channel<L>, String> {
    let transport_state = state::transport_of(&state.keys)?;
    Ok(Channel::restored(transport, transport_state, (state.sent, state.received), state.keys.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A handover that found the hold just before the channel's task ended
    /// asks after it: nobody can answer, so it must not wait.
    #[tokio::test(start_paused = true)]
    async fn a_handover_that_asks_a_channel_that_ended_hears_so_at_once() {
        let (holds, id) = (Arc::new(Holds::default()), SessionId([1; 16]));
        let hold = holds.register(id);
        scoped(holds.clone(), id, hold.clone(), async {}).await;
        let (reply, taken) = oneshot::channel();
        hold.ask(reply);
        let heard = tokio::time::timeout(HOLD_LIMIT, taken).await;
        assert!(matches!(heard, Ok(Err(_))), "the handover waits for a task that ended");
        assert!(holds.is_empty());
    }
}
