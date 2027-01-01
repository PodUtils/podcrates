//! The client of the DERP road: a connection to the node's server, under a
//! key of this run's, and a link of the resumable layer on it; after each
//! lost link a new one, on the connection while it lives, else on a new
//! one. The last winner, the hint and the ticket's server are asked first and
//! side by side, then the servers to which a node moves first, then a part of
//! the rest, which goes on where the last search ended. The node's key, which
//! the client sends to, is the ticket's; the end-to-end channel above the
//! layer checks the node's identity.

use crate::search::{self, Limits, Rank};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as Lock};
use std::time::Duration;
use tokio::time::Instant;

use pod_core::entropy::{NoRandom, OsEntropy};
use pod_core::{Event, Events, Failure};
use pod_session::client::{self, Outcome};
use pod_session::early::Early;
use pod_session::resume::{self, Next, Note};
use pod_session::{Ended, Hearing, Settings};
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Mutex;

use super::conn::{Conn, Setup};
use super::dial::Dial;
use super::key::{Key, Secret};
use super::link::{Link, Miss};
use super::servers::{self, Server};
use super::ticket::Ticket;
use crate::Names;

// The connections that stay between two searches.
mod held;
// The reasons and the line of a search that found no node.
mod said;

use held::{Held, Login};
use said::Why;

/// The kind of the event of a server that an attempt of [`Dialer::link`]
/// missed: its name, and why (no answer in its limit, `NOT_HERE`, a refusal).
pub const MISSED: &str = "derp.missed";

/// A client completed the DERP handshake at a new server.
pub const LOGIN: &str = "derp.login";

/// The most servers of one search: the ticket's, the first four and seven more.
///
/// A public server says nothing of a node that it does not hold, so each
/// server gets the whole limit of an `OPEN`, and the next one waits for the
/// pace alone. The start of the server at place `p` of the list, from 2 on,
/// is `HEAD_START + (p - 2) * PACE`: 4.3 s for the tenth, 5 s for the last.
/// It then needs four round trips to log in (TCP, TLS, the upgrade, DERP's
/// info), one more through a CONNECT proxy, and one with the node's own for
/// the answer. In podssh's bound of 15 s the tenth has 10.7 s and the last
/// 10 s: all twelve fit at a round trip of 1.5 s through a proxy, with 1 s
/// for the node's own.
pub const DEFAULT_MAX_SERVERS: usize = 12;
/// The first servers of the list after the ticket's are asked in each search:
/// a node whose home goes away calls the servers in the order of the list.
const FIXED: usize = 4;
/// A node at home answers in this time up to a round trip of 0.4 s, and its
/// client then makes one login.
const HEAD_START: Duration = Duration::from_millis(1500);
/// The pause between two servers, so that a quick answer saves the logins
/// at the ones after it.
const PACE: Duration = Duration::from_millis(350);
/// A kept connection must answer a ping in the time that its login took,
/// some four round trips, within these limits. Else it is dead, and a new one
/// takes its place in the same search.
const PROOF: (Duration, Duration) = (Duration::from_secs(2), Duration::from_secs(5));

type Hint = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Server>> + Send>> + Send + Sync>;

#[derive(Default)]
struct State {
    live: Option<Login>,
    last: Option<Server>,
    /// The last server that a hint named.
    hint: Option<Server>,
    cursor: Option<Server>,
}

/// The servers of one search.
struct Plan {
    order: Vec<(Server, Rank)>,
    /// The ones of the list that each search asks.
    fixed: Vec<Server>,
    /// The others, from the cursor on.
    tail: Vec<Server>,
}

// The driver holds the connection until it queues the RESET. Dropping the
// last connection handle then lets the writer flush it before the close.
struct Opening(Option<Link>);
impl Drop for Opening {
    fn drop(&mut self) {
        if let Some(link) = &self.0 {
            link.cancel();
        }
    }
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
    state: Mutex<State>,
    held: Held,
    maximum: usize,
    hint: Option<Hint>,
    /// What [`Dialer::node_missing`] says.
    missing: AtomicBool,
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
            state: Mutex::default(),
            held: Held::default(),
            maximum: DEFAULT_MAX_SERVERS,
            hint: None,
            missing: AtomicBool::new(false),
        })
    }

    /// Bound each [`Dialer::link`] (and so each link of [`carry`]) to
    /// `bound` across its servers, including time spent waiting for the dialer.
    #[must_use]
    pub fn with_bound(mut self, bound: Duration) -> Dialer {
        self.bound = Some(bound);
        self
    }

    /// Limit distinct servers per link, including any hint, which has a place
    /// of its own. Zero disables search.
    #[must_use]
    pub fn with_max_servers(mut self, maximum: usize) -> Self {
        self.maximum = maximum;
        self
    }

    /// Poll one source on each search. The caller verifies the record.
    #[must_use]
    pub fn with_hint<F: Future<Output = Option<Server>> + Send + 'static>(
        mut self,
        source: impl Fn() -> F + Send + Sync + 'static,
    ) -> Self {
        self.hint = Some(Arc::new(move || Box::pin(source())));
        self
    }

    /// Configured order before priority and rotation.
    pub fn servers(&self) -> &[Server] {
        &self.servers
    }

    /// This client's key on the servers, for this run.
    pub fn key(&self) -> Key {
        self.secret.public()
    }

    /// The server of the connection, while one lives.
    pub async fn server(&self) -> Option<Server> {
        let state = self.state.lock().await;
        state.live.as_ref().filter(|l| l.conn.why_ended().is_none()).map(|l| l.conn.server().clone())
    }

    /// Whether a server took this client in the last search that found no
    /// node: the node is missing, not the way to it.
    pub fn node_missing(&self) -> bool {
        self.missing.load(Ordering::SeqCst)
    }

    /// Open a link. NotFound means every server asked replied NOT_HERE.
    pub async fn link(&self) -> Result<Link, Failure> {
        self.attempt(self.bound).await
    }

    /// Bound the whole search, including the wait for the dialer.
    pub async fn link_within(&self, bound: Duration) -> Result<Link, Failure> {
        self.attempt(Some(bound)).await
    }

    fn plan(&self, state: &State) -> Plan {
        let mut order: Vec<(Server, Rank)> = Vec::new();
        let home = Some(&self.home).filter(|home| self.servers.contains(home));
        let hint = state.hint.as_ref().filter(|s| self.held.get(s).is_some());
        for server in [state.last.as_ref(), home, hint].into_iter().flatten() {
            if !order.iter().any(|(s, _)| s == server) {
                order.push((server.clone(), Rank::Priority));
            }
        }
        let first = |s: &Server| order.iter().any(|(old, _)| old == s);
        let mut fixed: Vec<Server> =
            self.servers.iter().filter(|s| **s != self.home).take(FIXED).filter(|s| !first(s)).cloned().collect();
        // One place stays for the rest of the list, or a small maximum would never reach it.
        fixed.truncate(self.maximum.saturating_sub(order.len() + usize::from(self.hint.is_some()) + 1));
        let mut tail: Vec<Server> = self.servers.iter().filter(|s| !first(s) && !fixed.contains(s)).cloned().collect();
        if let Some(at) = tail.iter().position(|s| state.cursor.as_ref() == Some(s)) {
            tail.rotate_left(at);
        }
        // A question on a connection that is there costs no login.
        let (there, new): (Vec<_>, Vec<_>) = fixed.iter().cloned().partition(|s| self.held.get(s).is_some());
        order.extend(there.into_iter().map(|s| (s, Rank::Priority)));
        order.extend(new.into_iter().chain(tail.iter().cloned()).map(|s| (s, Rank::Normal)));
        Plan { order, fixed, tail }
    }

    async fn attempt(&self, bound: Option<Duration>) -> Result<Link, Failure> {
        let deadline = bound.map(|d| Instant::now() + d);
        let mut state = match (deadline, bound) {
            (Some(end), Some(bound)) => {
                tokio::time::timeout_at(end, self.state.lock()).await.map_err(|_| said::busy(bound))?
            }
            _ => self.state.lock().await,
        };
        self.held.used();
        state.live = state.live.take().filter(|l| l.conn.why_ended().is_none());
        let live = state.live.clone();
        let Plan { order, fixed, tail } = self.plan(&state);
        let limits = Limits { maximum: self.maximum, head_start: HEAD_START, stagger: PACE, deadline };
        let hinted = Lock::new(None);
        let hint = async {
            let found = (self.hint.as_ref()?)().await;
            *lock(&hinted) = found.clone();
            found
        };
        // The servers that got an OPEN, for the reason of one that the bound cut.
        let asked = Lock::new(Vec::new());
        let result = search::search(order, limits, hint, |server, rank| {
            if rank == Rank::Normal
                && let Some(at) = tail.iter().position(|s| *s == server)
            {
                state.cursor = Some(tail[(at + 1) % tail.len()].clone());
            }
            let login = live.clone().filter(|l| *l.conn.server() == server).or_else(|| self.held.get(&server));
            let keep = rank == Rank::Priority || fixed.contains(&server);
            self.ask(server, keep, login, &asked)
        })
        .await;
        if let Some(server) = lock(&hinted).take() {
            state.hint = Some(server);
        }
        if let Some((server, (login, link))) = result.winner {
            for (s, why) in result.others {
                if let Some(why) = why {
                    self.missed(&s, &why);
                }
            }
            self.held.clear();
            if let Some(old) = state.live.replace(login)
                && *old.conn.server() != server
            {
                old.conn.close();
            }
            state.last = Some(server);
            return Ok(link);
        }
        let (last, hint) = (state.last.as_ref(), state.hint.as_ref());
        self.held.retain(|s| *s == self.home || last == Some(s) || hint == Some(s) || fixed.contains(s));
        let asked = lock(&asked);
        let cut = |s: &Server| if asked.contains(s) { Why::Waiting } else { Why::Dialing };
        let misses: Vec<_> =
            result.others.into_iter().map(|(s, why)| (s.clone(), why.unwrap_or_else(|| cut(&s)))).collect();
        for (server, why) in &misses {
            self.missed(server, why);
        }
        self.missing.store(misses.iter().any(|(_, why)| why.asked()), Ordering::SeqCst);
        Err(said::failure(&self.home, &misses, bound.filter(|_| result.expired)))
    }

    fn missed(&self, s: &Server, why: &Why) {
        self.events.event(Event::info(MISSED, format!("DERP server {s}: {}", why.text())));
    }

    /// Ask for the node at `server`, on `login` when there is one, else on a
    /// new connection, which stays for the next search when `keep`.
    async fn ask(
        &self,
        server: Server,
        keep: bool,
        mut login: Option<Login>,
        asked: &Lock<Vec<Server>>,
    ) -> Result<(Login, Link), Why> {
        let failed = |why: Failure| Why::failed(&server, &why.chain());
        loop {
            let old = login.is_some();
            let at = match login.take() {
                Some(at) => at,
                None => {
                    let start = Instant::now();
                    let conn = self.connect(server.clone()).await.map_err(failed)?;
                    let at = Login { conn, took: start.elapsed() };
                    if keep {
                        self.held.keep(at.clone());
                    }
                    at
                }
            };
            let mut opening = match at.conn.open_link(self.node, &mut OsEntropy) {
                Ok(link) => Opening(Some(link)),
                Err(_) if old => continue,
                Err(why) => return Err(failed(why)),
            };
            lock(asked).push(server.clone());
            let link = opening.0.as_ref().expect("the link that was opened");
            // A silent server looks like a connection that died in silence.
            // With other links on it, its reader alone may end it.
            let dead = async {
                if !old || at.conn.links() > 1 || at.conn.confirm(at.took.clamp(PROOF.0, PROOF.1)).await {
                    std::future::pending::<()>().await;
                }
            };
            let opened = tokio::select! {
                biased;
                opened = link.opened() => opened,
                () = dead => {
                    at.conn.close();
                    continue;
                }
            };
            return match (opened, link.miss()) {
                (Ok(()), _) => Ok((at, opening.0.take().expect("the link that opened"))),
                (Err(_), Some(Miss::NotHere)) => Err(Why::NotHere),
                (Err(_), Some(Miss::Silent)) => Err(Why::Silent),
                (Err(_), None) if old && at.conn.why_ended().is_some() => continue,
                (Err(why), None) => Err(Why::failed(&server, &why)),
            };
        }
    }

    async fn connect(&self, server: Server) -> Result<Conn, Failure> {
        let io = (self.dial)(&server).await?;
        let setup = Setup {
            secret: self.secret.clone(),
            serves: false,
            events: self.events.clone(),
            names: self.names.clone(),
        };
        let conn = Conn::start(server, io, setup).await?;
        self.events.event(Event::info(LOGIN, format!("connected to {}", conn.server())));
        Ok(conn)
    }

    /// End each connection, keeping the last known server.
    pub async fn close(&self) {
        let mut state = self.state.lock().await;
        self.held.clear();
        if let Some(login) = state.live.take() {
            login.conn.close();
        }
    }
}

fn lock<T>(value: &Lock<T>) -> std::sync::MutexGuard<'_, T> {
    value.lock().unwrap_or_else(|e| e.into_inner())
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
    // One start: the bytes that go with it go once.
    let mut app = Early::new(app);
    let first = app.beside(dialer.link()).await?;
    let client =
        client::start_early(first, settings, &mut OsEntropy, app.first(&settings)).await.map_err(Failure::from)?;
    app.went(app.first(&settings).len());
    let client = client.with_hearing(hearing);
    let connect = |_: &Ended| async move {
        match dialer.link().await {
            Ok(link) => Next::Link(link),
            Err(why) => Next::Retry(why.chain()),
        }
    };
    Ok(resume::run(client, app, connect, note, &mut OsEntropy).await)
}
