//! The node of the DERP road: a connection to its home server, made again
//! after each loss with a jittered backoff (`pod_core::backoff`), under the
//! node's own key, so that its address stays; and each link that a client
//! opens there served by the resumable layer's far end, with the sessions
//! kept by one keeper across links and connections, as on the iroh road. A
//! new session reaches its target only after its handshake. A node of a list
//! moves home when its home goes away: after a few failed connections in a
//! row, the first other server of the list that takes one, in the list's
//! order, which a client of the list tries after the ticket's. A home that
//! sends DERP's restart frame is not gone: the node waits the time that the
//! frame names, then tries it again, and no failed try counts within the
//! frame's time to try ([`tries`]).
//!
//! The node's lines go to the caller's sink as events: [`ONLINE`],
//! [`ENDED`], [`UNREACHABLE`], [`RETRY`], [`MOVED`] and [`RETURNED`].

use std::future::Future;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Event, Events, Failure};
use pod_session::Settings;
use pod_session::budget::Tell;
use pod_session::keep::Keeper;
use tokio::io::{AsyncRead, AsyncWrite};

use super::conn::{Conn, Setup};
use super::dial::Dial;
use super::key::Secret;
use super::servers::{Misses, Server, Unanswered, without_server};
use crate::Names;

// The count of a node's tries and its waits, with no I/O.
pub mod tries;
use tries::Tries;
mod returning;
pub use returning::dial as connect_bounded;
use returning::{Returns, Serving};

/// The kind of the event of a node online at a server.
pub const ONLINE: &str = "derp.online";
/// The kind of the event of a node's connection that ended.
pub const ENDED: &str = "derp.ended";
/// The kind of the event of a connection that a node did not get.
pub const UNREACHABLE: &str = "derp.unreachable";
/// The kind of the event of the wait before a node connects again.
pub const RETRY: &str = "derp.retry";
/// The kind of the event of a node's new home.
pub const MOVED: &str = "derp.moved";
/// The node returned to the server of its first ticket.
pub const RETURNED: &str = "derp.returned";

/// How often the sessions whose links are lost are checked for their
/// deadline.
const SWEEP_EVERY: Duration = Duration::from_secs(10);
/// The failed connections to the home, in a row, after which a node of a
/// list moves: a server that restarts, as a deploy does, costs one or two.
pub const MOVE_AFTER: u32 = 3;

/// What a node hears of a new home: the server. Its key there is the same,
/// so its new ticket differs in the server alone.
pub type Moved = Arc<dyn Fn(&Server) + Send + Sync>;

/// Where a node may move when its home goes away, in the order that it
/// tries them, and what it says of a move.
pub struct Roam {
    pub servers: Vec<Server>,
    /// Called on each move and return. Compare with the first ticket to identify a return.
    pub moved: Moved,
}

/// A move relative to the server of the original ticket.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Move {
    pub server: Server,
    pub home: bool,
}

impl Roam {
    /// Receive structured moves without parsing log messages.
    pub fn reporting(servers: Vec<Server>, home: Server, report: impl Fn(Move) + Send + Sync + 'static) -> Self {
        Self { servers, moved: Arc::new(move |server| report(Move { server: server.clone(), home: *server == home })) }
    }

    /// No move: the node calls its home again, for ever.
    pub fn stay() -> Roam {
        Roam { servers: Vec::new(), moved: Arc::new(|_: &Server| {}) }
    }
}

/// A node of the DERP road.
#[derive(Clone)]
pub struct Node {
    /// The node's key: [`Secret::of_node`], so that its ticket stays.
    pub secret: Arc<Secret>,
    /// Its home.
    pub server: Server,
    pub dial: Dial,
    /// The sink of the node's lines.
    pub events: Arc<dyn Events>,
    /// The program's names on the wire.
    pub names: Names,
}

impl Node {
    fn say(&self, event: Event) {
        self.events.event(event);
    }
}

/// A connection to the node's home, under its key.
pub async fn connect(node: &Node) -> Result<Conn, Failure> {
    connect_to(node, &node.server).await
}

/// A connection to `server`, under the node's key.
pub async fn connect_to(node: &Node, server: &Server) -> Result<Conn, Failure> {
    let io = (node.dial)(server).await?;
    let (events, names) = (node.events.clone(), node.names.clone());
    let setup = Setup { secret: node.secret.clone(), serves: true, events, names };
    Conn::start(server.clone(), io, setup).await
}

/// How long a node looks for its home among Tailscale's main fleet, after
/// tailcat's four: in a cage where each probe waits its 5 s, 91 servers
/// would hold the node for minutes before it says that none answered.
pub const MAIN_SEARCH: Duration = Duration::from_secs(60);

/// The node's home: the first of `servers` whose probe answers and whose
/// DERP handshake under `secret` completes, with that connection; and why
/// the ones before it did not, a cause once with its servers
/// ([`Misses::grouped`]). A server that answers its probe and closes after
/// the client's info, as a derper with `--verify-clients` closes on a key
/// that it does not know, sends the node on to the next one. A failure of
/// the proxy itself, in a probe ([`Unanswered::at_proxy`]) or in a dial,
/// ends the search: each other server goes through the same proxy
/// (PodUtils/podnet#800). The servers of the main fleet are tried for
/// [`MAIN_SEARCH`] at most.
pub async fn home<P, F, E>(
    secret: &Arc<Secret>,
    dial: &Dial,
    events: &Arc<dyn Events>,
    names: &Names,
    servers: &[Server],
    probe: P,
) -> (Option<(Server, Conn)>, Vec<String>)
where
    P: Fn(&Server) -> F,
    F: Future<Output = Result<(), E>>,
    E: Into<Unanswered>,
{
    let mut misses = Misses::default();
    let mut main_since: Option<tokio::time::Instant> = None;
    for (at, server) in servers.iter().enumerate() {
        let left = servers.len() - at - 1;
        if server.fleet_name() == Some(super::servers::MAIN_FLEET) {
            let since = *main_since.get_or_insert_with(tokio::time::Instant::now);
            if since.elapsed() > MAIN_SEARCH {
                let left = left + 1;
                misses.note(format!("{left} servers of the main fleet not tried within {} s", MAIN_SEARCH.as_secs()));
                break;
            }
        }
        if let Err(why) = probe(server).await {
            if misses.add(server, why.into(), left) {
                break;
            }
            continue;
        }
        let (events, names) = (events.clone(), names.clone());
        let node = Node { secret: secret.clone(), server: server.clone(), dial: dial.clone(), events, names };
        match connect(&node).await {
            Ok(conn) => return (Some((server.clone(), conn)), misses.grouped()),
            Err(why) => {
                let at_proxy = super::servers::at_proxy(&why);
                // The chain: the text of a failure names its step, the cause
                // says why it failed (PodUtils/podnet#883).
                let why = without_server(server, &why.chain());
                let why = format!("{server} answered its probe, then its handshake failed: {why}");
                if misses.add(server, Unanswered { why, at_proxy }, left) {
                    break;
                }
            }
        }
    }
    (None, misses.grouped())
}

/// Serve the sessions of each link of `node`, for ever, with a keeper of
/// its own, whose lines of the budget go to `tell`; a new session's target
/// comes from `open`, and the replay buffers of all sessions stay within
/// `budget` bytes.
pub async fn serve<A, O, F>(node: Node, settings: Settings, budget: usize, open: O, tell: Tell)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
{
    let keeper = Arc::new(Keeper::new(settings.resume_deadline).with_tell(tell));
    serve_kept(node, settings, budget, open, keeper).await
}

/// [`serve`] with `keeper`, which another road's far end may share, so that
/// a session resumes on either road.
pub async fn serve_kept<A, O, F>(node: Node, settings: Settings, budget: usize, open: O, keeper: Arc<Keeper<A>>)
where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
{
    serve_from(node, None, settings, budget, open, keeper).await
}

/// [`serve_kept`], on `first` while it lives: a connection that the caller
/// made already, to say the node's ticket once the node is online.
pub async fn serve_from<A, O, F>(
    node: Node,
    first: Option<Conn>,
    settings: Settings,
    budget: usize,
    open: O,
    keeper: Arc<Keeper<A>>,
) where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
{
    serve_roaming(node, Roam::stay(), first, settings, budget, open, keeper).await
}

/// [`serve_from`], moving home as `roam` says when the home goes away: after
/// [`MOVE_AFTER`] failed connections in a row, the first other server of
/// `roam.servers` that takes a connection is the home, and `roam.moved`
/// hears of it. After a stable connection to the first home, the node returns
/// and serves the old links until they end. A try within the time to try of the home's restart frame
/// does not count ([`Tries`]).
pub async fn serve_roaming<A, O, F>(
    node: Node,
    roam: Roam,
    first: Option<Conn>,
    settings: Settings,
    budget: usize,
    open: O,
    keeper: Arc<Keeper<A>>,
) where
    A: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    O: Fn() -> F + Clone + Send + Sync + 'static,
    F: Future<Output = Result<A, String>> + Send + 'static,
{
    // The sweep ends with the keeper, when the node and its sessions end.
    {
        let keeper = Arc::downgrade(&keeper);
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(SWEEP_EVERY).await;
                let Some(keeper) = keeper.upgrade() else { return };
                keeper.expire().await;
            }
        });
    }
    let accept = move |_: &Conn| {
        let (open, keeper) = (open.clone(), keeper.clone());
        move |link| {
            let (open, keeper) = (open.clone(), keeper.clone());
            tokio::spawn(async move {
                pod_session::far::serve(link, pod_session::record::Role::NODE, settings, &keeper, budget, open).await
            });
        }
    };
    roam_links(node, &roam, first, accept, |_| {}).await;
}

/// Serve links on the active connection and drain earlier connections.
/// Each connection gets its own link handler. Report a loss or a registration to the caller.
pub async fn roam_links<H>(
    mut node: Node,
    roam: &Roam,
    first: Option<Conn>,
    handler: impl Fn(&Conn) -> H,
    status: impl Fn(Result<(), &Failure>),
) -> !
where
    H: Fn(crate::Link) + Send + 'static,
{
    let mut tries = Tries::default();
    let serve = |conn: Conn| {
        let accept = handler(&conn);
        Serving::start(conn, accept)
    };
    let mut returns = Returns::new(node.server.clone());
    if let Some(first) = &first
        && first.server() != &returns.home
    {
        returns.schedule();
        announce(&mut node, roam, first.server(), false);
    }
    let mut standby: Option<Serving> = None;
    let mut drains: Vec<Serving> = Vec::new();
    let mut next = first.map(serve);
    loop {
        let at = tokio::time::Instant::now();
        let conn = match next.take() {
            Some(conn) => Ok(conn),
            None => returns.reconnect(&node, &serve).await,
        };
        match conn {
            Ok(serving) => {
                tries.online();
                status(Ok(()));
                let conn = &serving.conn;
                node.say(Event::info(ONLINE, format!("online at the DERP server {} as {}", node.server, conn.key())));
                if node.server == returns.home {
                    if let Some(old) = standby.take() {
                        // Keep even an idle alternate until the home has served for 30 s.
                        if tokio::time::timeout(Duration::from_secs(30), conn.ended()).await.is_err() {
                            old.draining(true);
                            drains.push(old);
                        } else if old.conn.why_ended().is_none() {
                            returns.lost();
                            returns.schedule();
                            announce(&mut node, roam, old.conn.server(), false);
                            next = Some(old);
                            continue;
                        }
                    }
                    conn.ended().await;
                    returns.lost();
                } else if let Some(home) = returns.until_home(&node, &serve, conn).await {
                    if conn.why_ended().is_none() {
                        standby = Some(serving);
                    }
                    announce(&mut node, roam, &returns.home, true);
                    next = Some(home);
                    continue;
                }
                let why = conn.why_ended().unwrap_or_else(|| "it closed".to_string());
                status(Err(&Failure::new(pod_core::Stage::Relay, pod_core::Class::Unavailable, why.clone())));
                node.say(Event::warn(ENDED, format!("the connection to the DERP server {} ended: {why}", node.server)));
                if let Some(wait) = tries.ended(conn.restarting(), tokio::time::Instant::now()) {
                    node.say(Event::info(RETRY, format!("connecting again in {} ms", wait.as_millis())));
                    tokio::time::sleep(wait).await;
                    continue;
                }
                // No active server remains. Try the first ticket before logging in again elsewhere.
                if node.server != returns.home
                    && let Some(home) = returns.probe(&node, &serve, None).await
                {
                    announce(&mut node, roam, &returns.home, true);
                    next = Some(home);
                    continue;
                }
            }
            // Within the time to try of a restart, a failure is the home's
            // start: no line.
            Err(why) if tries.failed(at) => {
                status(Err(&why));
                node.say(Event::warn(UNREACHABLE, format!("no connection to the DERP server {}: {why}", node.server)));
            }
            Err(_) => {}
        }
        if tries.must_move()
            && let Some(replacement) = returns.replacement(&node, &roam.servers, &mut drains, &serve).await
        {
            let server = replacement.conn.server();
            // The home of a node that never left it is no move.
            if *server != node.server {
                if node.server == returns.home {
                    returns.schedule();
                }
                announce(&mut node, roam, server, *server == returns.home);
            }
            next = Some(replacement);
            continue;
        }
        let now = tokio::time::Instant::now();
        let wait = tries.wait(now);
        if tries.restarting(now) {
            tokio::time::sleep(wait).await;
        } else {
            node.say(Event::info(RETRY, format!("connecting again in {} ms", wait.as_millis())));
            pod_core::backoff::retry_pause(wait).await;
        }
    }
}

fn announce(node: &mut Node, roam: &Roam, server: &Server, returned: bool) {
    let event = if returned {
        Event::info(RETURNED, format!("the node returned to its first DERP server {server}"))
    } else {
        Event::warn(MOVED, format!("the DERP server {} went away; {server} is the node's home now", node.server))
    };
    node.server = server.clone();
    (roam.moved)(server);
    node.say(event);
}
