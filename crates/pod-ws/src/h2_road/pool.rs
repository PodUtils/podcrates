//! The connections of the road that a [`Pool`] keeps, each host's by its
//! name, its port, the name of its certificate, the trust and the label of
//! the way out:
//! each connection carries [`STREAMS`] sessions at most, or the fewer that
//! the server's SETTINGS allow, and a session past them opens another. One
//! connection of a host is made at a time, so that sessions that start
//! together share it; each host is made apart, so that the race between
//! relay hosts waits for none. A connection whose sessions ended closes
//! after [`IDLE`], and one that ended goes. A host that took HTTP/1.1 at the
//! cost of a connection is remembered for [`REMEMBERED`]. A connection
//! that gives no answer to a CONNECT within [`super::ANSWER_WAIT`] and then
//! none to a PING is retired, as is one whose CONNECT timed out: a new
//! session then takes another. Each connection has a serial number, higher for each new one of the pool: a link that
//! replaces another takes only a connection newer than each that its
//! session rode ([`super::Links`]).

use std::future::Future;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use bytes::Bytes;
use h2::client::SendRequest;
use tokio::time::Instant;

use pod_tls::Trust;

use super::dial::{self, Dialed};
use super::shape::Shape;
use super::{Fallback, IDLE, PING_WAIT, REMEMBERED, STREAMS};
use crate::client::{ConnectError, RelayStream, WsClientConfig};

/// The most hosts kept: a run names a few.
const HOSTS: usize = 32;

/// How often a connection looks at its sessions.
const TICK: Duration = Duration::from_secs(1);

/// What one host's connections are kept by.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Key {
    host: String,
    port: u16,
    server_name: String,
    trust: Trust,
    way: String,
}

impl Key {
    fn of(config: &WsClientConfig) -> Key {
        Key {
            host: config.endpoint.host.clone(),
            port: config.endpoint.port,
            server_name: config.server_name.clone(),
            trust: config.trust.clone(),
            way: config.way.label(),
        }
    }
}

/// What a connection's task shares with its [`Conn`].
pub(super) struct Driven {
    open: Arc<AtomicUsize>,
    retired: Arc<AtomicBool>,
    task: tokio::task::JoinHandle<()>,
}

impl Driven {
    /// End the connection, and wait until its TCP is closed.
    pub(super) async fn close(self) {
        self.retired.store(true, Ordering::SeqCst);
        self.task.abort();
        let _ = self.task.await;
    }
}

/// Drive `connection`, HTTP/2's, in a task until it ends, or until it had no
/// session for [`IDLE`]; the task's end closes the TCP.
pub(super) fn drive<F>(connection: F) -> Driven
where
    F: Future<Output = ()> + Send + 'static,
{
    let open = Arc::new(AtomicUsize::new(0));
    let retired = Arc::new(AtomicBool::new(false));
    let (sessions, ended) = (open.clone(), retired.clone());
    let task = tokio::spawn(async move {
        tokio::select! {
            () = connection => {}
            () = idle(sessions) => {}
        }
        ended.store(true, Ordering::SeqCst);
    });
    Driven { open, retired, task }
}

/// The runtime of the caller.
fn runtime() -> Option<tokio::runtime::Id> {
    tokio::runtime::Handle::try_current().ok().map(|h| h.id())
}

/// Until `open` has been 0 for [`IDLE`].
async fn idle(open: Arc<AtomicUsize>) {
    let mut quiet = Duration::ZERO;
    while quiet < IDLE {
        tokio::time::sleep(TICK).await;
        quiet = if open.load(Ordering::SeqCst) == 0 { quiet + TICK } else { Duration::ZERO };
    }
}

/// The PING of a connection, and the round trip of its first.
pub(super) struct Pinged {
    pub(super) ping: h2::PingPong,
    pub(super) rtt: Duration,
}

/// One connection of the road, whose SETTINGS offered extended CONNECT.
#[derive(Clone)]
pub(super) struct Conn {
    sender: SendRequest<Bytes>,
    peer: Option<SocketAddr>,
    /// Its number in the pool: higher for each new connection; 0 until the
    /// pool keeps it.
    serial: u64,
    /// Its sessions now, and the most at once.
    open: Arc<AtomicUsize>,
    most: usize,
    /// Whether a session took it before.
    used: Arc<AtomicBool>,
    /// No session more: it ended, idled out, went away or went silent.
    retired: Arc<AtomicBool>,
    task: tokio::task::AbortHandle,
    /// The runtime that drives it: its task ends with that runtime, so only
    /// a session of the same runtime takes it (PodUtils/podssh#310).
    runtime: Option<tokio::runtime::Id>,
    /// Its PING: HTTP/2 sends one at a time.
    ping: Arc<tokio::sync::Mutex<h2::PingPong>>,
    /// The round trip of its first PING.
    rtt: Duration,
    /// The shape of its HTTP/2: only a session that asks for it takes it.
    shape: Shape,
}

impl Conn {
    /// The connection of `sender`, at `peer`, which `driven` drives, for
    /// `most` sessions at once, with its PING.
    pub(super) fn of(
        sender: SendRequest<Bytes>,
        peer: Option<SocketAddr>,
        most: usize,
        driven: Driven,
        pinged: Pinged,
        shape: Shape,
    ) -> Conn {
        let task = driven.task.abort_handle();
        let most = most.clamp(1, STREAMS);
        let used = Arc::new(AtomicBool::new(false));
        let ping = Arc::new(tokio::sync::Mutex::new(pinged.ping));
        let (open, retired) = (driven.open, driven.retired);
        let runtime = runtime();
        Conn { sender, peer, serial: 0, open, most, used, retired, task, runtime, ping, rtt: pinged.rtt, shape }
    }

    /// Whether it answers a PING within `limit` and the larger of
    /// [`PING_WAIT`] and four round trips of its first PING. A silent
    /// connection keeps its TCP open and answers nothing.
    pub(super) async fn answers(&self, limit: Duration) -> bool {
        let bound = PING_WAIT.max(self.rtt * 4).min(limit);
        let ping = async { self.ping.lock().await.ping(h2::Ping::opaque()).await.is_ok() };
        tokio::time::timeout(bound, ping).await.unwrap_or(false)
    }

    pub(super) fn sender(&self) -> SendRequest<Bytes> {
        self.sender.clone()
    }

    /// The address of its TCP: the relay's, or the proxy's.
    pub(super) fn peer(&self) -> Option<SocketAddr> {
        self.peer
    }

    /// Its number in the pool.
    pub(super) fn serial(&self) -> u64 {
        self.serial
    }

    /// No session more on it, as it went away; the sessions on it go on.
    pub(super) fn retire(&self) {
        self.retired.store(true, Ordering::SeqCst);
    }

    /// It takes no session more: retired, or its task ended (also with
    /// the runtime that drove it).
    fn retired(&self) -> bool {
        self.retired.load(Ordering::SeqCst) || self.task.is_finished()
    }

    fn room(&self) -> bool {
        !self.retired() && self.open.load(Ordering::SeqCst) < self.most
    }

    fn unused(&self) -> bool {
        self.open.load(Ordering::SeqCst) == 0
    }

    /// A session's place on it, and whether another took it before.
    fn take(&self) -> (Place, bool) {
        self.open.fetch_add(1, Ordering::SeqCst);
        (Place(self.open.clone()), self.used.swap(true, Ordering::SeqCst))
    }

    fn close(&self) {
        self.retire();
        self.task.abort();
    }
}

/// A session's place on a connection, given back as it drops.
pub(super) struct Place(Arc<AtomicUsize>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// One host's connections, and what the process found of it.
struct Host {
    key: Key,
    /// Held while a session takes a place or makes a connection.
    state: tokio::sync::Mutex<State>,
}

#[derive(Default)]
struct State {
    conns: Vec<Conn>,
    lacks: Option<(Fallback, Instant)>,
}

/// The connections of the road and what was found of each host. The
/// caller owns it: one for a process shares the connections of each
/// session; a new one starts with nothing.
pub struct Pool {
    kept: Mutex<Vec<Arc<Host>>>,
    /// The serial number of the newest connection.
    made: AtomicU64,
}

impl std::fmt::Debug for Pool {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pool").field("hosts", &self.lock().len()).finish()
    }
}

impl Default for Pool {
    fn default() -> Pool {
        Pool::new()
    }
}

impl Pool {
    /// A pool with no connection; `const`, so that a binary keeps one in a
    /// `static`.
    pub const fn new() -> Pool {
        Pool { kept: Mutex::new(Vec::new()), made: AtomicU64::new(0) }
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Arc<Host>>> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn host(&self, key: Key) -> Arc<Host> {
        host(&mut self.lock(), key)
    }
}

fn host(kept: &mut Vec<Arc<Host>>, key: Key) -> Arc<Host> {
    if let Some(found) = kept.iter().find(|h| h.key == key) {
        return found.clone();
    }
    // A host let go keeps its sessions; its connections take no more.
    if kept.len() >= HOSTS {
        kept.remove(0);
    }
    let made = Arc::new(Host { key, state: tokio::sync::Mutex::new(State::default()) });
    kept.push(made.clone());
    made
}

/// What a session gets of the pool.
pub(super) enum Got {
    /// A place on a connection that offers extended CONNECT.
    Place { conn: Conn, place: Place, shared: bool },
    /// A connection whose TLS chose HTTP/1.1, for the upgrade, and the
    /// address of its TCP.
    Http1(Box<RelayStream>, Option<SocketAddr>),
    /// The upgrade on a new connection, and why.
    Fallback(Fallback),
}

impl Pool {
    /// A place for a session of `config`, whose new connection is `shape`:
    /// on a connection kept of that shape whose serial number is above
    /// `after`, else on a new one; or why the session takes HTTP/1.1.
    pub(super) async fn place(&self, config: &WsClientConfig, after: u64, shape: &Shape) -> Result<Got, ConnectError> {
        let host = self.host(Key::of(config));
        let mut state = host.state.lock().await;
        let remembered = state.lacks.as_ref().filter(|(_, at)| at.elapsed() < REMEMBERED).map(|(why, _)| why.clone());
        if let Some(why) = remembered {
            return Ok(Got::Fallback(Fallback::Remembered(Box::new(why))));
        }
        state.lacks = None;
        state.conns.retain(|c| !c.retired());
        let here = runtime();
        if let Some(conn) =
            state.conns.iter().find(|c| c.serial > after && c.runtime == here && c.shape == *shape && c.room())
        {
            let (place, shared) = conn.take();
            return Ok(Got::Place { conn: conn.clone(), place, shared });
        }
        match dial::dial(config, shape).await? {
            Dialed::H2(mut conn) => {
                conn.serial = self.made.fetch_add(1, Ordering::SeqCst) + 1;
                let (place, shared) = conn.take();
                state.conns.push(conn.clone());
                Ok(Got::Place { conn, place, shared })
            }
            Dialed::Http1(tls, peer) => Ok(Got::Http1(tls, peer)),
            Dialed::Lacks(why) => {
                state.lacks = Some((why.clone(), Instant::now()));
                Ok(Got::Fallback(why))
            }
        }
    }

    /// The host of `config` takes HTTP/1.1, for `why`, for [`REMEMBERED`]; its
    /// connections with no session close now.
    pub(super) async fn remember(&self, config: &WsClientConfig, why: Fallback) {
        let host = self.host(Key::of(config));
        let mut state = host.state.lock().await;
        state.lacks = Some((why, Instant::now()));
        state.conns.retain(|c| {
            let idle = c.unused();
            if idle {
                c.close();
            }
            !idle
        });
    }
}
