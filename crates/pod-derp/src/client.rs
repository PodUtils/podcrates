//! The client of the DERP road: a connection to the node's server, under a
//! key of this run's, and a link of the resumable layer on it; after each
//! lost link a new one, on the connection while it lives, else on a new
//! one. Start at the last winner, hint and ticket server. Give the home
//! fleet priority and rotate through the remaining servers. The node's key, which the client sends to, is the ticket's; the
//! end-to-end channel above the layer checks the node's identity.

use crate::search::{self, Limits, Rank};
use std::future::Future;
use std::pin::Pin;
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

/// A client completed the DERP handshake at a new server.
pub const LOGIN: &str = "derp.login";

/// Four tailcat servers and two more waves of four.
pub const DEFAULT_MAX_SERVERS: usize = 12;
const DIAL_LIMIT: Duration = Duration::from_secs(4);
type Hint = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Server>> + Send>> + Send + Sync>;
type Reason = (Class, String);

#[derive(Default)]
struct State {
    live: Option<Conn>,
    last: Option<Server>,
    cursor: Option<Server>,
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
    state: Mutex<State>,
    maximum: usize,
    hint: Option<Hint>,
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
            maximum: DEFAULT_MAX_SERVERS,
            hint: None,
        })
    }

    /// Bound each [`Dialer::link`] (and so each link of [`carry`]) to
    /// `bound` across its servers, including time spent waiting for the dialer.
    #[must_use]
    pub fn with_bound(mut self, bound: Duration) -> Dialer {
        self.bound = Some(bound);
        self
    }

    /// Limit distinct servers per link, including any hint. Zero disables search.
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
        state.live.as_ref().filter(|c| c.why_ended().is_none()).map(|c| c.server().clone())
    }

    /// Open a link. NotFound means every server asked replied NOT_HERE.
    pub async fn link(&self) -> Result<Link, Failure> {
        self.attempt(self.bound).await
    }

    /// Bound the whole search, including the wait for the dialer.
    pub async fn link_within(&self, bound: Duration) -> Result<Link, Failure> {
        self.attempt(Some(bound)).await
    }

    fn order(&self, state: &State) -> (Vec<(Server, Rank)>, Vec<Server>) {
        let mut order = Vec::new();
        if let Some(last) = &state.last
            && *last != self.home
        {
            order.push((last.clone(), Rank::Priority));
        }
        if self.servers.contains(&self.home) {
            order.push((self.home.clone(), Rank::Extended));
        }
        let fleet = self.home.fleet_name();
        let mut rest: Vec<_> =
            self.servers.iter().filter(|s| **s != self.home && Some(*s) != state.last.as_ref()).collect();
        // A large home fleet must rotate too, or it would consume the whole budget.
        if let Some(name) = fleet {
            rest.sort_by_cached_key(|s| s.fleet_name() != Some(name));
        }
        let own = rest.iter().take_while(|s| fleet.is_some() && s.fleet_name() == fleet).count();
        let fixed = if own + order.len() + usize::from(self.hint.is_some()) < self.maximum { own } else { 0 };
        let tail = &mut rest[fixed..];
        if let Some(at) = tail.iter().position(|s| state.cursor.as_ref() == Some(*s)) {
            tail.rotate_left(at);
        }
        let rotation = tail.iter().copied().cloned().collect();
        order.extend(rest.into_iter().map(|s| (s.clone(), Rank::Normal)));
        (order, rotation)
    }

    async fn attempt(&self, bound: Option<Duration>) -> Result<Link, Failure> {
        let deadline = bound.map(|d| Instant::now() + d);
        let mut state = if let Some(end) = deadline {
            tokio::time::timeout_at(end, self.state.lock()).await.map_err(|_| self.failure(Vec::new(), bound))?
        } else {
            self.state.lock().await
        };
        let live = state.live.clone().filter(|c| c.why_ended().is_none());
        let (order, rotation) = self.order(&state);
        let limits = Limits {
            maximum: self.maximum,
            parallel: 4,
            stagger: Duration::from_millis(300),
            grace: DIAL_LIMIT,
            deadline,
        };
        let hint = async {
            match &self.hint {
                Some(source) => source().await,
                None => None,
            }
        };
        let result = search::search(order, limits, hint, |server, rank, retry: Option<Conn>| {
            if rank == Rank::Normal
                && let Some(at) = rotation.iter().position(|s| *s == server)
            {
                state.cursor = Some(rotation[(at + 1) % rotation.len()].clone());
            }
            let existing = retry.or_else(|| live.clone().filter(|c| *c.server() == server));
            self.ask(server, rank, existing)
        })
        .await;
        if let Some((server, (conn, link))) = result.winner {
            for (s, why) in result.others {
                if let Some((_, text)) = why {
                    self.missed(&s, &text);
                }
            }
            if let Some(old) = state.live.replace(conn)
                && *old.server() != server
            {
                old.close();
            }
            state.last = Some(server);
            Ok(link)
        } else {
            Err(self.failure(result.others, bound.filter(|_| result.expired)))
        }
    }

    fn missed(&self, s: &Server, text: &str) {
        self.events.event(Event::info(MISSED, format!("DERP server {s}: {text}")));
    }

    fn failure(&self, results: Vec<(Server, Option<Reason>)>, bound: Option<Duration>) -> Failure {
        let count = results.len();
        let mut absent = 0;
        let mut misses = servers::Misses::default();
        for (s, answer) in results {
            let (class, why) = answer.unwrap_or_else(|| (Class::Timeout, "did not answer before the bound".into()));
            self.missed(&s, &why);
            absent += usize::from(class == Class::NotFound);
            let reason = match class {
                Class::NotFound => "NOT_HERE",
                Class::Timeout => "did not answer",
                _ => "connection or link failed",
            };
            misses.add(&s, reason.to_string().into(), 0);
        }
        let mut text = format!(
            "asked {count} DERP servers, {absent} NOT_HERE, {} other: {}",
            count - absent,
            misses.grouped().join("; ")
        );
        let class = if let Some(d) = bound {
            text.push_str(&format!(" (bound {})", secs(d)));
            Class::Timeout
        } else if count > 0 && count == absent {
            Class::NotFound
        } else {
            Class::Unavailable
        };
        Failure::new(Stage::Relay, class, text)
    }

    async fn ask(
        &self,
        server: Server,
        rank: Rank,
        existing: Option<Conn>,
    ) -> Result<(Conn, Link), search::Miss<Reason, Conn>> {
        let start = Instant::now();
        let failed = |why: Failure| search::Miss { reason: (Class::Unavailable, why.chain()), retry: None };
        let conn = if let Some(conn) = existing {
            conn
        } else {
            let dial = self.connect(server);
            if rank == Rank::Extended || (self.servers.len() == 1 && self.hint.is_none()) {
                dial.await
            } else {
                tokio::time::timeout(DIAL_LIMIT, dial).await.map_err(|_| search::Miss {
                    reason: (Class::Timeout, "no connection in 4 s".into()),
                    retry: None,
                })?
            }
            .map_err(failed)?
        };
        let limit = if rank == Rank::Normal {
            (start.elapsed() * 3).clamp(Duration::from_secs(1), OPEN_LIMIT)
        } else {
            OPEN_LIMIT
        };
        let mut opening = Opening(Some(conn.open_link(self.node, &mut OsEntropy).map_err(failed)?));
        let link = opening.0.as_ref().unwrap();
        match tokio::time::timeout(limit, link.opened()).await {
            Ok(Ok(())) => Ok((conn, opening.0.take().unwrap())),
            Ok(Err(why)) if link.miss().is_none() => {
                Err(search::Miss { reason: (Class::Unavailable, why), retry: None })
            }
            Ok(Err(_)) if link.miss() == Some(Miss::NotHere) => Err(search::Miss {
                reason: (Class::NotFound, "the node is not connected there (NOT_HERE)".into()),
                retry: None,
            }),
            _ => Err(search::Miss {
                reason: (Class::Timeout, format!("the node did not answer in {}", secs(limit))),
                retry: (limit < OPEN_LIMIT).then_some(conn),
            }),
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

    /// End the connection, keeping the last known server.
    pub async fn close(&self) {
        if let Some(conn) = self.state.lock().await.live.take() {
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
