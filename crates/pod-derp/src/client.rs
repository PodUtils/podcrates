//! The client of the DERP road: a connection to the node's server, under a
//! key of this run's, and a link of the resumable layer on it; after each
//! lost link a new one, on the connection while it lives, else on a new
//! one. The ticket's server is first; then, for a server of the fleet, the
//! others of the fleet, where a node whose home went away calls the next
//! one home. The node's key, which the client sends to, is the ticket's; the
//! end-to-end channel above the layer checks the node's identity.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_core::entropy::{NoRandom, OsEntropy};
use pod_core::{Class, Event, Events, Failure, Stage};
use pod_session::client::{self, Outcome};
use pod_session::resume::{self, Next, Note};
use pod_session::{Ask, Ended, Hearing, Settings};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Mutex;

use super::conn::{Conn, Setup};
use super::dial::Dial;
use super::key::{Key, Secret};
use super::link::{Link, Miss, OPEN_LIMIT};
use super::servers::{self, Server};
use super::ticket::Ticket;
use crate::Names;

/// The kind of the event of a server that an attempt of [`Dialer::link`]
/// missed: its name, and why (no answer in its limit, `NOT_HERE`, a refusal).
pub const MISSED: &str = "derp.missed";

/// Where an attempt is, for the failure of an attempt that the bound ended.
struct Progress {
    first: AtomicUsize,
    /// The place of the server in the attempt, or `usize::MAX` for none.
    trying: AtomicUsize,
}

impl Default for Progress {
    fn default() -> Progress {
        Progress { first: AtomicUsize::new(0), trying: AtomicUsize::new(usize::MAX) }
    }
}

/// A duration for a line: `2 s`, or `0.5 s` when it is not whole.
fn secs(d: Duration) -> String {
    if d.subsec_nanos() == 0 { format!("{} s", d.as_secs()) } else { format!("{:.1} s", d.as_secs_f64()) }
}

/// The links of one client to one node.
pub struct Dialer {
    node: Key,
    servers: Vec<Server>,
    dial: Dial,
    secret: Arc<Secret>,
    events: Arc<dyn Events>,
    names: Names,
    /// The ticket's own server, where the node is at home.
    home: Server,
    /// The bound of each [`Dialer::link`], across the servers.
    bound: Option<Duration>,
    /// The connection, and the place of its server in `servers`.
    conn: Mutex<Option<(usize, Conn)>>,
}

impl Dialer {
    /// The dialer of the node of `ticket`, with a key of this run's: the
    /// ticket's server, then the rest of `fleet` when the server is of it
    /// ([`servers::for_client_in`]).
    pub fn new(
        ticket: &Ticket,
        fleet: &[Server],
        dial: Dial,
        events: Arc<dyn Events>,
        names: Names,
    ) -> Result<Dialer, NoRandom> {
        Dialer::with_servers(ticket, servers::for_client_in(&ticket.server, fleet), dial, events, names)
    }

    /// [`Dialer::new`], trying `servers` in their order: the ticket's server
    /// and the rest of the user's list, by [`servers::for_client_in`]. With
    /// no servers, the ticket's server and, when it is of the operator's DERP
    /// relay, the rest of [`servers::operator`].
    pub fn with_servers(
        ticket: &Ticket,
        servers: Vec<Server>,
        dial: Dial,
        events: Arc<dyn Events>,
        names: Names,
    ) -> Result<Dialer, NoRandom> {
        let secret = Arc::new(Secret::random(&mut OsEntropy)?);
        let servers =
            if servers.is_empty() { servers::for_client_in(&ticket.server, &servers::operator()) } else { servers };
        let home = ticket.server.clone();
        Ok(Dialer {
            node: ticket.derp,
            servers,
            dial,
            secret,
            events,
            names,
            home,
            bound: None,
            conn: Mutex::new(None),
        })
    }

    /// Bound each [`Dialer::link`] (and so each link of [`carry`]) to
    /// `bound` across its servers. With no bound, each server has
    /// [`OPEN_LIMIT`] and the attempt ends after the last one.
    #[must_use]
    pub fn with_bound(mut self, bound: Duration) -> Dialer {
        self.bound = Some(bound);
        self
    }

    /// The servers, in the order that this client tries them.
    pub fn servers(&self) -> &[Server] {
        &self.servers
    }

    /// This client's key on the servers, for this run.
    pub fn key(&self) -> Key {
        self.secret.public()
    }

    /// The server of the connection, while one lives.
    pub async fn server(&self) -> Option<Server> {
        let slot = self.conn.lock().await;
        slot.as_ref().filter(|(_, conn)| conn.why_ended().is_none()).map(|(_, conn)| conn.server().clone())
    }

    /// A new link to the node, which it answered: at the server of the
    /// connection while it lives, then at each other server in turn; else
    /// why none answered (stage `Relay`, class `Unavailable`). Each server
    /// that is missed is an event ([`MISSED`]). With a bound
    /// ([`Dialer::with_bound`]) the whole attempt ends in it, as
    /// [`Dialer::link_within`] does. A `NOT_HERE` of the ticket's own server
    /// ends the attempt there: the failure has the class `NotFound`.
    pub async fn link(&self) -> Result<Link, Failure> {
        match self.bound {
            Some(bound) => self.link_within(bound).await,
            None => self.attempt(&Progress::default()).await,
        }
    }

    /// [`Dialer::link`], with `bound` for the whole attempt across the
    /// servers. An attempt that runs out is dropped: its link ends with a
    /// `RESET`. Its failure (stage `Relay`, class `Timeout`) names the first
    /// server and the bound.
    pub async fn link_within(&self, bound: Duration) -> Result<Link, Failure> {
        let progress = Progress::default();
        if let Ok(done) = tokio::time::timeout(bound, self.attempt(&progress)).await {
            return done;
        }
        let first = &self.servers[progress.first.load(Ordering::Relaxed).min(self.servers.len() - 1)];
        let trying = progress.trying.load(Ordering::Relaxed);
        if let Some(server) = self.servers.get(trying) {
            let text = format!("DERP server {server}: the node did not answer when the bound of {} ended", secs(bound));
            self.events.event(Event::info(MISSED, text));
        }
        let text = format!(
            "the node did not answer through {first} or the servers after it in {}: it may be offline",
            secs(bound)
        );
        Err(Failure::new(Stage::Relay, Class::Timeout, text))
    }

    async fn attempt(&self, progress: &Progress) -> Result<Link, Failure> {
        let mut slot = self.conn.lock().await;
        let first = slot.as_ref().map_or(0, |(at, _)| *at);
        progress.first.store(first, Ordering::Relaxed);
        let mut missed = Vec::new();
        for turn in 0..self.servers.len() {
            let at = (first + turn) % self.servers.len();
            progress.trying.store(at, Ordering::Relaxed);
            let live = slot.as_ref().filter(|(on, conn)| *on == at && conn.why_ended().is_none());
            let conn = match live {
                Some((_, conn)) => conn.clone(),
                None => {
                    if let Some((_, old)) = slot.take() {
                        old.close();
                    }
                    match self.connect(at).await {
                        Ok(conn) => {
                            *slot = Some((at, conn.clone()));
                            conn
                        }
                        Err(why) => {
                            self.missed(&mut missed, at, &why.chain());
                            continue;
                        }
                    }
                }
            };
            let link = match conn.open_link(self.node, &mut OsEntropy) {
                Ok(link) => link,
                Err(why) => {
                    self.missed(&mut missed, at, &why.chain());
                    continue;
                }
            };
            match link.opened().await {
                Ok(()) => return Ok(link),
                Err(why) => {
                    let server = &self.servers[at];
                    let miss = link.miss();
                    let said = match miss {
                        Some(Miss::Silent) => format!("the node did not answer in {}", secs(OPEN_LIMIT)),
                        Some(Miss::NotHere) => "the node is not connected there (NOT_HERE)".to_string(),
                        None => why.clone(),
                    };
                    self.events.event(Event::info(MISSED, format!("DERP server {server}: {said}")));
                    if miss == Some(Miss::NotHere) && *server == self.home {
                        let text = format!(
                            "the node is not connected to its DERP server {server} (NOT_HERE): it is offline, \
                             and the other servers cannot reach it"
                        );
                        return Err(Failure::new(Stage::Relay, Class::NotFound, text));
                    }
                    missed.push(format!("{server}: {why}"));
                }
            }
        }
        let text = format!("no link to the node: {}", missed.join("; "));
        Err(Failure::new(Stage::Relay, Class::Unavailable, text))
    }

    /// The server at `at` is missed, for `why`.
    fn missed(&self, missed: &mut Vec<String>, at: usize, why: &str) {
        let server = &self.servers[at];
        self.events.event(Event::info(MISSED, format!("DERP server {server}: no link: {why}")));
        missed.push(why.to_string());
    }

    async fn connect(&self, at: usize) -> Result<Conn, Failure> {
        let server = self.servers[at].clone();
        let io = (self.dial)(&server).await?;
        let (events, names) = (self.events.clone(), self.names.clone());
        let setup = Setup { secret: self.secret.clone(), serves: false, events, names };
        Conn::start(server, io, setup).await
    }

    /// End the connection, if there is one.
    pub async fn close(&self) {
        if let Some((_, conn)) = self.conn.lock().await.take() {
            conn.close();
        }
    }
}

/// Carry `app` to the node of `dialer`: the first link and the layer's
/// handshake on it, then a new link after each lost one, until the session
/// ends. `note` hears each step of the session across links.
pub async fn carry<A, N>(dialer: &Dialer, app: A, settings: Settings, note: N) -> Result<Outcome, Failure>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    carry_heard(dialer, app, settings, note, Arc::default()).await
}

/// [`carry`], with the session's `hearing`, which a notice of the far end's
/// silence reads.
pub async fn carry_heard<A, N>(
    dialer: &Dialer,
    app: A,
    settings: Settings,
    note: N,
    hearing: Arc<Hearing>,
) -> Result<Outcome, Failure>
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    let first = dialer.link().await?;
    let client = client::start(first, Ask::New, settings, &mut OsEntropy).await.map_err(Failure::from)?;
    let client = client.with_hearing(hearing);
    let connect = |_: &Ended| async move {
        match dialer.link().await {
            Ok(link) => Next::Link(link),
            Err(why) => Next::Retry(why.chain()),
        }
    };
    Ok(resume::run(client, app, connect, note, &mut OsEntropy).await)
}
