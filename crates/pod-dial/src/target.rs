//! One target of a server, and its dial.

use std::ffi::OsString;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::backoff::CONNECT_TIMEOUT;
use pod_core::{Class, Event, Events, NoEvents, Stage, Target as Far};
use pod_ws::url::{Asking, WsUrl, dial_hearing};
use pod_ws::{ConnectError, Headers, Limits, RelaySession, Trust, Way};
use tokio::sync::OnceCell;
use tokio::time::Instant;

use crate::command::For;
use crate::guard::guarded;
use crate::hold::{Ahead, Held, Place, Times};
use crate::near::Near;
use crate::session::{self, Layered};
use crate::{Config, Error, Stream, secret};

/// The reader of the caller's environment: for the variables of the command.
pub type Variables = dyn Fn(&str) -> Option<OsString> + Send + Sync;

/// A session with the server.
pub(crate) type Session = Arc<RelaySession<pod_ws::url::Stream>>;

/// The kinds of the events of a [`Target`]. Each text names the target, and has
/// no secret.
pub mod event {
    /// A connection was opened for a caller.
    pub const DIALED: &str = "dial.dialed";
    /// A connection waits ahead.
    pub const WAITING: &str = "dial.waiting";
    /// A caller got the connection that waited.
    pub const TAKEN: &str = "dial.taken";
    /// A new connection waits in the place of an old one.
    pub const RENEWED: &str = "dial.renewed";
    /// The connection that waited ended, or its proof failed.
    pub const LOST: &str = "dial.lost";
    /// A dial of a connection ahead failed, and comes again.
    pub const FAILED: &str = "dial.failed";
    /// The server refused the credentials.
    pub const REFUSED: &str = "dial.refused";
    /// A connection ended before the target sent a byte, and the stream dials
    /// the one time more.
    pub const AGAIN: &str = "dial.again";
    /// The WebSocket of an open session broke, and the session waits for a new
    /// one.
    pub const AWAY: &str = "dial.away";
    /// A new WebSocket carries the session, and no byte is lost.
    pub const BACK: &str = "dial.back";
    /// The dials go through a proxy, or directly: at the first dial and at each
    /// change. The text has no user and no password of the proxy.
    pub const PROXY: &str = "dial.proxy";
}

/// The query of a connection that waits, and the header with the answer of a
/// server that lets it wait.
const LAZY: (&str, &str, &str) = ("dial=lazy", "X-Podportal-Dial", "lazy");

/// The largest message of the server that a session takes.
const MESSAGE: usize = 1 << 20;

/// The defaults of [`Route::idle`] and [`Route::stall`].
const IDLE: Duration = Duration::from_secs(60);
pub(crate) const STALL: Duration = Duration::from_secs(900);

/// What the caller brings to each dial.
#[derive(Clone)]
pub struct Route {
    /// The way out: the TLS, the dialer with its proxy, and the user agent. The
    /// headers of the way are not sent.
    pub way: Way,
    /// The roots. A `ca_file` of the config adds to them.
    pub trust: Trust,
    /// The sink of the events ([`event`]).
    pub events: Arc<dyn Events>,
    /// The environment for the command of the config.
    pub variables: Arc<Variables>,
    /// The bound of each step of a dial: 20 s.
    pub limit: Duration,
    /// The bound of a stream on which the server is silent: 60 s. The server
    /// sends a ping each 20 s, also while its target takes no bytes, and this
    /// end sends one after 20 s of silence. The time in which the caller takes
    /// no bytes does not count.
    pub idle: Option<Duration>,
    /// The bound of a write while the server lives and its target takes no
    /// bytes: 15 minutes. The server has one too (`--stall-after`), and says
    /// `target_stalled`.
    pub stall: Duration,
    /// Ask the server to keep the session after a broken WebSocket: yes. A server
    /// with no `--resume` gives a plain connection.
    pub resume: bool,
    /// The times of a connection that waits ahead.
    pub ahead: Ahead,
}

impl Route {
    /// A route of `way` and `trust`, with no events and with no variable for
    /// the command.
    pub fn new(way: Way, trust: Trust) -> Route {
        let (events, variables) = (Arc::new(NoEvents), Arc::new(|_: &str| None));
        let (limit, idle, ahead) = (CONNECT_TIMEOUT, Some(IDLE), Ahead::default());
        Route { way, trust, events, variables, limit, idle, stall: STALL, resume: true, ahead }
    }
}

impl std::fmt::Debug for Route {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("Route");
        shown.field("way", &self.way).field("trust", &self.trust).field("limit", &self.limit).field("idle", &self.idle);
        shown.field("stall", &self.stall);
        shown.finish_non_exhaustive()
    }
}

/// One target of a server. A clone is the same target, with the same
/// connection that waits.
#[derive(Clone)]
pub struct Target(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
    pub(crate) config: Arc<Config>,
    name: String,
    url: WsUrl,
    /// The roots of the route, with those of the config.
    trust: OnceCell<Trust>,
    /// The proxy of the last dial, for its event.
    proxy: Mutex<Option<String>>,
    /// The last dial did not reach the server.
    dark: AtomicBool,
    pub(crate) route: Route,
    pub(crate) place: Place,
}

/// What a dial is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asks {
    /// A session for a caller.
    Now,
    /// One that waits ahead.
    Lazy,
    /// One more WebSocket of a session.
    Resume,
}

/// An open session.
pub(crate) struct Dialed {
    pub(crate) session: Session,
    /// The server dials the target at the first byte.
    pub(crate) lazy: bool,
    /// The server keeps the session after this WebSocket.
    pub(crate) keeps: bool,
    /// The session that outlives this WebSocket.
    pub(crate) layer: Option<Layered>,
    /// When the command of the config succeeded for it.
    pub(crate) proved: Instant,
    /// The count of the changes for the user before it.
    pub(crate) changes: u64,
}

impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target").field("name", &self.0.name).field("url", &self.0.config.shown()).finish()
    }
}

impl Target {
    /// The target `name` of the server of `config`. Nothing is dialed.
    pub fn new(config: Arc<Config>, name: &str, mut route: Route) -> Result<Target, Error> {
        pod_core::names::check_named(name, "the name of a target")
            .map_err(|why| Error::new("usage", Stage::Host, Class::Usage, why))?;
        let mut url = config.url.clone();
        url.target = format!("{}/{name}", url.target.trim_end_matches('/'));
        let prove = config.runs.as_ref().and_then(|runs| runs.command.proof);
        let times = Times { ahead: route.ahead, prove };
        let (trust, proxy, place, name) = (OnceCell::new(), Mutex::default(), Place::new(times), name.to_string());
        if !url.tls {
            route.way.dial = Arc::new(Near(route.way.dial.clone()));
        }
        Ok(Target(Arc::new(Inner { config, name, url, trust, proxy, dark: AtomicBool::new(false), route, place })))
    }

    /// The name of the target.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// A stream to the target: the connection that waits, or a new one. Two
    /// callers never get one connection. A drop of the future gives the dial up.
    pub async fn open(&self) -> Result<Stream, Error> {
        if let Some((session, layer)) = self.0.taken() {
            self.0.say(event::TAKEN, "a connection that waited is in use");
            return Ok(Stream::start(self.0.clone(), (session, layer), true));
        }
        self.dial().await
    }

    /// A stream over a new connection, whether or not one waits: for a caller
    /// that wants fresh credentials.
    pub async fn dial(&self) -> Result<Stream, Error> {
        // On the heap: the future of a caller stays small.
        let dialed = Box::pin(self.0.dial(Asks::Now)).await?;
        self.0.say(event::DIALED, "a connection is open");
        Ok(Stream::start(self.0.clone(), (dialed.session, dialed.layer), false))
    }

    /// Keep one connection open ahead of each [`Target::open`], until the
    /// [`Held`] is dropped. It starts a task on the runtime of the caller. A
    /// second [`Held`] of one target waits for the end of the first one.
    pub fn hold(&self) -> Held {
        Held::start(self.0.clone())
    }
}

impl Inner {
    pub(crate) fn say(&self, kind: &'static str, words: &str) {
        self.route.events.event(Event::info(kind, format!("{}: {words}", self.name)));
    }

    pub(crate) fn warn(&self, kind: &'static str, e: &Error) {
        self.route.events.event(Event::warn(kind, format!("{}: {e}", self.name)));
    }

    /// When the command last proved the right to a connection that waits: a
    /// success of the last half of the time between two proofs, or a new one.
    pub(crate) async fn prove(&self) -> Result<Instant, Error> {
        let Some(runs) = &self.config.runs else { return Ok(Instant::now()) };
        runs.prove(self.place.times.prove.unwrap_or_default() / 2, &self.route.variables).await
    }

    /// The roots of the route, and those of the `ca_file` of the config: a
    /// company that signs TLS again has a certificate of its own beside the
    /// ones of the system. Read one time, so that TLS resumes.
    async fn trusted(&self) -> Result<Trust, Error> {
        let Some(file) = self.config.ca_file.clone() else { return Ok(self.route.trust.clone()) };
        let (tls, trust) = (self.route.way.tls.clone(), self.route.trust.clone());
        // The stores of the system are files, or a service of the host.
        let read = tokio::task::spawn_blocking(move || {
            guarded(&file)?;
            let trust = || Trust::caller(tls.client_config(&both(&tls, &trust, &file)?)?);
            trust().map_err(|e| Error::config(format!("the ca_file: {e}")))
        });
        read.await.map_err(|_| Error::config("the read of the ca_file did not end"))?
    }

    /// Say which proxy the dials take, when it is another one than before.
    fn tell_proxy(&self, way: &Way) {
        let label = way.dial.proxy_label(&Far::new(&self.url.host, self.url.port)).unwrap_or_default();
        let before = self.proxy.lock().unwrap_or_else(PoisonError::into_inner).replace(label.clone());
        if before.as_ref() != Some(&label) {
            let words = if label.is_empty() { "through no proxy".into() } else { format!("through the proxy {label}") };
            self.say(event::PROXY, &words);
        }
    }

    /// A new session. The server refused the credentials: the command runs one
    /// time again, as a cookie can end between two dials. A second refusal is the
    /// answer to each later dial for a time, with no run and no dial.
    pub(crate) async fn dial(self: &Arc<Inner>, asks: Asks) -> Result<Dialed, Error> {
        let account = &self.config.account;
        if let Some(e) = account.braked(&self.name) {
            return Err(e);
        }
        let changes = account.changes();
        let mut dialed = self.once(asks, For::Dial).await;
        if let Some(e) = dialed.as_ref().err().filter(|e| e.of_credentials()) {
            self.warn(event::REFUSED, e);
            if self.config.runs.is_some() {
                dialed = self.once(asks, For::Refused).await;
            }
        }
        match &dialed {
            Ok(_) => account.took(&self.name),
            // A change meanwhile is a new sign-in, which nobody refused.
            Err(e) if e.of_credentials() && account.changes() == changes => account.refused(&self.name, e),
            Err(_) => {}
        }
        self.dark.store(dialed.as_ref().is_err_and(Error::of_network), Ordering::SeqCst);
        dialed
    }

    /// Whether the server can be reached at all, after a dial that did not reach
    /// it: a host with no network must not run the command for each try.
    async fn lit(&self, way: &Way, asks: Asks) -> Result<(), Error> {
        // The layer gives a try up before the dial fails, and nothing says so here:
        // the next one looks first, until one reached the server.
        let dark = match asks {
            Asks::Resume => self.dark.swap(true, Ordering::SeqCst),
            _ => self.dark.load(Ordering::SeqCst),
        };
        if self.config.runs.is_none() || !dark {
            return Ok(());
        }
        let tcp = way.tcp(&self.url.host, self.url.port, self.route.limit).await;
        tcp.map(drop).map_err(|e| Error::dial(&self.url, &ConnectError::Dial(e)))
    }

    async fn once(self: &Arc<Inner>, asks: Asks, why: For) -> Result<Dialed, Error> {
        // A config that cannot work runs no command.
        let trust = self.trust.get_or_try_init(|| self.trusted()).await?;
        self.tell_proxy(&self.route.way);
        self.lit(&self.route.way, asks).await?;
        let changes = self.config.account.changes();
        let secrets = Arc::new(secret::headers(&self.config, why, &self.route.variables).await?);
        let (proved, given) = (Instant::now(), secrets.clone());
        // In cleartext to the loopback alone: the config takes no other ws://.
        let headers = Headers::new(move |_| given.to_vec()).in_cleartext(true);
        let way = self.route.way.clone().with_headers(headers);
        let mut url = self.url.clone();
        let session = match asks {
            Asks::Resume => Some("session=resume"),
            _ => self.route.resume.then_some("session=new"),
        };
        let query = [(asks == Asks::Lazy).then_some(LAZY.0), session];
        for (part, sign) in query.into_iter().flatten().zip(['?', '&']) {
            url.target.push(sign);
            url.target.push_str(part);
        }
        let limits = Limits { message: MESSAGE, frame: MESSAGE };
        // An upgrade does not go over HTTP/2.
        let asking = Asking { alpn: &[b"http/1.1"], limits, ..Asking::default() };
        // The silence of the server is the look of the stream or of the wait.
        let times = (self.route.limit, None);
        let dialed = dial_hearing(&url, &asking, &[LAZY.1, session::HEADER.0], &way, trust, times).await;
        let (session, heard) = dialed.map_err(|e| Error::dial(&self.url, &e).masked(&secrets))?;
        let session = session.with_write_timeout(self.route.stall);
        let said = |n: usize, word: &str| {
            heard.get(n).and_then(Option::as_ref).is_some_and(|heard| heard.eq_ignore_ascii_case(word))
        };
        let lazy = asks == Asks::Lazy && said(0, LAZY.2);
        let (session, keeps) = (Arc::new(session), said(1, session::HEADER.1));
        let layer = match keeps && asks != Asks::Resume {
            true => Some(Layered::open(self, &session, asks == Asks::Lazy).await?),
            false => None,
        };
        Ok(Dialed { session, lazy, keeps, layer, proved, changes })
    }
}

/// The roots of `trust`, and those of the file `more`.
fn both(tls: &pod_tls::Context, trust: &Trust, more: &std::path::Path) -> Result<pod_tls::TlsRoots, pod_tls::Error> {
    let mut roots = tls.roots_for(trust)?;
    roots.roots.roots.extend(pod_tls::roots_from_bundle(more)?.roots.roots);
    Ok(roots)
}

#[cfg(test)]
#[path = "target_tests.rs"]
mod tests;
