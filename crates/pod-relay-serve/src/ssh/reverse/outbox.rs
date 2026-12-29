//! One reverse socket's writer: the only task that writes to the
//! socket, so that frames keep their order and a `ready` goes before the
//! session's first byte. What waits for it is counted against a bound for a
//! slow receiver (the contract's row `1011 relay backpressure`): a sender to
//! an operator gets a refusal past the bound of the operators' queues
//! (`super::queues`), a sender to a node waits for room in 1 MiB
//! (`super::node`, `super::operator`). Text goes first; binary frames
//! wait in a line for each session, a turn each, so that one session's
//! backlog to a node delays no other session's bytes
//! (`pod_relay::reverse::fair`), and a session's `close` goes after its
//! bytes.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::reverse::SessionId;
use pod_relay::reverse::fair::{Fair, Refused, Turn};
use pod_relay_core::contract::ssh::reverse::{CONTROL_FRAME_MAX, NODE_FRAME_MAX, OPERATOR_PAYLOAD_MAX};
use pod_ws::frame::{self, FORWARD_MAX_FRAME};
use pod_ws::session::{Message, RelaySession};
use pod_ws::{Body, Limits, SessionError};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;

use super::queues::{Queues, Room};

/// The contract's bound for a slow receiver. It is the queue of a node, whose
/// senders wait for room, and the least queue of an operator: past an
/// operator's, `1011 relay backpressure`, and the frame that would pass it is
/// dropped.
pub const BOUND: usize = 1 << 20;

/// The most bytes of text that wait for one socket. Control is small, so a
/// socket with more reads nothing, or asks for more than it reads: it gets
/// `1011 relay backpressure`.
pub const TEXT_MOST: usize = 256 * 1024;

/// The bytes of one text that waits, counted until it went out or was dropped.
struct Waits(Arc<AtomicUsize>, usize);

impl Drop for Waits {
    fn drop(&mut self) {
        self.0.fetch_sub(self.1, Ordering::SeqCst);
    }
}

/// A queued write ahead of the sessions' lines: a text frame, or the Close,
/// which goes once each line has gone out.
enum Item {
    Text(String, Waits),
    Close(u16, String),
}

/// A piece of a session's line: a binary frame, which holds its room until
/// it is written, or the text that ends the session after its bytes.
enum Piece {
    /// The frame, and its room in the queues of all operators, to an operator.
    Binary(Body, Option<Room>),
    Text(String, Waits),
}

/// A session's line: its id on a node's socket; an operator's socket
/// carries one session, in one line.
type Line = Option<SessionId>;

/// What the writer takes next.
enum Next {
    Abort,
    Item(Option<Item>),
    Turn(Option<Turn<Line, Piece>>),
}

/// A Close that goes before what waits: the frames queued are dropped.
#[derive(Default)]
struct Abort {
    with: Mutex<Option<(u16, String)>>,
    now: Notify,
}

impl Abort {
    fn take(&self) -> Option<(u16, String)> {
        self.with.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

/// The frame did not fit: the receiver is slow, or its socket ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full;

/// The socket ended: nothing more is written to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone;

/// How many writers run, so that a planned stop waits for each Close to go
/// out; a second count, of the sockets' own tasks, waits for each
/// peer's answer to it ([`Writers::counted`]).
#[derive(Default)]
pub struct Writers {
    running: AtomicUsize,
    idle: Notify,
}

/// One task counted in its [`Writers`] while it lives.
pub struct Counted(Arc<Writers>);

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.leave();
    }
}

impl Writers {
    fn join(&self) {
        self.running.fetch_add(1, Ordering::SeqCst);
    }

    fn leave(&self) {
        if self.running.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.idle.notify_waiters();
        }
    }

    /// Count the caller's task until the guard ends: a socket's, which
    /// ends at its peer's Close, or [`super::CLOSE_WAIT`] after its own.
    pub fn counted(self: &Arc<Self>) -> Counted {
        self.join();
        Counted(self.clone())
    }

    /// The tasks that run now.
    pub fn running(&self) -> usize {
        self.running.load(Ordering::SeqCst)
    }

    /// Until no writer runs, or `limit`: whether each ended.
    pub async fn settled(&self, limit: Duration) -> bool {
        let wait = async {
            loop {
                let idle = self.idle.notified();
                if self.running.load(Ordering::SeqCst) == 0 {
                    return;
                }
                idle.await;
            }
        };
        tokio::time::timeout(limit, wait).await.is_ok()
    }
}

/// The writer of one socket, cheap to clone.
#[derive(Clone)]
pub struct Outbox {
    tx: mpsc::UnboundedSender<Item>,
    lines: Fair<Line, Piece>,
    /// The queues of all operators, for an operator's socket.
    queues: Option<Arc<Queues>>,
    /// The bytes of the texts that wait, [`TEXT_MOST`] at most.
    texts: Arc<AtomicUsize>,
    abort: Arc<Abort>,
    done: watch::Receiver<bool>,
    /// A write failed: the socket is dead, and no Close of its peer's comes.
    broken: Arc<AtomicBool>,
}

/// The writer of an [`Outbox`] before its socket takes a frame: what the outbox
/// gets waits until [`Unstarted::write`]. With a drop the outbox ends as with a
/// socket that is gone.
pub struct Unstarted {
    rx: mpsc::UnboundedReceiver<Item>,
    lines: Fair<Line, Piece>,
    abort: Arc<Abort>,
    broken: Arc<AtomicBool>,
    ended: watch::Sender<bool>,
    /// Counted until it ended, so that a planned stop waits for what it holds.
    _running: Counted,
}

impl Drop for Unstarted {
    fn drop(&mut self) {
        // A sender that waits for room learns that none comes.
        self.lines.shut();
        self.rx.close();
        let _ = self.ended.send(true);
    }
}

impl Unstarted {
    /// Write to `session` from now on, in a task of its own.
    pub fn write<S>(mut self, session: Arc<RelaySession<S>>)
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        tokio::spawn(async move {
            // The Close asked for, which goes once each line went out; `None`
            // inside when each sender is gone, which ends with no Close.
            let mut closing: Option<Option<(u16, String)>> = None;
            loop {
                let next = tokio::select! {
                    biased;
                    () = self.abort.now.notified() => Next::Abort,
                    item = self.rx.recv(), if closing.is_none() => Next::Item(item),
                    turn = self.lines.next() => Next::Turn(turn),
                };
                // An abort that came while a frame went out goes now.
                if let Some((code, why)) = self.abort.take() {
                    let _ = session.send_close(code, &why).await;
                    return;
                }
                let sent = match next {
                    Next::Abort => return,
                    Next::Item(Some(Item::Text(text, _waits))) => session.send_text(&text).await,
                    // No frame joins a line now; what they hold goes first.
                    Next::Item(Some(Item::Close(code, why))) => {
                        closing = Some(Some((code, why)));
                        self.lines.shut();
                        continue;
                    }
                    Next::Item(None) => {
                        closing = Some(None);
                        self.lines.shut();
                        continue;
                    }
                    Next::Turn(Some(turn)) => {
                        let sent = match turn.piece {
                            Piece::Binary(frame, _room) => session.send_body(frame).await,
                            Piece::Text(text, _waits) => session.send_text(&text).await,
                        };
                        drop(turn.slot);
                        sent
                    }
                    Next::Turn(None) => {
                        if let Some(Some((code, why))) = closing.take() {
                            let _ = session.send_close(code, &why).await;
                        }
                        return;
                    }
                };
                if sent.is_err() {
                    // Said before `ended`, so that its watcher reads it.
                    self.broken.store(true, Ordering::SeqCst);
                    return;
                }
            }
        });
    }
}

impl Outbox {
    /// Start the writer of `session`, counted in `writers`: a node's, whose
    /// queue is [`BOUND`].
    pub fn start<S>(session: Arc<RelaySession<S>>, writers: Arc<Writers>) -> Outbox
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (outbox, writer) = Outbox::with(&writers, None);
        writer.write(session);
        outbox
    }

    /// Start the writer of an operator's `session`, counted in `writers`,
    /// whose queue is one of `queues`.
    pub fn to_operator<S>(session: Arc<RelaySession<S>>, writers: Arc<Writers>, queues: Arc<Queues>) -> Outbox
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let (outbox, writer) = Outbox::with(&writers, Some(queues));
        writer.write(session);
        outbox
    }

    /// The queue of a node whose socket takes no frame yet, and its writer,
    /// counted in `writers`.
    pub fn unstarted(writers: &Arc<Writers>) -> (Outbox, Unstarted) {
        Outbox::with(writers, None)
    }

    fn with(writers: &Arc<Writers>, queues: Option<Arc<Queues>>) -> (Outbox, Unstarted) {
        let (tx, rx) = mpsc::unbounded_channel::<Item>();
        // Each line may hold the whole bound, as one session did before;
        // a line that holds nothing takes one frame past it.
        let bound = queues.as_ref().map_or(BOUND, |queues| queues.one());
        let lines = Fair::new(bound, bound);
        let abort = Arc::new(Abort::default());
        let (ended, done) = watch::channel(false);
        let broken = Arc::new(AtomicBool::new(false));
        let writer = Unstarted {
            rx,
            lines: lines.clone(),
            abort: abort.clone(),
            broken: broken.clone(),
            ended,
            _running: writers.counted(),
        };
        (Outbox { tx, lines, queues, texts: Arc::default(), abort, done, broken }, writer)
    }
    /// The place of a text of `len` bytes. With no room, the socket ends.
    fn wait(&self, len: usize) -> Option<Waits> {
        let before = self.texts.fetch_add(len, Ordering::SeqCst);
        let waits = Waits(self.texts.clone(), len);
        if before + len > TEXT_MOST {
            self.abort(1011, "relay backpressure");
            return None;
        }
        Some(waits)
    }

    /// A text frame, before the sessions' bytes that wait. It never waits for
    /// room: past [`TEXT_MOST`], the socket ends.
    pub fn text(&self, text: String) {
        if let Some(waits) = self.wait(text.len()) {
            let _ = self.tx.send(Item::Text(text, waits));
        }
    }

    /// A text frame that ends session `id`, after the bytes of `id` that
    /// wait, and before the Close: a node hears a session's last bytes before
    /// its `close`.
    pub fn text_after(&self, id: SessionId, text: String) {
        if let Some(waits) = self.wait(text.len()) {
            let _ = self.lines.push_last(Some(id), Piece::Text(text, waits));
        }
    }

    /// A binary frame of session `id` for a receiver that its senders wait
    /// for: the node, whose one socket carries each session, a turn each.
    pub async fn binary_waiting(&self, id: SessionId, frame: impl Into<Body>) -> Result<(), Gone> {
        let frame = frame.into();
        let cost = cost(frame.len());
        self.lines.push(Some(id), Piece::Binary(frame, None), cost).await.map_err(|_| Gone)
    }

    /// A binary frame, or [`Full`] when it would put more in the queue than
    /// its bound, or than the queues of all operators have room for: the
    /// contract's `1011 relay backpressure`. A socket that ends, after its
    /// Close was asked for, takes it as each frame after a Close: it is never
    /// written.
    pub fn binary_or_full(&self, frame: impl Into<Body>) -> Result<(), Full> {
        let frame = frame.into();
        let cost = cost(frame.len());
        let room = match &self.queues {
            Some(_) if self.lines.is_shut() => return Ok(()),
            Some(queues) => Some(queues.take(self.lines.used(), cost).ok_or(Full)?),
            None => None,
        };
        match self.lines.try_push(None, Piece::Binary(frame, room), cost) {
            Ok(()) | Err(Refused::Shut) => Ok(()),
            Err(Refused::Full) => Err(Full),
        }
    }

    /// The bytes that wait to be written.
    pub fn waiting(&self) -> usize {
        self.lines.used()
    }

    /// Drop the frames that wait for session `id`, which its receiver ended:
    /// they would reach it for an id that it forgot.
    pub fn drop_session(&self, id: &SessionId) {
        self.lines.drop_line(&Some(*id));
    }

    /// A Close after what waits: the receiver gets each byte before it.
    pub fn close(&self, code: u16, why: &str) {
        let _ = self.tx.send(Item::Close(code, why.to_string()));
    }

    /// A Close before what waits, which is dropped, as for a receiver that
    /// fell behind. The queue of an operator goes at once: the frame that the
    /// writer has in hand can wait long for a receiver that reads nothing.
    pub fn abort(&self, code: u16, why: &str) {
        self.lines.drop_line(&None);
        *self.abort.with.lock().unwrap_or_else(|e| e.into_inner()) = Some((code, why.to_string()));
        self.abort.now.notify_one();
    }

    /// Until the writer ended: after its Close, or a write that failed.
    pub async fn ended(&self) {
        let mut done = self.done.clone();
        let _ = done.wait_for(|ended| *ended).await;
    }

    /// Whether the writer ended on a write that failed (a reset, a stall):
    /// the socket is dead, so waiting for its peer's Close only holds it.
    pub fn broke(&self) -> bool {
        self.broken.load(Ordering::SeqCst)
    }
}

/// The room that a frame of `len` bytes takes; an empty one takes one.
fn cost(len: usize) -> usize {
    len.clamp(1, BOUND)
}

/// The largest frame and message that a reverse socket reads: more than each
/// lawful one of the contract (a frame of a node, [`NODE_FRAME_MAX`]; the
/// payload of an operator; a text), so that one a little too large still
/// gets the contract's Close, and little enough for the messages that wait
/// (`WAITING`). Without it, fragments join to a message of 16 MiB.
pub const READS: Limits = Limits { message: FORWARD_MAX_FRAME, frame: FORWARD_MAX_FRAME };

const _: () = {
    assert!(READS.message >= NODE_FRAME_MAX && READS.message >= OPERATOR_PAYLOAD_MAX);
    assert!(READS.message >= CONTROL_FRAME_MAX);
};

/// The messages of one socket that wait for its task.
const WAITING: usize = 16;

/// The role's session of a reverse socket on `stream`, after its upgrade:
/// a server's, which reads at most [`READS`].
pub fn session<S>(stream: S, pending: Vec<u8>) -> RelaySession<S>
where
    S: AsyncRead + AsyncWrite,
{
    pod_ws::server::session(stream, pending, None).with_limits(READS)
}

/// The socket's messages, read by a task of its own: a read that a `select!`
/// dropped could stop in the middle of the Pong that it writes. The last is
/// the Close, or the error that ended the socket.
pub fn frames_of<S>(session: Arc<RelaySession<S>>) -> (mpsc::Receiver<Result<Message, SessionError>>, JoinHandle<()>)
where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (tx, rx) = mpsc::channel(WAITING);
    let task = tokio::spawn(async move {
        loop {
            let read = session.read_message().await;
            let last = !matches!(&read, Ok(f) if f.opcode != frame::OPCODE_CLOSE);
            if tx.send(read).await.is_err() || last {
                return;
            }
        }
    });
    (rx, task)
}

#[cfg(test)]
#[path = "outbox_tests.rs"]
mod tests;
