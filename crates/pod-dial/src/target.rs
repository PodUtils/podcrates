//! One target of a server, and its dial.

use std::ffi::OsString;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use pod_core::backoff::CONNECT_TIMEOUT;
use pod_core::{Class, Event, Events, NoEvents, Stage, Target as Far};
use pod_ws::url::{Asking, WsUrl, dial_hearing};
use pod_ws::{Headers, Limits, RelaySession, Trust, Way};
use tokio::sync::OnceCell;
use tokio::time::Instant;

use crate::command::For;
use crate::hold::{Ahead, Held, Place, Times};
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
    /// The dials go through a proxy, or directly: at the first dial and at each
    /// change. The text has no user and no password of the proxy.
    pub const PROXY: &str = "dial.proxy";
}

/// The query of a connection that waits, and the header with the answer of a
/// server that lets it wait.
const LAZY: (&str, &str, &str) = ("?dial=lazy", "X-Podportal-Dial", "lazy");

/// The largest message of the server that a session takes.
const MESSAGE: usize = 1 << 20;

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
    /// The bound of a stream on which the server is silent: none. The server
    /// sends a ping each 20 s.
    pub idle: Option<Duration>,
    /// The times of a connection that waits ahead.
    pub ahead: Ahead,
}

impl Route {
    /// A route of `way` and `trust`, with no events and with no variable for
    /// the command.
    pub fn new(way: Way, trust: Trust) -> Route {
        let (events, variables) = (Arc::new(NoEvents), Arc::new(|_: &str| None));
        Route { way, trust, events, variables, limit: CONNECT_TIMEOUT, idle: None, ahead: Ahead::default() }
    }
}

impl std::fmt::Debug for Route {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("Route");
        shown.field("way", &self.way).field("trust", &self.trust).field("limit", &self.limit).field("idle", &self.idle);
        shown.finish_non_exhaustive()
    }
}

/// One target of a server. A clone is the same target, with the same
/// connection that waits.
#[derive(Clone)]
pub struct Target(pub(crate) Arc<Inner>);

pub(crate) struct Inner {
    config: Arc<Config>,
    name: String,
    url: WsUrl,
    /// The roots of the route, with those of the config.
    trust: OnceCell<Trust>,
    /// The proxy of the last dial, for its event.
    proxy: Mutex<Option<String>>,
    route: Route,
    pub(crate) place: Place,
}

/// An open session.
pub(crate) struct Dialed {
    pub(crate) session: Session,
    /// The server dials the target at the first byte.
    pub(crate) lazy: bool,
    /// When the command of the config succeeded for it.
    pub(crate) proved: Instant,
}

impl std::fmt::Debug for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Target").field("name", &self.0.name).field("url", &self.0.config.shown()).finish()
    }
}

impl Target {
    /// The target `name` of the server of `config`. Nothing is dialed.
    pub fn new(config: Arc<Config>, name: &str, route: Route) -> Result<Target, Error> {
        pod_core::names::check_named(name, "the name of a target")
            .map_err(|why| Error::new("usage", Stage::Host, Class::Usage, why))?;
        let mut url = config.url.clone();
        url.target = format!("{}/{name}", url.target.trim_end_matches('/'));
        let prove = config.runs.as_ref().and_then(|runs| runs.command.proof);
        let times = Times { ahead: route.ahead, prove };
        let (trust, proxy, place, name) = (OnceCell::new(), Mutex::default(), Place::new(times), name.to_string());
        Ok(Target(Arc::new(Inner { config, name, url, trust, proxy, route, place })))
    }

    /// The name of the target.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// A stream to the target: the connection that waits, or a new one. Two
    /// callers never get one connection. A drop of the future gives the dial up.
    pub async fn open(&self) -> Result<Stream, Error> {
        if let Some(session) = self.0.taken() {
            self.0.say(event::TAKEN, "a connection that waited is in use");
            return Ok(Stream::start(self.0.clone(), session, true));
        }
        self.dial().await
    }

    /// A stream over a new connection, whether or not one waits: for a caller
    /// that wants fresh credentials.
    pub async fn dial(&self) -> Result<Stream, Error> {
        let dialed = self.0.dial(false).await?;
        self.0.say(event::DIALED, "a connection is open");
        Ok(Stream::start(self.0.clone(), dialed.session, false))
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

    /// One run of the command for the proof.
    pub(crate) async fn prove(&self) -> Result<Instant, Error> {
        if let Some(runs) = &self.config.runs {
            runs.run(For::Proof, &self.route.variables).await?;
        }
        Ok(Instant::now())
    }

    /// The roots of the route, and those of the `ca_file` of the config: a
    /// company that signs TLS again has a certificate of its own beside the
    /// ones of the system. Read one time, so that TLS resumes.
    async fn trusted(&self) -> Result<Trust, Error> {
        let Some(file) = self.config.ca_file.clone() else { return Ok(self.route.trust.clone()) };
        let (tls, trust) = (self.route.way.tls.clone(), self.route.trust.clone());
        // The stores of the system are files, or a service of the host.
        let read = tokio::task::spawn_blocking(move || Trust::caller(tls.client_config(&both(&tls, &trust, &file)?)?));
        let read = read.await.map_err(|_| Error::config("the read of the ca_file did not end"))?;
        read.map_err(|e| Error::config(format!("the ca_file: {e}")))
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
    /// time again, as a cookie can end between two dials.
    pub(crate) async fn dial(&self, lazy: bool) -> Result<Dialed, Error> {
        match self.once(lazy, For::Dial).await {
            Err(e) if e.of_credentials() => {
                self.warn(event::REFUSED, &e);
                if self.config.runs.is_none() {
                    return Err(e);
                }
                self.once(lazy, For::Refused).await
            }
            dialed => dialed,
        }
    }

    async fn once(&self, lazy: bool, why: For) -> Result<Dialed, Error> {
        let secrets = secret::headers(&self.config, why, &self.route.variables).await?;
        let proved = Instant::now();
        // In cleartext to the loopback alone: the config takes no other ws://.
        let headers = Headers::new(move |_| secrets.clone()).in_cleartext(true);
        let way = self.route.way.clone().with_headers(headers);
        let mut url = self.url.clone();
        if lazy {
            url.target.push_str(LAZY.0);
        }
        let limits = Limits { message: MESSAGE, frame: MESSAGE };
        // An upgrade does not go over HTTP/2.
        let asking = Asking { alpn: &[b"http/1.1"], limits, ..Asking::default() };
        let times = (self.route.limit, self.route.idle);
        let trust = self.trust.get_or_try_init(|| self.trusted()).await?;
        self.tell_proxy(&way);
        let dialed = dial_hearing(&url, &asking, LAZY.1, &way, trust, times).await;
        let (session, heard) = dialed.map_err(|e| Error::dial(&self.url, &e))?;
        let lazy = lazy && heard.is_some_and(|heard| heard.eq_ignore_ascii_case(LAZY.2));
        Ok(Dialed { session: Arc::new(session), lazy, proved })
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
