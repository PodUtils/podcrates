//! The sessions of the HTTP road that the road holds: each one's batches up
//! that wait for its target, in `pod-relay`'s window (`window::Up`); the
//! rest of its state in `pod_relay_core::ssh::http_road::Flow`; its target's
//! tasks; and its limits, which are the forward road's. The table is the
//! road's own ([`Sessions`] in `Ssh::http`), by an id that the road draws.
//! A planned stop ends each session with `1012 relay restarting`, which the
//! `410` of its client's next request tells ([`Sessions::restart`]).

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_relay::http_road::window::{self, Up};
use pod_relay_core::ssh::http_road::{self as core, Bounds, DRAWN, Flow, HOLD_MS, Ready, WINDOW, Watch};
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::usage::Meter;
use tokio::sync::Notify;
use tokio::task::AbortHandle;
use tokio::time::Instant;

use super::super::Ssh;

/// How often the limits are looked at.
const TICK: Duration = Duration::from_millis(500);
/// How often a planned stop looks whether each client was told of its end.
const TOLD_TICK: Duration = Duration::from_millis(20);

/// The sessions of the road: the split and serial forms' by their ids, and
/// a count of the one-POST form's, which the bound on sessions at once
/// counts with them.
#[derive(Default)]
pub struct Sessions {
    table: Mutex<HashMap<String, Arc<Session>>>,
    ones: AtomicUsize,
}

impl Sessions {
    fn table(&self) -> MutexGuard<'_, HashMap<String, Arc<Session>>> {
        self.table.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A session of the table.
    pub fn insert(&self, session: Arc<Session>) {
        self.table().insert(session.id.clone(), session);
    }

    /// The sessions of each form that have not ended.
    pub fn live(&self) -> usize {
        let split = self.table().values().filter(|s| s.ended().is_none()).count();
        split + self.ones.load(Ordering::SeqCst)
    }

    /// The session `id`, when `key` is its key: a wrong key and an id
    /// unknown here are the same to the client. A request found it, so its
    /// client is there.
    pub fn find(&self, id: &str, key: Option<&str>) -> Option<Arc<Session>> {
        let session = self.table().get(id).cloned()?;
        if !key.is_some_and(|k| core::same(&session.key, &core::digest(k))) {
            return None;
        }
        session.with(|st| st.flow.asked(session.now_ms()));
        Some(session)
    }

    /// End each session that has not ended, with `code` and `why`: how many.
    /// A session that carries a link of the resumable layer loses its link
    /// alone; its client resumes on a new session of the road.
    pub fn end_each(&self, code: u16, why: &str) -> usize {
        self.end_open(code, why).len()
    }

    /// End each session that has not ended: the ones that ended now.
    fn end_open(&self, code: u16, why: &str) -> Vec<Arc<Session>> {
        let all: Vec<Arc<Session>> = self.table().values().cloned().collect();
        // Ended outside the table's lock: an end says its line to the road.
        let open: Vec<_> = all.into_iter().filter(|s| s.ended().is_none()).collect();
        open.iter().for_each(|s| s.end(code, why));
        open
    }

    /// A planned stop: each session that has not ended ends with `1012
    /// relay restarting` (`pod_relay_core::stop`), which the `410` of its
    /// client's next request tells, as of each end. Whether each client was
    /// told within `limit`. The one-POST form has no word of an end: its
    /// sessions end with the process, as a cut.
    pub async fn restart(&self, limit: Duration) -> bool {
        let ended = self.end_open(pod_relay_core::stop::CODE, pod_relay_core::stop::REASON);
        let told = async {
            while !ended.iter().all(|s| s.with(|st| st.flow.told())) {
                tokio::time::sleep(TOLD_TICK).await;
            }
        };
        tokio::time::timeout(limit, told).await.is_ok()
    }

    /// One count of the one-POST form, given back when it is dropped.
    pub fn one(self: &Arc<Self>) -> One {
        self.ones.fetch_add(1, Ordering::SeqCst);
        One(self.clone())
    }
}

/// A session of the one-POST form that runs.
pub struct One(Arc<Sessions>);

impl Drop for One {
    fn drop(&mut self) {
        self.0.ones.fetch_sub(1, Ordering::SeqCst);
    }
}

/// What a session holds, behind its lock.
pub struct State {
    /// The batches stored that the target has not taken, by their numbers;
    /// after the last, the target's half-close.
    pub up: Up,
    pub flow: Flow,
    tasks: Vec<AbortHandle>,
}

/// One session.
pub struct Session {
    pub id: String,
    /// The digest of the session's key, which a request's key is held to.
    key: [u8; 32],
    pub ssh: Arc<Ssh>,
    /// Whose lines it says: its client and target.
    pub of: Of,
    started: Instant,
    state: Mutex<State>,
    /// Woken at each change: a batch stored or written, bytes read or
    /// acknowledged, the end.
    pub changed: Notify,
    /// Its payload each way for its token's key, charged at its end.
    pub meter: Meter,
}

/// What became of a batch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stored {
    /// In the window, stored now or before: the acknowledgement of this
    /// number (`X-Seq`), the same for the same batch sent again.
    Acked(u64),
    /// No room within `HOLD_MS`: the refusal `full`, and nothing moved.
    Full,
    /// Not the next number, or a batch after the last: the one that is.
    Conflict(u64),
    /// The session ended, before or by this batch: a last batch whose total
    /// differs from the bytes stored ends it `1002`.
    Ended,
}

impl Session {
    /// A new session of `ssh`, its id and its key drawn, its bytes counted
    /// by `meter`, its lines of `of`: the session, and the key that its
    /// client is given.
    pub fn open(ssh: Arc<Ssh>, meter: Meter, of: Of) -> Result<(Arc<Session>, String), String> {
        let mut random = [0u8; DRAWN];
        OsEntropy.fill(&mut random).map_err(|_| "no randomness for a session".to_string())?;
        let (id, key) = core::drawn(&random);
        let state = State { up: Up::new(WINDOW), flow: Flow::new(0), tasks: Vec::new() };
        meter.start();
        let session = Session {
            id,
            key: core::digest(&key),
            ssh,
            of,
            started: Instant::now(),
            state: Mutex::new(state),
            changed: Notify::new(),
            meter,
        };
        Ok((Arc::new(session), key))
    }

    /// Milliseconds since the session's start: the clock of its flow.
    pub fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    /// `f` with the session's state.
    pub fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// The tasks of its target, which its end stops.
    pub fn set_tasks(&self, tasks: Vec<AbortHandle>) {
        let ended = self.with(|st| {
            st.tasks = tasks;
            st.flow.ended().is_some()
        });
        if ended {
            self.with(|st| std::mem::take(&mut st.tasks)).iter().for_each(AbortHandle::abort);
        }
    }

    /// End the session with the forward road's `code` and `why`, once.
    pub fn end(&self, code: u16, why: impl Into<String>) {
        let now = self.now_ms();
        let stopped = self.with(|st| st.flow.end(code, why.into(), now).then(|| std::mem::take(&mut st.tasks)));
        let Some(tasks) = stopped else { return };
        tasks.iter().for_each(AbortHandle::abort);
        self.changed.notify_waiters();
        self.ssh.event_of(&self.of, &format!("http close {code}"));
        // Its one charge, at its end, not when the table forgets it.
        self.meter.settle();
    }

    pub fn ended(&self) -> Option<(u16, String)> {
        self.with(|st| st.flow.ended().cloned())
    }

    /// The batches that the target took.
    pub fn acked(&self) -> u64 {
        self.with(|st| st.flow.written)
    }

    pub fn down_total(&self) -> u64 {
        self.with(|st| st.flow.down_total())
    }

    /// An answer down begins: the newest, which ends each older one.
    pub fn newest(&self) -> u64 {
        let generation = self.with(|st| st.flow.newest());
        self.changed.notify_waiters();
        generation
    }

    /// The client is there: its bytes down go on.
    pub fn progress(&self) {
        let now = self.now_ms();
        self.with(|st| st.flow.asked(now));
    }

    /// Each byte before `at` came: see `Flow::ack`.
    pub fn ack(&self, at: u64) -> Result<(), String> {
        let acked = self.with(|st| st.flow.ack(at));
        self.changed.notify_waiters();
        acked
    }

    pub fn take_from(&self, from: u64, most: usize) -> Vec<u8> {
        self.with(|st| st.flow.take_from(from, most))
    }

    /// Wait up to `wait` for a byte from the offset `from`, the target's end,
    /// or the session's; an answer of `generation` gives way to a newer one.
    pub async fn ready(&self, from: u64, wait: Duration, generation: Option<u64>) -> Ready {
        let deadline = Instant::now() + wait;
        loop {
            let notified = self.changed.notified();
            if let Some(ready) = self.with(|st| st.flow.ready(from, generation)) {
                return ready;
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Ready::Nothing;
            }
        }
    }

    /// The batch `seq`, the last when `total` is given, stored once: a
    /// number taken before is the same batch, acknowledged again, and the
    /// next one waits up to `HOLD_MS` for room in the window. The window
    /// decides each answer; a total that differs ends the session.
    pub async fn store(&self, seq: u64, batch: Vec<u8>, total: Option<u64>) -> Stored {
        let deadline = Instant::now() + Duration::from_millis(HOLD_MS);
        loop {
            let notified = self.changed.notified();
            // A full window drops the batch that it was given and does not
            // move: each try gives it a copy, so the same batch can go in
            // once there is room.
            let copy = batch.clone();
            let now = self.with(|st| {
                if st.flow.ended().is_some() {
                    return Some(Ok(Stored::Ended));
                }
                match st.up.store(seq, copy, total) {
                    window::Stored::Taken(n) | window::Stored::Again(n) => Some(Ok(Stored::Acked(n))),
                    window::Stored::Full => None,
                    window::Stored::Conflict(next) => Some(Ok(Stored::Conflict(next))),
                    window::Stored::Mismatch { said, stored } => Some(Err((said, stored))),
                }
            });
            match now {
                Some(Ok(stored)) => {
                    self.changed.notify_waiters();
                    return stored;
                }
                // Bytes lost or doubled on the way: no clean end can follow.
                Some(Err((said, stored))) => {
                    self.end(1002, format!("count mismatch: {said} bytes up said, {stored} stored"));
                    return Stored::Ended;
                }
                None => {}
            }
            if tokio::time::timeout_at(deadline, notified).await.is_err() {
                return Stored::Full;
            }
        }
    }
}

/// The session's limits, as the forward road's, and its client's absence;
/// once it ended and said so for a while, it leaves the table.
pub async fn watch(session: Arc<Session>) {
    let l = &session.ssh.limits;
    let bounds =
        Bounds { idle_ms: l.idle.as_millis() as u64, session_ms: l.session.as_millis() as u64, bytes: l.bytes };
    loop {
        tokio::time::sleep(TICK).await;
        let now = session.now_ms();
        match session.with(|st| st.flow.watch(now, 0, &bounds)) {
            Watch::Go => {}
            Watch::End(code, why) => session.end(code, why),
            Watch::Forget => {
                session.ssh.http.table().remove(&session.id);
                return;
            }
        }
    }
}
