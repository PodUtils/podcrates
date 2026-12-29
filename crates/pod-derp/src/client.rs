//! The client of the DERP road: a connection to the node's server, under a
//! key of this run's, and a link of the resumable layer on it; after each
//! lost link a new one, on the connection while it lives, else on a new
//! one. The ticket's server is first; then, for a server of the fleet, the
//! others of the fleet, where a node whose home went away calls the next
//! one home. The node's key, which the client sends to, is the ticket's; the
//! end-to-end channel above the layer checks the node's identity.

use futures_util::stream::{FuturesUnordered, StreamExt};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::Instant;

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

const PARALLEL: usize = 4;
const HEAD_START: Duration = Duration::from_secs(1);
const STAGGER: Duration = Duration::from_millis(500);
/// Allow an OPEN retransmission while other servers wait for a slot.
const SEARCH_OPEN: Duration = Duration::from_secs(1);

/// A losing attempt must stop the wire tasks, including the link driver.
struct Candidate(Option<Conn>);

impl Drop for Candidate {
    fn drop(&mut self) {
        if let Some(conn) = &self.0 {
            conn.close();
        }
    }
}

#[derive(Default)]
struct Search {
    asked: Vec<(usize, Option<(Class, String)>)>,
}

impl Search {
    fn miss(&mut self, dialer: &Dialer, turn: usize, failure: (Class, String)) {
        let (at, result) = &mut self.asked[turn];
        dialer.events.event(Event::info(MISSED, format!("DERP server {}: {}", dialer.servers[*at], failure.1)));
        *result = Some(failure);
    }

    fn failure(&self, servers: &[Server], bound: Option<Duration>) -> Failure {
        let mut reasons = Vec::new();
        let mut absent = !self.asked.is_empty();
        for (at, result) in &self.asked {
            let server = &servers[*at];
            let (class, why) =
                result.as_ref().map_or((Class::Timeout, "did not answer before the bound"), |(c, s)| (*c, s.as_str()));
            absent &= class == Class::NotFound;
            reasons.push(format!("{server}: {why}"));
        }
        let count = self.asked.len();
        let detail = reasons.join("; ");
        let mut text = format!("asked {count} DERP servers for the node: {detail}");
        let class = if let Some(bound) = bound {
            text.push_str(&format!(" (bound {})", secs(bound)));
            Class::Timeout
        } else if absent {
            Class::NotFound
        } else {
            Class::Unavailable
        };
        Failure::new(Stage::Relay, class, text)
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
        let mut servers =
            if servers.is_empty() { servers::for_client_in(&ticket.server, &servers::operator()) } else { servers };
        // Two logins with the same key on one server can evict each other.
        let mut seen = std::collections::HashSet::new();
        servers.retain(|server| seen.insert(server.clone()));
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
    /// `bound` across its servers, including time spent waiting for the dialer.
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
    /// connection while it lives, then in a staggered search; else
    /// why none answered (stage `Relay`, class `Unavailable`). Each server
    /// that is missed is an event ([`MISSED`]). With a bound
    /// ([`Dialer::with_bound`]) the whole attempt ends in it, as
    /// [`Dialer::link_within`] does. If all servers answer `NOT_HERE`, the failure has class `NotFound`.
    pub async fn link(&self) -> Result<Link, Failure> {
        match self.bound {
            Some(bound) => self.link_within(bound).await,
            None => self.attempt(&mut Search::default()).await,
        }
    }

    /// [`Dialer::link`], with `bound` for the whole attempt across the
    /// servers. Its timeout names the servers asked, their replies and the bound.
    pub async fn link_within(&self, bound: Duration) -> Result<Link, Failure> {
        let mut search = Search::default();
        if let Ok(done) = tokio::time::timeout(bound, self.attempt(&mut search)).await {
            return done;
        }
        for (at, result) in &search.asked {
            if result.is_none() {
                self.events.event(Event::info(
                    MISSED,
                    format!("DERP server {}: did not answer before the bound", self.servers[*at]),
                ));
            }
        }
        Err(search.failure(&self.servers, Some(bound)))
    }

    async fn attempt(&self, search: &mut Search) -> Result<Link, Failure> {
        let mut slot = self.conn.lock().await;
        let mut live = slot.take().filter(|(_, conn)| conn.why_ended().is_none());
        if self.servers.len() == 1 {
            search.asked.push((0, None));
            let result = async {
                let conn = self.connection(0, live.take().map(|(_, c)| c)).await?;
                *slot = Some((0, conn.clone()));
                self.open(&conn, OPEN_LIMIT).await
            }
            .await;
            return result.map_err(|why| {
                search.miss(self, 0, why);
                search.failure(&self.servers, None)
            });
        }
        let first =
            live.as_ref().map(|(at, _)| *at).or_else(|| self.servers.iter().position(|s| *s == self.home)).unwrap_or(0);
        let mut order = std::iter::once(first).chain((0..self.servers.len()).filter(|at| *at != first));
        let mut running = FuturesUnordered::new();
        let mut launch = Instant::now();
        loop {
            let more = search.asked.len() < self.servers.len();
            if more && running.len() < PARALLEL && Instant::now() >= launch {
                let at = order.next().expect("another server");
                let turn = search.asked.len();
                search.asked.push((at, None));
                let existing = live.take().map(|(_, c)| c);
                let limit = if self.servers.len() - turn > PARALLEL { SEARCH_OPEN } else { OPEN_LIMIT };
                running.push(async move { (turn, at, self.ask(at, existing, limit).await) });
                launch = Instant::now() + if turn == 0 { HEAD_START } else { STAGGER };
            }
            let can_launch = search.asked.len() < self.servers.len() && running.len() < PARALLEL;
            tokio::select! {
                biased;
                Some((turn, at, result)) = running.next(), if !running.is_empty() => {
                    match result {
                        Ok((conn, link)) => {
                            *slot = Some((at, conn));
                            return Ok(link);
                        }
                        Err((class, why)) => {
                            search.miss(self, turn, (class, why));
                        }
                    }
                    launch = Instant::now();
                    if search.asked.len() == self.servers.len() && running.is_empty() { break; }
                }
                _ = tokio::time::sleep_until(launch), if can_launch => {}
            }
        }
        Err(search.failure(&self.servers, None))
    }

    async fn ask(&self, at: usize, existing: Option<Conn>, limit: Duration) -> Result<(Conn, Link), (Class, String)> {
        let mut candidate = Candidate(Some(self.connection(at, existing).await?));
        let link = self.open(candidate.0.as_ref().unwrap(), limit).await?;
        Ok((candidate.0.take().unwrap(), link))
    }

    async fn connection(&self, at: usize, existing: Option<Conn>) -> Result<Conn, (Class, String)> {
        match existing {
            Some(conn) => Ok(conn),
            None => {
                self.connect(at).await.map_err(|why| (Class::Unavailable, format!("no connection: {}", why.chain())))
            }
        }
    }

    async fn open(&self, conn: &Conn, limit: Duration) -> Result<Link, (Class, String)> {
        let link = conn.open_link(self.node, &mut OsEntropy).map_err(|why| (Class::Unavailable, why.chain()))?;
        match tokio::time::timeout(limit, link.opened()).await {
            Ok(Ok(())) => Ok(link),
            Ok(Err(why)) if link.miss().is_none() => Err((Class::Unavailable, why)),
            Ok(Err(_)) if link.miss() == Some(Miss::NotHere) => {
                Err((Class::NotFound, "the node is not connected there (NOT_HERE)".into()))
            }
            _ => Err((Class::Unavailable, format!("the node did not answer in {}", secs(limit)))),
        }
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
