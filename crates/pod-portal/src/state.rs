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
    /// The most open connections.
    pub limit: usize,
    /// The slots in use: the open connections, and those that dial their
    /// target now.
    pub open: usize,
    /// The connections that opened since the start.
    pub opened_total: u64,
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
    draining: bool,
    live: BTreeMap<u64, Live>,
    refused: BTreeMap<Code, Told>,
    accepts: Told,
    /// The last fault of each target: its word and its time.
    faults: BTreeMap<usize, (&'static str, SystemTime)>,
}

struct Live {
    target: usize,
    since: SystemTime,
    counts: Arc<Counts>,
    heard: Option<Heard>,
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
    pub(crate) fn new(limit: usize, ahead_limit: usize, targets: &[Target]) -> Arc<State> {
        Arc::new(State {
            since: SystemTime::now(),
            limit,
            ahead_limit,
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
    /// the slots in use when each is taken.
    pub(crate) fn take(self: &Arc<State>, target: usize) -> Result<Slot, usize> {
        let mut inner = self.inner();
        let open = inner.live.len();
        if open >= self.limit {
            return Err(open);
        }
        inner.next += 1;
        let (id, counts) = (inner.next, Arc::new(Counts::default()));
        inner.live.insert(id, Live { target, since: SystemTime::now(), counts: counts.clone(), heard: None });
        Ok(Slot { state: self.clone(), id, counts })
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
            ahead: inner.ahead,
            ahead_limit: self.ahead_limit,
            ahead_total: inner.ahead_total,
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
    }
}

#[cfg(test)]
mod tests {
    use pod_ws::Tally as _;

    use super::*;

    fn state(limit: usize) -> Arc<State> {
        let targets = ["vm=127.0.0.1:2022", "host=@/run/host.json"];
        State::new(limit, 1, &targets.map(|t| Target::parse(t, false).unwrap()))
    }

    #[test]
    fn a_slot_comes_back_at_its_drop() {
        let state = state(2);
        let (first, second) = (state.take(0).unwrap(), state.take(1).unwrap());
        assert_eq!(state.take(0).err(), Some(2));
        drop(first);
        let third = state.take(0).expect("a free slot");
        assert_ne!(third.id, second.id);
    }

    /// The places ahead have a count of their own: they take no slot.
    #[test]
    fn a_place_ahead_takes_no_slot() {
        let state = state(1);
        let place = state.ahead().unwrap();
        assert_eq!(state.ahead().err(), Some(1));
        let slot = state.take(0).expect("a free slot");
        assert_ne!(place.id, slot.id);
        let status = state.status();
        assert_eq!((status.open, status.ahead, status.ahead_limit, status.ahead_total), (1, 1, 1, 1));
        drop(place);
        assert_eq!((state.status().ahead, state.ahead().is_ok(), state.status().ahead_total), (0, true, 2));
    }

    #[test]
    fn the_status_has_each_count() {
        let state = state(4);
        state.listens("127.0.0.1:8080".parse().unwrap());
        let slot = state.take(1).unwrap();
        slot.opened(Arc::new(|| Duration::from_secs(3600)));
        slot.counts.add_in(7);
        slot.counts.add_out(9);
        state.refused(Code::Forbidden, None);
        state.refused(Code::NoListener, Some(0));
        state.accept_failed();
        state.drains();
        let status = state.status();
        assert_eq!((status.open, status.limit, status.opened_total), (1, 4, 1));
        assert_eq!((status.listen.as_str(), status.draining), ("127.0.0.1:8080", true));
        assert_eq!((status.refused["forbidden"], status.refused["no_listener"], status.refused["busy"]), (1, 1, 0));
        assert_eq!(status.accepts_failed, 1);
        assert_eq!(status.targets[0].last_error.as_deref(), Some("no_listener"));
        assert_eq!((status.targets[1].last_error.as_deref(), status.targets[1].open), (None, 1));
        let connection = &status.connections[0];
        assert_eq!((connection.target.as_str(), connection.bytes_in, connection.bytes_out), ("host", 7, 9));
        assert!(connection.last_heard < connection.since, "{connection:?}");
        // The names and their order are the contract of a reader.
        let json = serde_json::to_string(&status).unwrap();
        let counts = ["limit", "open", "opened_total", "ahead", "refused", "accepts_failed", "draining"];
        let names = ["version", "pid", "since", "listen"].into_iter().chain(counts);
        let at: Vec<_> = names.map(|n| json.find(&format!("\"{n}\":")).expect(n)).collect();
        assert!(at.is_sorted(), "{json}");
        assert_eq!(serde_json::from_str::<Status>(&json).unwrap(), status);
        // The status of a server that does not have the count is read too.
        let older = json.replace("\"accepts_failed\":1,", "");
        assert_eq!(serde_json::from_str::<Status>(&older).unwrap().accepts_failed, 0);
        state.fault(1, "target_stalled");
        assert_eq!(state.status().targets[1].last_error.as_deref(), Some("target_stalled"));
    }

    /// A flood of refusals gives one line, with the count in the next one.
    #[test]
    fn the_log_tells_a_flood_of_refusals_one_time() {
        let state = state(1);
        assert_eq!(state.refused(Code::Forbidden, None), Some(1));
        assert_eq!(state.refused(Code::Forbidden, None), None);
        assert_eq!(state.refused(Code::Busy, None), Some(1), "each code has its own line");
        state.inner().refused.get_mut(&Code::Forbidden).unwrap().told = None;
        assert_eq!(state.refused(Code::Forbidden, None), Some(2));
        assert_eq!((state.accept_failed(), state.accept_failed()), (Some(1), None));
        // The rest comes with no more refusal, once a line is due, or at once.
        assert_eq!(state.untold(false), (vec![], None));
        for _ in 0..499 {
            state.refused(Code::Forbidden, None);
        }
        state.inner().refused.get_mut(&Code::Forbidden).unwrap().told = None;
        assert_eq!(state.untold(false), (vec![(Code::Forbidden, 499)], None));
        assert_eq!(state.untold(true), (vec![], Some(1)));
    }
}
