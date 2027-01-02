//! A link of the transit road: the byte stream that two ends' WebSocket
//! messages carry once they met, which the resumable layer reads and
//! writes as it does a relay's leg. Two tasks pump it, as `podssh pipe ws:`
//! does: this side's bytes go out in binary messages of [`CHUNK`] bytes at
//! most, and each message that comes in is bytes, wherever it ends.
//!
//! The relay has no half-close: one side's Close ends both
//! (transit_server.py, `disconnect_partner`). So the end of this side's
//! bytes sends the Close, and what the far end sent before it still comes;
//! the far end's Close is the end of the link, and a dead connection or a
//! failure ends it with its reason, which a read then gives.
//!
//! A link of the forward road to the resumable layer of podssh's relay role
//! (podssh `forward_layer`, later pod-relay) is the same byte stream over one
//! WebSocket, whose failures name the relay ([`Link::start_by`]).

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use crate::pipe::{self, Pipe};
use pod_ws::session::close_code_and_reason;
use pod_ws::{Body, Reads, RelaySession, SessionError, frame};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, ReadBuf};
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc, watch};

/// Each direction of the pipe between the link and its pumps.
const PIPE: usize = 256 * 1024;
/// The bytes that wait for a slow reader of the link, at most (a larger
/// message waits until the queue is empty): enough to read the relay's Close
/// behind the bytes of the pipe, and no more memory for each link.
const BUDGET: usize = 4 * PIPE;
/// How long the frames that came before a failed send may take to be read: the
/// far end's last bytes, its `CLOSE` and the Close of the relay.
const LAST_FRAMES: Duration = Duration::from_millis(500);
/// The largest message sent.
pub const CHUNK: usize = 32 * 1024;

/// A link to the far end, through the transit relay.
pub struct Link {
    pipe: Pipe,
    /// Why the link failed, once it did; none for a clean end.
    why: Arc<Mutex<Option<String>>>,
}

impl Link {
    /// The link over `session`, whose meeting is done: `first` holds the far
    /// end's bytes that came with its proof, given before the rest.
    pub fn start<S>(session: RelaySession<S>, first: Vec<u8>) -> Link
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        Link::start_by(session, first, "the transit relay")
    }

    /// [`Link::start`], whose failures name `who`, the server at the other
    /// end of `session`.
    pub fn start_by<S>(session: RelaySession<S>, first: Vec<u8>, who: &'static str) -> Link
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        Link::start_shared(Arc::new(session), first, who)
    }

    /// [`Link::start_by`] over a session that the caller still sees: when its far
    /// end was heard, and a Close with a word of the caller. The caller reads no
    /// frame of it.
    pub fn start_shared<S>(session: Arc<RelaySession<S>>, first: Vec<u8>, who: &'static str) -> Link
    where
        S: AsyncRead + AsyncWrite + Send + 'static,
    {
        let why: Arc<Mutex<Option<String>>> = Arc::default();
        // Set once either pump ends: the other one stops too.
        let (ended, end) = watch::channel(false);
        let ended = Arc::new(ended);
        let (ours, theirs) = pipe::pair(PIPE);
        let (from_pipe, to_pipe) = tokio::io::split(theirs);
        tokio::spawn(up(session.clone(), from_pipe, why.clone(), ended.clone(), end.clone(), who));
        tokio::spawn(down(session, to_pipe, first, why.clone(), ended, end, who));
        Link { pipe: ours, why }
    }

    /// Why the link failed, once it did.
    pub fn failure(&self) -> Option<String> {
        lock(&self.why).clone()
    }
}

/// This side's bytes, out in binary messages; at their end, the Close.
async fn up<S>(
    session: Arc<RelaySession<S>>,
    mut from_pipe: tokio::io::ReadHalf<Pipe>,
    why: Arc<Mutex<Option<String>>>,
    ended: Arc<watch::Sender<bool>>,
    mut end: watch::Receiver<bool>,
    who: &'static str,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let mut reads = Reads::new(session.pool().clone(), CHUNK);
    loop {
        let bytes = tokio::select! {
            read = reads.next(&mut from_pipe) => read.unwrap_or_else(|_| Vec::new().into()),
            () = ended_by(&mut end) => return,
        };
        if bytes.is_empty() {
            // No half-close at the relay: the far end's bytes that were on
            // their way still come before its answer.
            let _ = session.send_close(1000, "").await;
            return;
        }
        if let Err(e) = session.send_body(bytes).await {
            fail(&why, format!("sending to {who} failed: {e}"));
            let _ = ended.send(true);
            return;
        }
    }
}

/// The far end's bytes, in from each message, until its Close or a failure.
/// The frames are read into a queue ahead of the reader of the link: the
/// relay drops a connection that does not answer its Close within a second
/// (a reset that discards the bytes in flight), and the Close comes after
/// the bytes that a slow reader of the link has not taken yet.
async fn down<S>(
    session: Arc<RelaySession<S>>,
    to_pipe: tokio::io::WriteHalf<Pipe>,
    first: Vec<u8>,
    why: Arc<Mutex<Option<String>>>,
    ended: Arc<watch::Sender<bool>>,
    mut end: watch::Receiver<bool>,
    who: &'static str,
) where
    S: AsyncRead + AsyncWrite + Send + 'static,
{
    let (queue, taken) = mpsc::unbounded_channel::<Queued>();
    let room = Arc::new(Semaphore::new(BUDGET));
    tokio::spawn(deliver(to_pipe, first, taken));
    let carried = async {
        let liveness = session.watch_liveness(pod_ws::LIVENESS_EVERY, pod_ws::LIVENESS_ALLOWED);
        tokio::pin!(liveness);
        loop {
            let read = tokio::select! {
                read = session.read_message() => read,
                dead = &mut liveness => {
                    fail(&why, dead.to_string());
                    return;
                }
            };
            let f = match read {
                Ok(f) => f,
                // After this side's Close, an end with no Close is the end.
                Err(SessionError::ClosedWithoutClose(_)) if session.close_sent() => return,
                Err(e) => {
                    fail(&why, e.to_string());
                    return;
                }
            };
            match f.opcode {
                frame::OPCODE_BINARY | frame::OPCODE_TEXT => {
                    if push(&room, &queue, f.body).await.is_err() {
                        // The link was dropped: nobody reads any more.
                        return;
                    }
                }
                frame::OPCODE_CLOSE => {
                    let (code, reason) = close_code_and_reason(&f.body);
                    if !matches!(code, None | Some(1000)) {
                        let reason = pod_core::text::one_line(&reason);
                        fail(&why, format!("{who} closed the link: {} {reason}", code.unwrap_or(0)));
                    }
                    return;
                }
                other => {
                    fail(&why, format!("{who} sent an unexpected frame (opcode {other:#x})"));
                    return;
                }
            }
        }
    };
    tokio::select! {
        () = carried => {}
        // A send failed: what came before that is still there to read.
        () = async { ended_by(&mut end).await; tokio::time::sleep(LAST_FRAMES).await } => {}
    }
    // The reason first, then the end that a read sees (after the queue).
    let _ = ended.send(true);
    drop(queue);
    let _ = session.send_close(1000, "").await;
}

/// A queued message with the permits of its bytes, which free when it is
/// dropped.
type Queued = (Body, OwnedSemaphorePermit);

/// Queue `bytes` once the budget has room for them (all of it, or for a
/// message larger than the budget, the whole budget); `Err`: nobody takes
/// the queue any more.
async fn push(room: &Arc<Semaphore>, queue: &mpsc::UnboundedSender<Queued>, bytes: impl Into<Body>) -> Result<(), ()> {
    let bytes = bytes.into();
    let permits = bytes.len().min(BUDGET) as u32;
    let permit = room.clone().acquire_many_owned(permits).await.map_err(|_| ())?;
    queue.send((bytes, permit)).map_err(|_| ())
}

/// The queued bytes into the pipe, then the end of the pipe.
async fn deliver(mut to_pipe: tokio::io::WriteHalf<Pipe>, first: Vec<u8>, mut taken: mpsc::UnboundedReceiver<Queued>) {
    if !first.is_empty() && to_pipe.write_all(&first).await.is_err() {
        return;
    }
    // The link can stay open long after the first bytes went.
    drop(first);
    while let Some((bytes, permit)) = taken.recv().await {
        if to_pipe.write_all(&bytes).await.is_err() {
            return;
        }
        drop(permit);
    }
    let _ = to_pipe.shutdown().await;
}

/// Until the other pump ended the link.
async fn ended_by(end: &mut watch::Receiver<bool>) {
    let _ = end.wait_for(|e| *e).await;
}

fn fail(why: &Mutex<Option<String>>, text: String) {
    lock(why).get_or_insert(text);
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl std::fmt::Debug for Link {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("transit::Link(..)")
    }
}

impl AsyncRead for Link {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let (before, room) = (buf.filled().len(), buf.remaining());
        match Pin::new(&mut self.pipe).poll_read(cx, buf) {
            // The end of the bytes: a failure says why.
            Poll::Ready(Ok(())) if room > 0 && buf.filled().len() == before => match self.failure() {
                Some(why) => Poll::Ready(Err(io::Error::new(io::ErrorKind::ConnectionReset, why))),
                None => Poll::Ready(Ok(())),
            },
            other => other,
        }
    }
}

impl AsyncWrite for Link {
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
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_reader_that_never_reads_holds_at_most_the_budget_and_one_message() {
        let room = Arc::new(Semaphore::new(BUDGET));
        let (queue, mut taken) = mpsc::unbounded_channel::<Queued>();
        let message = 100 * 1024;
        let pushing = async {
            for _ in 0..1000 {
                push(&room, &queue, vec![0u8; message]).await.unwrap();
            }
        };
        assert!(
            tokio::time::timeout(Duration::from_millis(300), pushing).await.is_err(),
            "the budget stops the far end"
        );
        let mut held = 0;
        while let Ok((bytes, permit)) = taken.try_recv() {
            held += bytes.len();
            // Keep the permits taken, as a reader that never reads does.
            std::mem::forget(permit);
        }
        assert!(held <= BUDGET, "{held} bytes queued, budget {BUDGET}");
        assert!(held + message > BUDGET, "{held} bytes: the budget is used");
        // A message above the budget waits for an empty queue, then goes.
        room.add_permits(held);
        let big = tokio::time::timeout(Duration::from_secs(1), push(&room, &queue, vec![0u8; 3 * BUDGET])).await;
        assert!(big.is_ok(), "a message above the budget goes through an empty queue");
    }

    /// The far side writes its last records and its Close, and goes: each send
    /// fails from there on, and the records still reach the reader of the link.
    #[tokio::test(start_paused = true)]
    async fn what_came_before_a_failed_send_reaches_the_reader_of_the_link() {
        for round in 0..200usize {
            let (io, mut peer) = tokio::io::duplex(1 << 20);
            let mut link = Link::start_by(RelaySession::new(io, Vec::new(), None, LAST_FRAMES), Vec::new(), "far");
            tokio::task::yield_now().await;
            let parts: Vec<Vec<u8>> = (0..40).map(|n| vec![n; 1 + 100 * (round % 40)]).collect();
            let sent = |opcode, payload: &[u8]| {
                let frame = frame::Frame { fin: true, opcode, payload: payload.to_vec() };
                frame::encode(&frame, frame::Role::Server, [0; 4])
            };
            link.write_all(b"input").await.unwrap();
            for part in &parts {
                peer.write_all(&sent(frame::OPCODE_BINARY, part)).await.unwrap();
            }
            if round % 2 == 0 {
                peer.write_all(&sent(frame::OPCODE_CLOSE, &1000u16.to_be_bytes())).await.unwrap();
            }
            drop(peer);
            let mut came = Vec::new();
            let begun = tokio::time::Instant::now();
            let end = tokio::io::AsyncReadExt::read_to_end(&mut link, &mut came).await;
            assert!(came == parts.concat(), "round {round}: {} bytes came; {end:?}", came.len());
            assert!(begun.elapsed() < LAST_FRAMES, "round {round}: the end waits for nothing");
        }
    }
}
