//! The target of a session that outlives its WebSocket, with its slot: a stream
//! for the resumable layer. That of a connection ahead is dialed at the first
//! byte of the client.

use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::task::{Context, Poll, Waker, ready};
use std::time::Duration;

use pod_ws::{RelaySession, Tally as _};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use crate::carry::STALLED;
use crate::code::{Code, Refusal};
use crate::note::Note;
use crate::portal::Portal;
use crate::queue;
use crate::stall::{Held, Watched};
use crate::state::{Counts, Place, Slot};

/// What the WebSockets of one session and its target share.
pub(crate) struct Shared {
    portal: Weak<Portal>,
    /// The index of the target.
    target: usize,
    start: Instant,
    /// The first byte of the client came.
    begun: watch::Sender<bool>,
    /// The session counts in the budget of the layer from then on.
    pub(crate) admitted: Arc<AtomicBool>,
    /// The number of the slot, or of the place where the connection waits.
    id: AtomicU64,
    link: Mutex<Linked>,
    why: Mutex<Option<&'static str>>,
}

/// The WebSockets that carry the session: one, and for a moment the one before it
/// or the one that takes its place. Two can come in any order.
#[derive(Default)]
struct Linked {
    number: u64,
    here: Vec<(u64, Weak<RelaySession<TcpStream>>)>,
    /// Since when no WebSocket carries the session.
    away: Option<Instant>,
    /// The target and the slot are gone. The end of one direction is no end.
    over: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Shared {
    pub(crate) fn new(portal: &Arc<Portal>, target: usize) -> Arc<Shared> {
        Arc::new(Shared {
            portal: Arc::downgrade(portal),
            target,
            start: Instant::now(),
            begun: watch::Sender::new(false),
            admitted: Arc::default(),
            id: AtomicU64::new(0),
            link: Mutex::default(),
            why: Mutex::default(),
        })
    }

    /// `note` with the number and the target of the session.
    pub(crate) fn line(&self, portal: &Portal, note: Note) -> Note {
        let name = portal.settings.targets[self.target].name.as_str();
        note.with("id", self.id.load(Ordering::SeqCst)).with("target", name)
    }

    fn begin(&self) {
        self.admitted.store(true, Ordering::SeqCst);
        self.begun.send_replace(true);
    }

    /// Until the first byte of the client.
    pub(crate) async fn begun(&self) {
        let _ = self.begun.subscribe().wait_for(|begun| *begun).await;
    }

    /// `session` carries the session now: its number, and how long the client was
    /// away.
    pub(crate) fn links(&self, session: &Arc<RelaySession<TcpStream>>) -> (u64, Option<Duration>) {
        let mut link = lock(&self.link);
        link.number += 1;
        let number = link.number;
        link.here.push((number, Arc::downgrade(session)));
        let away = link.away.take().map(|since| since.elapsed());
        drop(link);
        self.tells();
        (number, away)
    }

    /// The places of the server hear whether the client is away: a session
    /// that waits takes no place of a login.
    fn tells(&self) {
        if let Some(portal) = self.portal.upgrade() {
            portal.state.looks(self.id.load(Ordering::SeqCst), &|| self.is_away());
        }
    }

    /// The WebSocket `number` carries the session no more: whether the client is
    /// away now.
    pub(crate) fn left(&self, number: u64) -> bool {
        let mut link = lock(&self.link);
        link.here.retain(|(here, _)| *here != number);
        if !link.here.is_empty() || link.over {
            return false;
        }
        link.away = Some(Instant::now());
        drop(link);
        self.tells();
        true
    }

    pub(crate) fn is_away(&self) -> bool {
        self.away().is_some()
    }

    /// Since when the client is away.
    pub(crate) fn away(&self) -> Option<Instant> {
        lock(&self.link).away
    }

    /// Why the session ends: the first word counts.
    pub(crate) fn ends(&self, why: &'static str) {
        lock(&self.why).get_or_insert(why);
    }

    /// How long ago the client was heard.
    fn heard(&self) -> Duration {
        let link = lock(&self.link);
        let here = link.here.iter().filter_map(|(_, session)| session.upgrade());
        here.map(|session| session.last_heard().elapsed())
            .min()
            .or(link.away.map(|since| since.elapsed()))
            .unwrap_or_default()
    }
}

/// A task that ends with its owner.
struct Dial(JoinHandle<Result<(Slot, TcpStream), Code>>);

impl Drop for Dial {
    fn drop(&mut self) {
        self.0.abort();
    }
}

enum To {
    /// The connection waits ahead, in its place.
    Waits(Place, SocketAddr),
    Dials(Dial),
    Open(Watched<TcpStream, Arc<Held>>, Slot),
    Ended,
}

/// The target of one session.
pub(crate) struct Host {
    pub(crate) shared: Arc<Shared>,
    to: To,
    /// Who waits for a byte of a target that is not there yet.
    reader: Option<Waker>,
}

/// A slot and a connection to the target, as a login that waits ahead gets
/// them.
async fn dialed(portal: Arc<Portal>, target: usize, from: SocketAddr) -> Result<(Slot, TcpStream), Code> {
    let most = portal.settings.max_connections;
    let waits = queue::wait(&portal.state, target, portal.settings.queue, portal.settings.bounds.queue);
    let slot = waits.await.map_err(|open| {
        portal.refused(&Refusal::full(Code::Busy, open, most), None, from);
        Code::Busy
    })?;
    match portal.settings.targets[target].dial(portal.settings.bounds.dial).await {
        Ok(up) => Ok((slot, up)),
        Err(code) => {
            drop(slot);
            portal.refused(&Refusal::from(code), Some(target), from);
            Err(code)
        }
    }
}

impl Host {
    /// A target that is dialed at the first byte.
    pub(crate) fn waits(portal: &Arc<Portal>, target: usize, place: Place, from: SocketAddr) -> Host {
        let shared = Shared::new(portal, target);
        shared.id.store(place.id, Ordering::SeqCst);
        Host { shared, to: To::Waits(place, from), reader: None }
    }

    /// The target `up`, with its slot.
    pub(crate) fn open(portal: &Arc<Portal>, target: usize, up: TcpStream, slot: Slot) -> Host {
        let shared = Shared::new(portal, target);
        shared.begin();
        let mut host = Host { shared, to: To::Ended, reader: None };
        host.opens(portal.settings.stall_after, up, slot);
        host
    }

    fn opens(&mut self, stall: Duration, up: TcpStream, slot: Slot) {
        self.shared.id.store(slot.id, Ordering::SeqCst);
        let heard = self.shared.clone();
        slot.opened(Arc::new(move || heard.heard()));
        self.to = To::Open(Watched::new(up, stall, Arc::default()), slot);
    }

    fn counts(&self) -> Option<&Counts> {
        match &self.to {
            To::Open(_, slot) => Some(&slot.counts),
            _ => None,
        }
    }

    /// The target is there, dialed at the first byte.
    fn poll_dialed(&mut self, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let gone = || io::Error::other("stopped");
        loop {
            match &mut self.to {
                To::Open(..) => return Poll::Ready(Ok(())),
                To::Ended => return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into())),
                To::Waits(place, from) => {
                    let Some(portal) = self.shared.portal.upgrade() else { return Poll::Ready(Err(gone())) };
                    let (id, from) = (place.id, *from);
                    self.shared.begin();
                    let seconds = self.shared.start.elapsed().as_secs();
                    let note = Note::info("portal.open").with("ahead", id).with("ahead_seconds", seconds);
                    let (target, shared) = (self.shared.target, self.shared.clone());
                    // A task: the dial goes on when its WebSocket is lost. The
                    // place is free now.
                    self.to = To::Dials(Dial(tokio::spawn(async move {
                        let dialed = dialed(portal.clone(), target, from).await?;
                        shared.id.store(dialed.0.id, Ordering::SeqCst);
                        // The client can have left: nobody polls this stream then.
                        shared.tells();
                        portal.note(shared.line(&portal, note).with("from", from.to_string()).with("resume", true));
                        Ok(dialed)
                    })));
                }
                To::Dials(dial) => {
                    let dialed = ready!(Pin::new(&mut dial.0).poll(cx));
                    let stall = self.shared.portal.upgrade().map(|portal| portal.settings.stall_after);
                    self.reader.take().into_iter().for_each(Waker::wake);
                    self.to = To::Ended;
                    match (dialed, stall) {
                        (Ok(Ok((slot, up))), Some(stall)) => self.opens(stall, up, slot),
                        (Ok(Err(code)), _) => {
                            self.shared.ends(code.name());
                            // The client reads this word in the end of the session.
                            return Poll::Ready(Err(io::Error::other(code.name())));
                        }
                        _ => return Poll::Ready(Err(gone())),
                    }
                }
            }
        }
    }
}

impl AsyncRead for Host {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let To::Open(up, slot) = &mut this.to else {
            if matches!(this.to, To::Ended) {
                return Poll::Ready(Ok(()));
            }
            this.reader = Some(cx.waker().clone());
            return Poll::Pending;
        };
        let (before, room) = (buf.filled().len(), buf.remaining());
        let read = ready!(Pin::new(up).poll_read(cx, buf));
        let bytes = buf.filled().len() - before;
        slot.counts.add_out(bytes as u64);
        match &read {
            Ok(()) if bytes == 0 && room > 0 => this.shared.ends("target_closed"),
            Ok(()) => {}
            Err(_) => this.shared.ends("target_lost"),
        }
        Poll::Ready(read)
    }
}

impl AsyncWrite for Host {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        ready!(this.poll_dialed(cx))?;
        let To::Open(up, slot) = &mut this.to else { return Poll::Pending };
        let wrote = ready!(Pin::new(up).poll_write(cx, bytes));
        Poll::Ready(match wrote {
            Ok(n) => {
                slot.counts.add_in(n as u64);
                Ok(n)
            }
            Err(e) if e.kind() == io::ErrorKind::TimedOut => {
                this.shared.ends(STALLED);
                if let Some(portal) = this.shared.portal.upgrade() {
                    portal.state.fault(this.shared.target, STALLED);
                }
                Err(io::Error::other(STALLED))
            }
            Err(e) => {
                this.shared.ends("target_lost");
                Err(e)
            }
        })
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match &mut self.to {
            To::Open(up, _) => Pin::new(up).poll_flush(cx),
            _ => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let this = &mut *self;
        if let To::Open(up, _) = &mut this.to {
            return Pin::new(up).poll_shutdown(cx);
        }
        // The client needs no target any more.
        this.to = To::Ended;
        this.reader.take().into_iter().for_each(Waker::wake);
        Poll::Ready(Ok(()))
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let away = self.shared.is_away();
        let why = *lock(&self.shared.why).get_or_insert(if away { "client_away" } else { "client_closed" });
        {
            // An answer of the layer to a later resume needs no target.
            let mut link = lock(&self.shared.link);
            (link.away, link.over) = (None, true);
        }
        let Some(portal) = self.shared.portal.upgrade() else { return };
        let both = self.counts().map(Counts::both);
        let event = if both.is_some() { "portal.close" } else { "portal.ahead_close" };
        let mut note = self.shared.line(&portal, Note::info(event)).with("why", why);
        note = note.with("seconds", self.shared.start.elapsed().as_secs());
        if let Some((bytes_in, bytes_out)) = both {
            note = note.with("bytes_in", bytes_in).with("bytes_out", bytes_out);
        }
        // The slot is free before the line: a reader of the log can use it.
        self.to = To::Ended;
        portal.note(note);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn session() -> Arc<RelaySession<TcpStream>> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap()).await.unwrap();
        Arc::new(pod_ws::server::session(tcp, Vec::new(), None))
    }

    /// Two resumes at once: the one that gives way can be the last one that says it is
    /// here. The client is away when the last of them left, and not before.
    #[tokio::test]
    async fn a_session_is_away_when_its_last_websocket_left() {
        pod_testkit::need_loopback!();
        let token = crate::Token::new("X-Lease", crate::Form::Text, "a-made-up-token-of-a-test").unwrap();
        let targets = vec![crate::Target::parse("vm=127.0.0.1:1", false).unwrap()];
        let portal = Portal::new(crate::Settings::new(token, targets), Arc::new(|_: &Note| {})).unwrap();
        let (shared, sessions) = (Shared::new(&portal, 0), [session().await, session().await, session().await]);
        let [first, newest, gives_way] = [0, 1, 2].map(|at| shared.links(&sessions[at]).0);
        assert!(!shared.left(first));
        assert!(!shared.left(gives_way) && !shared.is_away(), "the newest one carries the session");
        assert!(shared.left(newest) && shared.is_away());
        assert!(shared.links(&sessions[0]).1.is_some() && !shared.is_away());
    }
}
