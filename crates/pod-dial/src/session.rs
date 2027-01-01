//! A session that outlives its WebSocket, with a server that has `--resume`: the
//! resumable layer of `pod-session` between the stream of a caller and one
//! WebSocket after the other. The caller sees one stream of bytes.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use pod_core::Class;
use pod_core::dial::BoxFuture;
use pod_session::cause::{READ_FAILED, WRITE_FAILED};
use pod_session::client::{self, Client, ClientError, Outcome};
use pod_session::early::Early;
use pod_session::record::{HEADER as HEAD, MAGIC, kind};
use pod_session::resume::{self, Next, Note, RESUME_DEADLINE};
use pod_session::ws_link::Link;
use pod_session::{Ask, End, Ended, Hearing, OsEntropy, Settings};
use pod_ws::close::code;
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream, ReadBuf};
use tokio::sync::watch;
use tokio::time::{Instant, sleep, timeout};

use crate::Error;
use crate::stream::{Away, Waits};
use crate::target::{Asks, Inner, Session, event};

/// The header of a server that keeps the session, and its value.
pub(crate) const HEADER: (&str, &str) = ("X-Podportal-Session", "pod-session.v1");

/// The name of the server in the words of a failure, and what comes before the
/// code and the reason of its Close.
const WHO: &str = "the server";
const CLOSED: &str = "the server closed the link: ";

/// Each direction of the pipe to the layer.
const PIPE: usize = 256 * 1024;

/// A WebSocket has no longest time here: the server says when it ends.
const NEVER: Duration = Duration::from_secs(365 * 86_400);

/// The time for the last bytes of a session whose caller is gone, and then for its
/// end. After both nobody dials again, and the server forgets the session after its
/// own time.
const LEFT: Duration = Duration::from_secs(5);

/// The longest wait for the first bytes of a caller that just got its stream: they
/// go with the opening of the session, a round trip sooner than behind it.
const FIRST: Duration = Duration::from_millis(20);

/// The Closes after which the server does not know the session any more.
const FINAL: [&str; 2] = [crate::stream::OVER, "the server stops"];

/// How a session ended that did not end well.
#[derive(Clone, Debug)]
pub(crate) enum Bad {
    /// With a word of the server.
    Closed(u16, String),
    Lost(Error),
}

pub(crate) type Done = watch::Receiver<Option<Result<(), Bad>>>;

/// One session with the target. Its drop ends it at the server too.
pub(crate) struct Layered {
    pub(crate) pipe: DuplexStream,
    pub(crate) done: Done,
    /// The caller gave a byte: before that, a lost connection is not opened
    /// again.
    pub(crate) begun: Arc<AtomicBool>,
    /// The session left its first WebSocket.
    pub(crate) moved: Arc<AtomicBool>,
    pub(crate) away: Waits,
    dropped: Arc<AtomicBool>,
    /// Its drop tells the task.
    _here: watch::Sender<()>,
}

impl Drop for Layered {
    fn drop(&mut self) {
        self.dropped.store(true, Ordering::SeqCst);
    }
}

/// The caller's side of the layer. A caller that is gone is an error and no end
/// of one direction: the session then ends, and the server keeps nothing.
struct App {
    pipe: DuplexStream,
    dropped: Arc<AtomicBool>,
}

impl AsyncRead for App {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let (before, room) = (buf.filled().len(), buf.remaining());
        ready!(Pin::new(&mut self.pipe).poll_read(cx, buf))?;
        if room > 0 && buf.filled().len() == before && self.dropped.load(Ordering::SeqCst) {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for App {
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

fn settings() -> Settings {
    // No relay with a bound of its own is between the two ends.
    let own = Settings { move_bytes: 0, move_age: NEVER, half_close: true, require_layer: true, ..Settings::default() };
    own.off_the_pair()
}

/// Open a session on `link`, with the first bytes of `app` where it has them soon.
async fn opens(link: Link, app: &mut Early<App>, entropy: &mut OsEntropy) -> Result<Client<Link>, ClientError> {
    let greeted = app.beside(client::greeted(link)).await?;
    let until = Instant::now() + FIRST;
    while app.held().is_empty() && Instant::now() < until {
        app.beside(sleep(Duration::from_millis(1))).await;
    }
    // One start alone: no byte can go two times.
    let first = app.held().to_vec();
    let client = greeted.start_early(Ask::New, settings(), entropy, &first).await?;
    app.went(first.len());
    Ok(client)
}

/// Whether the first `bytes` of a connection are those of the layer.
pub(crate) fn greets(bytes: &[u8]) -> bool {
    bytes.first() == Some(&kind::GREETING) && bytes.get(HEAD..HEAD + MAGIC.len()) == Some(MAGIC)
}

/// The server keeps the session, and its header did not come.
pub(crate) fn no_header() -> Error {
    let words = "the server keeps the session, but an entry in front of it takes the header X-Podportal-Session away: \
                 let the header pass, or set Route::resume to false";
    Error::config(words)
}

/// The word of a Close after which no resume can work.
fn last_word(ended: &Ended) -> Option<(u16, String)> {
    let End::Lost(Some(e)) = &ended.end else { return None };
    let text = e.to_string();
    let (code, reason) = text.strip_prefix(CLOSED)?.split_once(' ')?;
    FINAL.contains(&reason).then(|| (code.parse().unwrap_or(code::GOING_AWAY), reason.to_string()))
}

impl Layered {
    /// A new session over `session`, whose server said that it keeps it. One that
    /// waits `ahead` is open when this returns; another one opens with the first
    /// bytes of its caller. Boxed: its task dials again, and a dial opens a session.
    pub(crate) fn open<'a>(
        inner: &'a Arc<Inner>,
        session: &'a Session,
        ahead: bool,
    ) -> BoxFuture<'a, Result<Layered, Error>> {
        Box::pin(Layered::opened(inner, session, ahead))
    }

    async fn opened(inner: &Arc<Inner>, session: &Session, ahead: bool) -> Result<Layered, Error> {
        let link = Link::start_shared(session.clone(), Vec::new(), WHO);
        let (limit, mut entropy) = (inner.route.limit, OsEntropy);
        let failed = |e: Option<ClientError>| {
            let why = e.map_or_else(|| "no answer in time".to_string(), |e| e.to_string());
            Error::lost(format!("the server did not open the session: {why}"))
        };
        let (pipe, app) = tokio::io::duplex(PIPE);
        let (tell, done) = watch::channel(None);
        // The target of one that does not wait has its connection already.
        let begun = Arc::new(AtomicBool::new(!ahead));
        let [moved, dropped] = [(); 2].map(|()| Arc::new(AtomicBool::new(false)));
        let mut app = Early::new(App { pipe: app, dropped: dropped.clone() });
        let (link, open) = if ahead {
            let start = timeout(limit, client::start(link, Ask::New, settings(), &mut entropy)).await;
            (None, Some(start.map_err(|_| failed(None))?.map_err(|e| failed(Some(e)))?))
        } else {
            (Some(link), None)
        };
        let over: Arc<Mutex<Option<Bad>>> = Arc::default();
        let away = Waits::default();
        // How long the server keeps the session, from its first word.
        let keeps = Arc::new(OnceLock::new());

        let connect = {
            let (inner, begun, over) = (inner.clone(), begun.clone(), over.clone());
            let refused: Arc<Mutex<Option<String>>> = Arc::default();
            move |ended: &Ended| {
                let (inner, told, said) = (inner.clone(), over.clone(), refused.clone());
                let word = last_word(ended).map(|(code, reason)| Bad::Closed(code, reason));
                let waited = !begun.load(Ordering::SeqCst);
                let last = word.or_else(|| waited.then(|| Bad::Lost(Error::lost(ended.end.loss()))));
                async move {
                    let stop = |why: Bad| {
                        *told.lock().unwrap_or_else(PoisonError::into_inner) = Some(why);
                        Next::Stop("no other connection".into())
                    };
                    if let Some(last) = last {
                        return stop(last);
                    }
                    match inner.dial(Asks::Resume).await {
                        Ok(dialed) if dialed.keeps => Next::Link(Link::start_shared(dialed.session, Vec::new(), WHO)),
                        Ok(_) => stop(Bad::Lost(Error::lost("the server keeps no session any more"))),
                        // The server has no such target any more.
                        Err(e) if e.class() == Class::Usage => stop(Bad::Lost(e)),
                        // The command of the session still runs: a sign-in that ended,
                        // or the page of another network, can pass within its time.
                        Err(e) => {
                            let text = e.to_string();
                            let before = said.lock().unwrap_or_else(PoisonError::into_inner).replace(text.clone());
                            if !e.again() && before.as_ref() != Some(&text) {
                                inner.warn(event::REFUSED, &e);
                            }
                            Next::Retry(text)
                        }
                    }
                }
            }
        };
        let note = {
            let (inner, begun, moved, away) = (inner.clone(), begun.clone(), moved.clone(), away.clone());
            let keeps = keeps.clone();
            let waits = move |at: Option<Away>| *away.lock().unwrap_or_else(PoisonError::into_inner) = at;
            move |note: Note| match note {
                Note::Lost { why } if begun.load(Ordering::SeqCst) => {
                    moved.store(true, Ordering::SeqCst);
                    let (since, time) = (Instant::now(), keeps.get().copied().unwrap_or(RESUME_DEADLINE));
                    waits(Some(Away { since, until: since + time }));
                    inner.say(event::AWAY, &format!("the session waits for a new connection: {why}"));
                }
                Note::Resumed { resent, after } => {
                    waits(None);
                    let after = after.as_secs();
                    inner.say(event::BACK, &format!("the session goes on after {after} s, {resent} bytes sent again"));
                }
                _ => {}
            }
        };
        let (here, mut gone) = watch::channel(());
        let hearing = Arc::new(Hearing::default());
        let leaves = hearing.clone();
        tokio::spawn(async move {
            let run = Box::pin(async {
                let client = match (open, link) {
                    (Some(client), _) => client,
                    (None, link) => {
                        let link = link.expect("a link that is not open yet");
                        match timeout(limit, opens(link, &mut app, &mut entropy)).await {
                            Ok(Ok(client)) => client,
                            Ok(Err(e)) => return Err(Bad::Lost(failed(Some(e)))),
                            Err(_) => return Err(Bad::Lost(failed(None))),
                        }
                    }
                };
                // A ping at once: the server keeps a session for its whole time when it
                // knows that the client has it.
                hearing.ask_now();
                let client = client.with_hearing(hearing);
                let time = client.established().and_then(|established| established.peer_deadline);
                let _ = keeps.set(time.unwrap_or(RESUME_DEADLINE));
                let outcome = resume::run(client, app, connect, note, &mut entropy).await;
                let told = over.lock().unwrap_or_else(PoisonError::into_inner).take();
                result(outcome, told)
            });
            let ended = tokio::select! {
                ended = run => ended,
                () = async {
                    while gone.changed().await.is_ok() {}
                    sleep(LEFT).await;
                    leaves.leave();
                    sleep(LEFT).await;
                } => Ok(()),
            };
            tell.send_replace(Some(ended));
        });
        Ok(Layered { pipe, done, begun, moved, away, dropped, _here: here })
    }
}

/// How the session ended. `failed` is what ended the tries of this end.
fn result(outcome: Outcome, failed: Option<Bad>) -> Result<(), Bad> {
    let Outcome::Layer(ended) = outcome else { return Err(Bad::Lost(Error::lost("the server keeps no session"))) };
    match ended.end {
        End::LocalEnd => Ok(()),
        End::Closed(reason) if reason.is_empty() => Ok(()),
        End::Closed(reason) => {
            let word =
                [READ_FAILED, WRITE_FAILED].iter().find_map(|lead| reason.strip_prefix(lead)?.strip_prefix(": "));
            Err(Bad::Closed(code::ERROR, word.unwrap_or(&reason).to_string()))
        }
        End::GaveUp(gave_up) => Err(failed.unwrap_or_else(|| Bad::Lost(Error::lost(gave_up.reason)))),
        end => Err(Bad::Lost(Error::lost(end.loss()))),
    }
}

/// Until the session ended, and how.
pub(crate) async fn ended(done: &mut Done) -> Result<(), Bad> {
    match done.wait_for(Option::is_some).await {
        Ok(ended) => ended.clone().unwrap_or(Ok(())),
        Err(_) => Err(Bad::Lost(Error::lost("the runtime of the caller stopped"))),
    }
}

#[cfg(all(test, unix))]
#[path = "silence_tests.rs"]
mod silence_tests;
#[cfg(all(test, unix))]
#[path = "storm_tests.rs"]
mod storm_tests;
#[cfg(all(test, unix))]
#[path = "session_tests.rs"]
mod tests;
