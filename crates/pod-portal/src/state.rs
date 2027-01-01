//! What the server counts: the open connections with their bytes, the
//! refusals by code, and the last fault of each target; and the status that
//! `podportal status` shows.

use std::collections::BTreeMap;
use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use pod_core::clock::rfc3339;
use serde::{Deserialize, Serialize};

use crate::code::Code;
use crate::queue::Line;
use crate::target::Target;

/// The status of a server. Each time is RFC 3339, UTC.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Status {
    pub version: String,
    pub pid: u32,
    /// The start of the server.
    pub since: String,
    /// The address of the listener.
    pub listen: String,
    /// The most connections whose client is here: a login has a place while
    /// `open` less `away` is under it.
    pub limit: usize,
    /// The open connections, those that dial their target now, and the sessions
    /// of `away`. It can be over `limit`.
    pub open: usize,
    /// The connections that opened since the start.
    pub opened_total: u64,
    /// The logins that wait for a slot now.
    #[serde(default)]
    pub queued: usize,
    /// The most logins that wait; 0 when none does.
    #[serde(default)]
    pub queue_limit: usize,
    /// The logins that waited since the start.
    #[serde(default)]
    pub queued_total: u64,
    /// The connections that are opened ahead and wait for their first data
    /// now. They take no slot.
    #[serde(default)]
    pub ahead: usize,
    /// The most connections that wait ahead.
    #[serde(default)]
    pub ahead_limit: usize,
    /// The connections that were opened ahead since the start.
    #[serde(default)]
    pub ahead_total: u64,
    /// The sessions of `open` whose client is away now: they take no place of a
    /// login.
    #[serde(default)]
    pub away: usize,
    /// How long such a session waits; 0 when none does.
    #[serde(default)]
    pub resume_seconds: u64,
    /// The refusals since the start, for each code.
    pub refused: BTreeMap<String, u64>,
    /// The accepts that failed since the start: no descriptor is left, or
    /// the client left first.
    #[serde(default)]
    pub accepts_failed: u64,
    /// The server takes no new connection and ends.
    pub draining: bool,
    #[serde(flatten)]
    pub started: Started,
    pub targets: Vec<TargetStatus>,
    pub connections: Vec<ConnectionStatus>,
}

/// How the process of a server started, as its caller knows it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Started {
    /// The process id of the old server that hung and that this one ended.
    #[serde(default)]
    pub hung_ended: Option<u32>,
    /// The process id of the supervisor, which starts the server again.
    #[serde(default)]
    pub supervisor: Option<u32>,
    /// The servers that the supervisor started before this one.
    #[serde(default)]
    pub starts_before: u32,
}

/// One target of a [`Status`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetStatus {
    pub name: String,
    /// `address` or `owner_file`.
    pub kind: String,
    pub open: usize,
    /// The code of the last connection that the target did not take, or
    /// `target_stalled` for one that ended as the target took no bytes.
    pub last_error: Option<String>,
    pub last_error_at: Option<String>,
}

/// One connection of a [`Status`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionStatus {
    pub id: u64,
    pub target: String,
    pub since: String,
    /// From the client to the target.
    pub bytes_in: u64,
    /// From the target to the client.
    pub bytes_out: u64,
    /// The last frame of the client, a pong too.
    pub last_heard: String,
}

/// The bytes of one connection.
#[derive(Debug, Default)]
pub(crate) struct Counts {
    bytes_in: AtomicU64,
    bytes_out: AtomicU64,
}

impl Counts {
    /// The bytes from the client and to the client.
    pub(crate) fn both(&self) -> (u64, u64) {
        (self.bytes_in.load(Ordering::Relaxed), self.bytes_out.load(Ordering::Relaxed))
    }
}

impl pod_ws::Tally for Counts {
    fn add_in(&self, bytes: u64) {
        self.bytes_in.fetch_add(bytes, Ordering::Relaxed);
    }
    fn add_out(&self, bytes: u64) {
        self.bytes_out.fetch_add(bytes, Ordering::Relaxed);
    }
}

/// Tells how long ago the client was heard.
pub(crate) type Heard = Arc<dyn Fn() -> Duration + Send + Sync>;

/// The shortest time between two lines of the log for refusals of one code,
/// or for failed accepts: a flood of requests does not fill the log.
pub(crate) const TELL_EVERY: Duration = Duration::from_secs(10);

pub(crate) struct State {
    since: SystemTime,
    limit: usize,
    ahead_limit: usize,
    queue_limit: usize,
    targets: Vec<(String, &'static str)>,
    listen: OnceLock<SocketAddr>,
    started: OnceLock<Started>,
    inner: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    next: u64,
    opened: u64,
    ahead: usize,
    ahead_total: u64,
    line: Line,
    draining: bool,
    live: BTreeMap<u64, Live>,
    refused: BTreeMap<Code, Told>,
    accepts: Told,
    /// The last fault of each target: its word and its time.
    faults: BTreeMap<usize, (&'static str, SystemTime)>,
}

struct Live {
    /// No WebSocket carries the session: it takes no place of a login.
    away: bool,
    target: usize,
    since: SystemTime,
    counts: Arc<Counts>,
    heard: Option<Heard>,
}

impl Inner {
    /// The connections that take a place of the limit.
    fn here(&self) -> usize {
        self.live.values().filter(|live| !live.away).count()
    }
}

/// A count whose log has one line in [`TELL_EVERY`].
#[derive(Default)]
struct Told {
    count: u64,
    untold: u64,
    told: Option<Instant>,
}

impl Told {
    /// Count one more. The count that the log did not tell, when a line is
    /// due.
    fn one_more(&mut self) -> Option<u64> {
        self.count += 1;
        self.untold += 1;
        if self.told.is_some_and(|told| told.elapsed() < TELL_EVERY) {
            return None;
        }
        self.told = Some(Instant::now());
        Some(std::mem::take(&mut self.untold))
    }

    /// The count that the log did not tell, when a line for it is due, or now
    /// with `all`.
    fn rest(&mut self, all: bool) -> Option<u64> {
        if self.untold == 0 || !all && self.told.is_some_and(|told| told.elapsed() < TELL_EVERY) {
            return None;
        }
        self.told = Some(Instant::now());
        Some(std::mem::take(&mut self.untold))
    }
}

/// One place of the connections that are opened ahead, until its drop.
pub(crate) struct Place {
    state: Arc<State>,
    pub(crate) id: u64,
}

/// One slot of the open connections, until its drop.
pub(crate) struct Slot {
    state: Arc<State>,
    pub(crate) id: u64,
    pub(crate) counts: Arc<Counts>,
}

impl State {
    pub(crate) fn new(limit: usize, ahead_limit: usize, queue_limit: usize, targets: &[Target]) -> Arc<State> {
        Arc::new(State {
            since: SystemTime::now(),
            limit,
            ahead_limit,
            queue_limit,
            targets: targets.iter().map(|t| (t.name.clone(), t.kind())).collect(),
            listen: OnceLock::new(),
            started: OnceLock::new(),
            inner: Mutex::default(),
        })
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn listens(&self, at: SocketAddr) {
        let _ = self.listen.set(at);
    }

    pub(crate) fn started(&self, how: Started) {
        let _ = self.started.set(how);
    }

    pub(crate) fn drains(&self) {
        self.inner().draining = true;
    }

    /// A slot for a connection to the target at `target`, or the count of
    /// the slots in use when each is taken, or when others wait for one.
    pub(crate) fn take(self: &Arc<State>, target: usize) -> Result<Slot, usize> {
        let mut inner = self.inner();
        let open = inner.here();
        if open >= self.limit || inner.line.len() > 0 {
            return Err(open);
        }
        Ok(self.slot(&mut inner, target))
    }

    fn slot(self: &Arc<State>, inner: &mut Inner, target: usize) -> Slot {
        inner.next += 1;
        let (id, counts) = (inner.next, Arc::new(Counts::default()));
        inner
            .live
            .insert(id, Live { away: false, target, since: SystemTime::now(), counts: counts.clone(), heard: None });
        Slot { state: self.clone(), id, counts }
    }

    /// The client of the connection `id` left or came back. `away` is asked
    /// under the lock, so the last of two calls at once has the truth.
    pub(crate) fn looks(self: &Arc<State>, id: u64, away: &dyn Fn() -> bool) {
        if let Some(live) = self.inner().live.get_mut(&id) {
            live.away = away();
        }
        self.fill();
    }

    /// Change the line of the logins that wait for a slot.
    pub(crate) fn with_line<T>(&self, change: impl FnOnce(&mut Line) -> T) -> T {
        change(&mut self.inner().line)
    }

    /// Give each free slot to the oldest login that waits.
    pub(crate) fn fill(self: &Arc<State>) {
        loop {
            let (give, slot) = {
                let mut inner = self.inner();
                if inner.here() >= self.limit {
                    return;
                }
                let Some((target, give)) = inner.line.oldest() else { return };
                (give, self.slot(&mut inner, target))
            };
            // Outside the lock: the slot of a login that left comes back here.
            drop(give.send(slot));
        }
    }

    /// A place for a connection that is opened ahead, or the count of the
    /// places in use when each is taken.
    pub(crate) fn ahead(self: &Arc<State>) -> Result<Place, usize> {
        let mut inner = self.inner();
        if inner.ahead >= self.ahead_limit {
            return Err(inner.ahead);
        }
        inner.next += 1;
        inner.ahead += 1;
        inner.ahead_total += 1;
        Ok(Place { state: self.clone(), id: inner.next })
    }

    /// Count a refusal, and the fault of its target where it has one. The
    /// refusals of the code that the log did not tell, when a line is due.
    pub(crate) fn refused(&self, code: Code, target: Option<usize>) -> Option<u64> {
        let mut inner = self.inner();
        if let Some(target) = target {
            inner.faults.insert(target, (code.name(), SystemTime::now()));
        }
        inner.refused.entry(code).or_default().one_more()
    }

    /// Count an accept that failed. The count that the log did not tell, when
    /// a line is due.
    pub(crate) fn accept_failed(&self) -> Option<u64> {
        self.inner().accepts.one_more()
    }

    /// The refusals and the failed accepts that the log did not tell, each
    /// that is due, or each one with `all`.
    pub(crate) fn untold(&self, all: bool) -> (Vec<(Code, u64)>, Option<u64>) {
        let mut inner = self.inner();
        let refused = inner.refused.iter_mut().filter_map(|(code, told)| Some((*code, told.rest(all)?))).collect();
        (refused, inner.accepts.rest(all))
    }

    /// Keep `word` as the last fault of the target at `target`.
    pub(crate) fn fault(&self, target: usize, word: &'static str) {
        self.inner().faults.insert(target, (word, SystemTime::now()));
    }

    pub(crate) fn status(&self) -> Status {
        let now = SystemTime::now();
        let inner = self.inner();
        let name = |target: usize| self.targets.get(target).map(|(name, _)| name.clone()).unwrap_or_default();
        let targets = self.targets.iter().enumerate().map(|(n, (name, kind))| {
            let fault = inner.faults.get(&n);
            TargetStatus {
                name: name.clone(),
                kind: kind.to_string(),
                open: inner.live.values().filter(|live| live.target == n).count(),
                last_error: fault.map(|(word, _)| word.to_string()),
                last_error_at: fault.map(|(_, at)| rfc3339(*at)),
            }
        });
        let connections = inner.live.iter().map(|(id, live)| {
            let (bytes_in, bytes_out) = live.counts.both();
            let heard = live.heard.as_ref().and_then(|heard| now.checked_sub(heard()));
            ConnectionStatus {
                id: *id,
                target: name(live.target),
                since: rfc3339(live.since),
                bytes_in,
                bytes_out,
                last_heard: rfc3339(heard.unwrap_or(live.since)),
            }
        });
        Status {
            version: env!("CARGO_PKG_VERSION").to_string(),
            pid: std::process::id(),
            since: rfc3339(self.since),
            listen: self.listen.get().map(SocketAddr::to_string).unwrap_or_default(),
            limit: self.limit,
            open: inner.live.len(),
            opened_total: inner.opened,
            queued: inner.line.len(),
            queue_limit: self.queue_limit,
            queued_total: inner.line.total,
            ahead: inner.ahead,
            ahead_limit: self.ahead_limit,
            ahead_total: inner.ahead_total,
            away: inner.live.len() - inner.here(),
            resume_seconds: 0,
            refused: Code::ALL
                .iter()
                .map(|code| (code.name().to_string(), inner.refused.get(code).map_or(0, |r| r.count)))
                .collect(),
            accepts_failed: inner.accepts.count,
            draining: inner.draining,
            started: self.started.get().cloned().unwrap_or_default(),
            targets: targets.collect(),
            connections: connections.collect(),
        }
    }
}

impl Slot {
    /// The connection is open: the client got its upgrade.
    pub(crate) fn opened(&self, heard: Heard) {
        let mut inner = self.state.inner();
        inner.opened += 1;
        if let Some(live) = inner.live.get_mut(&self.id) {
            live.heard = Some(heard);
        }
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        self.state.inner().ahead -= 1;
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        // The session in `heard` ends outside the lock.
        let live = self.state.inner().live.remove(&self.id);
        drop(live);
        self.state.fill();
    }
}

#[cfg(test)]
#[path = "state_tests.rs"]
mod tests;
