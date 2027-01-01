//! The byte stream of a target: a pipe in memory, and one task that copies
//! between it and the session with the server. The task hides a connection that
//! ended before the target sent a byte: it dials one time again and sends the
//! first bytes again.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_ws::close::{close_code_and_reason, code};
use pod_ws::frame::{OPCODE_CLOSE, OPCODE_TEXT};
use pod_ws::{Reads, SessionError};
use tokio::io::{
    AsyncRead, AsyncReadExt as _, AsyncWrite, AsyncWriteExt as _, DuplexStream, ReadBuf, ReadHalf, WriteHalf,
};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::session::{self, Bad, Layered};
use crate::target::{Asks, Inner, Session, event};
use crate::watch::Look;
use crate::{Error, Sent, error};

/// The most first bytes that a stream keeps for its second dial. A caller that
/// sends more before the target sent a byte has no second dial.
pub const KEPT: usize = 64 * 1024;

/// Each direction of the pipe.
const PIPE: usize = 256 * 1024;
/// The largest message that is sent.
const CHUNK: usize = 32 * 1024;
/// The time for the last bytes after the end of the caller's side.
const LINGER: Duration = Duration::from_secs(5);
/// The time for a Close that nobody waits for.
const CLOSE: Duration = Duration::from_secs(1);
/// The time for the first frame of the server after a connection that waited is
/// in use: longer than the server takes to dial the target.
const ANSWER: Duration = Duration::from_secs(10);
/// How an SSH client starts. Its first bytes change nothing at a target that
/// did not answer, so they can go two times.
const SSH: &[u8] = b"SSH-";
/// The reason of the Close of a connection that waited for its longest time.
pub(crate) const OVER: &str = "ahead_over";

/// The bytes of a target. A read after the end gives the end, or the [`Error`]
/// of a connection that broke ([`Error::of`]).
pub struct Stream {
    /// Its drop tells the task that the caller is gone. The first field: the task
    /// must know it when it sees the end of the pipe.
    _here: watch::Sender<()>,
    pipe: DuplexStream,
    end: End,
}

/// How a [`Stream`] ended, for a caller that gave the stream away.
#[derive(Debug, Clone, Default)]
pub struct End(Arc<Ending>);

#[derive(Debug, Default)]
struct Ending {
    ended: Mutex<Option<Result<(), Error>>>,
    /// The session that outlives its WebSocket, where the server keeps one.
    away: Mutex<Option<Waits>>,
}

/// A session that waits for a new WebSocket. It is the same value for one wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Away {
    /// When the one before it was given up, some 30 s after its last byte.
    pub since: Instant,
    /// When the stream ends at the latest, where no new one comes.
    pub until: Instant,
}

/// None while the session has a WebSocket.
pub(crate) type Waits = Arc<Mutex<Option<Away>>>;

impl End {
    /// `None` while the stream is open.
    pub fn get(&self) -> Option<Result<(), Error>> {
        self.0.ended.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Whether the stream goes on after a broken WebSocket: the server keeps its
    /// session. Such a stream ends by itself. Its caller does not end it for a
    /// silence: a dead line is found 30 s after its last byte, and until then
    /// [`End::away`] gives none.
    pub fn resumes(&self) -> bool {
        self.0.away.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    }

    /// The wait of the stream for a new WebSocket. It is silent then, and not gone:
    /// it comes back, or it ends by itself. None while it has one, after its end,
    /// and for a stream that does not resume.
    pub fn away(&self) -> Option<Away> {
        let away = self.0.away.lock().unwrap_or_else(PoisonError::into_inner);
        let waits = *away.as_ref()?.lock().unwrap_or_else(PoisonError::into_inner);
        waits.filter(|_| self.get().is_none())
    }

    fn carried_by(&self, layer: Option<&Layered>) {
        *self.0.away.lock().unwrap_or_else(PoisonError::into_inner) = layer.map(|layer| layer.away.clone());
    }

    fn set(&self, ended: Result<(), Error>) {
        *self.0.ended.lock().unwrap_or_else(PoisonError::into_inner) = Some(ended);
    }
}

impl std::fmt::Debug for Stream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Stream").field("end", &self.end.get()).finish_non_exhaustive()
    }
}

impl Stream {
    /// A stream over `session`, which `waited` ahead or was dialed now.
    pub(crate) fn start(inner: Arc<Inner>, session: Open, waited: bool) -> Stream {
        let (pipe, far) = tokio::io::duplex(PIPE);
        let end = End::default();
        end.carried_by(session.1.as_ref());
        let told = end.clone();
        let (here, gone) = watch::channel(());
        tokio::spawn(async move {
            let (read, mut write) = tokio::io::split(far);
            // The end first: the reader looks for it at the end of the pipe.
            let ended = carry(&inner, (session, waited), (read, &mut write), &told, gone).await;
            told.set(ended);
            let _ = write.shutdown().await;
        });
        Stream { _here: here, pipe, end }
    }

    /// How the stream ends, for a caller that gives the stream away.
    pub fn end(&self) -> End {
        self.end.clone()
    }
}

/// A connection, and the session that outlives it where the server keeps one.
pub(crate) type Open = (Session, Option<Layered>);

/// The first bytes of the caller, while a second dial can send them again.
struct Early(Mutex<Option<Vec<u8>>>);

impl Early {
    fn keep(&self, bytes: &[u8]) {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        match &mut *kept {
            Some(first) if first.len() + bytes.len() <= KEPT => first.extend_from_slice(bytes),
            // Too many: a second dial could not send each of them.
            _ => *kept = None,
        }
    }

    /// The target answered, or the caller ended.
    fn stop(&self) {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
    }

    /// The bytes for a second dial after `ended`: none when the target can have
    /// done something with them.
    fn again(&self, ended: &Ended) -> Option<Vec<u8>> {
        let first = self.0.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        let harmless = first.is_empty() || first.starts_with(SSH);
        let again = match ended {
            Ended::Local | Ended::Closed(None | Some(code::NORMAL), _) => false,
            Ended::Closed(..) => harmless || ended.reached_nothing(),
            Ended::Lost(_) => harmless,
        };
        again.then_some(first)
    }
}

/// How one session ended.
enum Ended {
    /// The caller has no more bytes and wants none.
    Local,
    Closed(Option<u16>, String),
    Lost(Error),
}

impl Ended {
    /// The server says that it did not reach the target of a connection that
    /// waited.
    fn reached_nothing(&self) -> bool {
        matches!(self, Ended::Closed(_, reason) if reason == OVER || error::code(reason).is_some())
    }

    fn result(self) -> Result<(), Error> {
        match self {
            Ended::Local | Ended::Closed(None | Some(code::NORMAL), _) => Ok(()),
            Ended::Closed(code, reason) => Err(Error::closed(code, &reason)),
            Ended::Lost(e) => Err(e),
        }
    }
}

/// Copy until the stream ends, over one more session where that is right.
async fn carry(
    inner: &Arc<Inner>,
    ((mut session, mut layer), mut waited): (Open, bool),
    (mut read, write): (ReadHalf<DuplexStream>, &mut WriteHalf<DuplexStream>),
    told: &End,
    mut gone: watch::Receiver<()>,
) -> Result<(), Error> {
    let early = Early(Mutex::new(waited.then(Vec::new)));
    let (mut first, mut before) = (Vec::new(), Sent::No);
    loop {
        let (ends, bytes) = ((&mut read, &mut *write), (&early, first));
        let (ended, sent) = match layer.take() {
            Some(layer) => kept(&session, layer, ends, bytes, waited, &mut gone).await,
            None => copy(&session, ends, bytes, (waited, inner.route.idle, inner.route.resume), &mut gone).await,
        };
        let sent = sent.max(before);
        let Some(again) = early.again(&ended) else { return ended.result().map_err(|e| e.with_sent(sent)) };
        if let Err(e) = ended.result() {
            inner.warn(event::AGAIN, &e);
        }
        let dialed = tokio::select! {
            // On the heap: a stream that does not dial again keeps no room for it.
            dialed = async { Box::pin(inner.dial(Asks::Now)).await } => dialed,
            // Nobody needs the second connection.
            _ = gone.changed() => return Ok(()),
        };
        let dialed = dialed.map_err(|e| e.with_sent(sent))?;
        (session, layer) = (dialed.session, dialed.layer);
        told.carried_by(layer.as_ref());
        (first, before, waited) = (again, sent, false);
    }
}

/// Copy between the caller and one session until one of them ends, the bytes of
/// `first` before the others: the end, and whether a byte of the caller reached
/// the target.
async fn copy(
    session: &Session,
    (read, write): (&mut ReadHalf<DuplexStream>, &mut WriteHalf<DuplexStream>),
    (early, first): (&Early, Vec<u8>),
    (waited, idle, mut asked): (bool, Option<Duration>, bool),
    gone: &mut watch::Receiver<()>,
) -> (Ended, Sent) {
    let (given, look) = (AtomicBool::new(false), Look::default());
    let up = async {
        let mut reads = Reads::new(session.pool().clone(), CHUNK);
        let mut first = Some(first).filter(|first| !first.is_empty());
        loop {
            let bytes = match first.take() {
                Some(first) => first.into(),
                None => reads.next(read).await.unwrap_or_else(|_| Vec::new().into()),
            };
            if bytes.is_empty() {
                early.stop();
                // A WebSocket has no half-close. The server still sends what the
                // target sent before.
                let _ = timeout(LINGER, session.send_close(code::NORMAL, "")).await;
                sleep(LINGER).await;
                return Ended::Local;
            }
            early.keep(&bytes);
            let behind = !given.swap(true, Ordering::SeqCst);
            let mut sent = session.send_body(bytes).await;
            if behind && sent.is_ok() {
                sent = look.first_went(session).await;
            }
            look.went.fetch_add(1, Ordering::SeqCst);
            if let Err(e) = sent {
                // The Close of the server, if one is here, says why.
                sleep(CLOSE).await;
                return Ended::Lost(Error::session(&e));
            }
        }
    };
    let down = async {
        loop {
            look.listens(true);
            let message = session.read_message().await;
            look.listens(false);
            let message = match message {
                Ok(message) => message,
                Err(SessionError::ClosedWithoutClose(_)) if session.close_sent() => return Ended::Local,
                Err(e) => return Ended::Lost(Error::session(&e)),
            };
            if message.opcode == OPCODE_CLOSE {
                let (code, reason) = close_code_and_reason(&message.body);
                return Ended::Closed(code, reason);
            }
            if message.opcode == OPCODE_TEXT {
                // A target's bytes are binary: this is another server.
                return Ended::Lost(Error::lost("the server sent text, and the bytes of a target are binary"));
            }
            if message.body.is_empty() {
                continue;
            }
            if std::mem::take(&mut asked) && session::greets(&message.body) {
                // No byte of the layer is a byte of the target.
                return Ended::Lost(session::no_header());
            }
            early.stop();
            if write.write_all(&message.body).await.is_err() {
                let _ = timeout(CLOSE, session.send_close(code::NORMAL, "")).await;
                return Ended::Local;
            }
        }
    };
    let ended = tokio::select! {
        biased;
        ended = down => ended,
        ended = up => ended,
        ended = silent(session), if waited => ended,
        e = look.silent(session, idle) => Ended::Lost(e),
        () = look.left(gone) => Ended::Local,
    };
    // A server that waits for the layer gives the target no other bytes.
    let layer = matches!(&ended, Ended::Lost(e) if *e == session::no_header());
    let sent = if !given.into_inner() || (waited && ended.reached_nothing()) || layer {
        Sent::No
    } else if look.reached(session) {
        Sent::Yes
    } else {
        Sent::Unknown
    };
    (ended, sent)
}

/// [`copy`] for a session that outlives its WebSocket: `session` is the first one.
/// The end of the caller's side ends that direction alone.
async fn kept(
    session: &Session,
    mut layer: Layered,
    (read, write): (&mut ReadHalf<DuplexStream>, &mut WriteHalf<DuplexStream>),
    (early, first): (&Early, Vec<u8>),
    waited: bool,
    gone: &mut watch::Receiver<()>,
) -> (Ended, Sent) {
    let (given, answered, look) = (AtomicBool::new(false), AtomicBool::new(false), Look::default());
    let (begun, moved, mut done) = (layer.begun.clone(), layer.moved.clone(), layer.done.clone());
    let (mut from, mut to) = tokio::io::split(&mut layer.pipe);
    let left = gone.clone();
    let up = async {
        let mut reads = Reads::new(session.pool().clone(), CHUNK);
        let mut first = Some(first).filter(|first| !first.is_empty());
        loop {
            let bytes = match first.take() {
                Some(first) => first.into(),
                None => reads.next(read).await.unwrap_or_else(|_| Vec::new().into()),
            };
            if bytes.is_empty() {
                early.stop();
                if left.has_changed().is_err() {
                    // Nobody reads the target any more. The drop of the layer
                    // ends the session, after the bytes that it has.
                    return Ended::Local;
                }
                let _ = to.shutdown().await;
                break;
            }
            early.keep(&bytes);
            given.store(true, Ordering::SeqCst);
            begun.store(true, Ordering::SeqCst);
            if to.write_all(&bytes).await.is_err() {
                break;
            }
            look.went.fetch_add(1, Ordering::SeqCst);
        }
        // The other way says how the session ends.
        std::future::pending::<Ended>().await
    };
    let down = async {
        let mut bytes = vec![0; CHUNK];
        while let Ok(n @ 1..) = from.read(&mut bytes).await {
            early.stop();
            answered.store(true, Ordering::SeqCst);
            if write.write_all(&bytes[..n]).await.is_err() {
                return Ended::Local;
            }
        }
        match session::ended(&mut done).await {
            Ok(()) => Ended::Closed(None, String::new()),
            Err(Bad::Closed(code, reason)) => Ended::Closed(Some(code), reason),
            Err(Bad::Lost(e)) => Ended::Lost(e),
        }
    };
    let mute = async {
        let ended = silent(session).await;
        // Another WebSocket can carry the session now.
        if moved.load(Ordering::SeqCst) || answered.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        ended
    };
    let ended = tokio::select! {
        biased;
        ended = down => ended,
        ended = up => ended,
        ended = mute, if waited => ended,
        () = look.left(gone) => Ended::Local,
    };
    let sent = if !given.into_inner() || (waited && ended.reached_nothing()) {
        Sent::No
    } else if answered.into_inner() {
        Sent::Yes
    } else {
        Sent::Unknown
    };
    (ended, sent)
}

/// Until it is clear that a connection that waited was dead before its use: the
/// server answers no ping.
async fn silent(session: &Session) -> Ended {
    let start = Instant::now();
    let _ = session.send_ping(b"").await;
    sleep_until(start + ANSWER).await;
    if session.last_heard() > start {
        std::future::pending::<()>().await;
    }
    Ended::Lost(Error::lost(format!("the server did not answer within {} s", ANSWER.as_secs())))
}

impl AsyncRead for Stream {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let (before, room) = (buf.filled().len(), buf.remaining());
        std::task::ready!(Pin::new(&mut self.pipe).poll_read(cx, buf))?;
        if room > 0 && buf.filled().len() == before {
            return Poll::Ready(self.end.get().unwrap_or(Ok(())).map_err(io::Error::from));
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Stream {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.pipe).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.pipe).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.pipe).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[path = "stream_tests.rs"]
mod tests;
