//! The data path of each relay host (T-869): for a session that a relay
//! host carried, the time from the send of its first question inside the
//! session to its answer, as the caller measured it. The time to open a
//! session (the proxy, TLS, the upgrade) says little of the path that the
//! data takes after it. This module keeps the last [`PATH_SAMPLES`] of each
//! pair of a host and an egress in the rank's file (`paths`), and
//! [`crate::rank_list::adapted_first`] reads them.
//!
//! The key of a pair is a digest of the host's name and the digest of the
//! proxy, so the data paths name no host and no proxy (the other fields of
//! the file do name hosts). A connection with no proxy gives no sample: the
//! word `direct` is the same on each network, and the client has no
//! identity of a network. A sample holds [`PATH_HOLDS`] from when it was
//! taken.
//!
//! A sample is written held ([`PathSample::held`]): no reader counts it. Its
//! session confirms it once the caller found it healthy
//! ([`Credited::confirm`]; podnet: a check that passed a minute after the
//! first answer, an orderly stop, a clean end). A session that failed
//! before never confirms, so its sample counts for no reader, in this
//! process or after a restart, also when its withdrawal could not be
//! written. A later failure takes a confirmed sample back
//! ([`Credited::withdraw`]).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cache::Cache;
use crate::rank_store::{LOCK_WAIT, Wait};

/// The samples kept of each pair of a host and an egress.
pub const PATH_SAMPLES: usize = 4;
/// The most pairs that the file keeps: the pair seen least lately goes.
pub const MOST_PAIRS: usize = 128;
/// How long a sample holds from when it was taken.
pub const PATH_HOLDS: Duration = Duration::from_secs(24 * 3600);
/// A host goes first when the median of the first host's data path is at
/// least this factor of its own...
pub const PATH_FACTOR: f64 = 3.0;
/// ... and at least this many milliseconds more.
pub const PATH_MARGIN_MS: f64 = 40.0;

/// One sample: when it was taken, the time in ms, the session that gave
/// it (a random number of 64 bits, so that the session can take it back),
/// and whether it waits for its session to confirm it (no reader counts it).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PathSample {
    pub at_ms: i64,
    pub ms: f64,
    pub id: u64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub held: bool,
}

/// The samples of each pair, by [`pair`].
pub type Paths = BTreeMap<String, Vec<PathSample>>;

/// Whether `egress` is the digest of a proxy ([`crate::rank::egress`]): 16
/// hexadecimal digits in lower case.
pub fn is_digest(egress: &str) -> bool {
    egress.len() == 16 && egress.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The key of the host `name` (as [`crate::token::relay_name`] gives it)
/// and `egress` (a digest of a proxy, [`crate::rank::egress`]): the first
/// 16 hexadecimal digits of the SHA-256 of the name in lower case, `@`, the
/// egress.
pub fn pair(name: &str, egress: &str) -> String {
    let digest = Sha256::digest(name.to_ascii_lowercase().as_bytes());
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("{hex}@{egress}")
}

/// A random number, or the clock where the system gives none.
pub(crate) fn random() -> u64 {
    use pod_core::entropy::Entropy as _;
    let mut bytes = [0u8; 8];
    match pod_core::entropy::OsEntropy.fill(&mut bytes) {
        Ok(()) => u64::from_le_bytes(bytes),
        Err(_) => std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64),
    }
}

/// The id of a new sample: random (a test gives its own, [`forced`]).
fn next_id() -> u64 {
    #[cfg(test)]
    if let Some(id) = forced::IDS.with(|ids| ids.borrow_mut().pop_front()) {
        return id;
    }
    random()
}

/// The ids that a test gives the next samples of its thread.
#[cfg(test)]
pub(crate) mod forced {
    thread_local! {
        pub(crate) static IDS: std::cell::RefCell<std::collections::VecDeque<u64>> = Default::default();
    }
}

/// Whether `sample` holds at `now_ms`: taken `0 <= age < PATH_HOLDS` ago,
/// with a time that can be one.
fn holds(sample: &PathSample, now_ms: i64) -> bool {
    let age = now_ms.checked_sub(sample.at_ms);
    age.is_some_and(|age| (0..PATH_HOLDS.as_millis() as i64).contains(&age))
        && sample.ms.is_finite()
        && sample.ms >= 0.0
}

/// The newest [`PATH_SAMPLES`] of `samples` by the time each was taken,
/// the oldest first.
fn newest(samples: &mut Vec<PathSample>) {
    samples.sort_by_key(|s| s.at_ms);
    let over = samples.len().saturating_sub(PATH_SAMPLES);
    samples.drain(..over);
}

/// The bounds of the file at `now_ms`, the time of a writer under the
/// lock: each sample that does not hold goes (old, from the future, not a
/// time), then each pair keeps its newest [`PATH_SAMPLES`] confirmed and its
/// newest [`PATH_SAMPLES`] held by the time of the sample, a pair with none
/// goes, then the pairs seen least lately go
/// while more than [`MOST_PAIRS`] remain.
pub fn bound(paths: &mut Paths, now_ms: i64) {
    for samples in paths.values_mut() {
        samples.retain(|s| holds(s, now_ms));
        // The held samples are bounded apart: new sessions evict no
        // confirmed sample.
        let (mut held, mut confirmed): (Vec<_>, Vec<_>) = std::mem::take(samples).into_iter().partition(|s| s.held);
        newest(&mut confirmed);
        newest(&mut held);
        confirmed.append(&mut held);
        confirmed.sort_by_key(|s| s.at_ms);
        *samples = confirmed;
    }
    paths.retain(|_, samples| !samples.is_empty());
    while paths.len() > MOST_PAIRS {
        if !drop_oldest(paths) {
            break;
        }
    }
}

/// Drop the pair seen least lately; whether one went.
pub fn drop_oldest(paths: &mut Paths) -> bool {
    let latest = |samples: &Vec<PathSample>| samples.iter().map(|s| s.at_ms).max().unwrap_or(i64::MIN);
    let Some(oldest) = paths.iter().min_by_key(|(_, s)| latest(s)).map(|(k, _)| k.clone()) else { return false };
    paths.remove(&oldest).is_some()
}

/// Add `sample` to the pair `key`, in the order of the time of each. The
/// write bounds the pair ([`bound`]): it leaves out the samples that do not
/// hold first, then keeps the newest [`PATH_SAMPLES`].
pub fn record(paths: &mut Paths, key: &str, sample: PathSample) {
    let each = paths.entry(key.to_string()).or_default();
    each.push(sample);
    each.sort_by_key(|s| s.at_ms);
}

/// Take back the sample of the session `id` from the pair `key`; whether
/// one went.
pub fn withdraw(paths: &mut Paths, key: &str, id: u64) -> bool {
    let Some(samples) = paths.get_mut(key) else { return false };
    let before = samples.len();
    samples.retain(|s| s.id != id);
    let gone = samples.len() != before;
    if samples.is_empty() {
        paths.remove(key);
    }
    gone
}

/// The median of the newest [`PATH_SAMPLES`] confirmed samples of the host
/// `name` and `egress` that hold at `now_ms`; `None` for none.
pub fn median(paths: &Paths, name: &str, egress: &str, now_ms: i64) -> Option<f64> {
    let mut held: Vec<PathSample> =
        paths.get(&pair(name, egress))?.iter().filter(|s| holds(s, now_ms) && !s.held).cloned().collect();
    newest(&mut held);
    let mut ms: Vec<f64> = held.iter().map(|s| s.ms).collect();
    if ms.is_empty() {
        return None;
    }
    ms.sort_by(f64::total_cmp);
    let mid = ms.len() / 2;
    Some(if ms.len().is_multiple_of(2) { (ms[mid - 1] + ms[mid]) / 2.0 } else { ms[mid] })
}

/// Whether a data path of `slow` ms is [`PATH_FACTOR`] and
/// [`PATH_MARGIN_MS`] slower than one of `fast` ms; each bound counts.
pub fn decisive(slow: f64, fast: f64) -> bool {
    slow >= fast * PATH_FACTOR && slow - fast >= PATH_MARGIN_MS
}

/// The index of the host of `names` (the order of a run, its first host
/// first) whose data path of `egress` is [`decisive`]ly faster than the
/// first host's, of those that `healthy` marks: the fastest of them, the
/// earlier on a tie. `None` when the first host has no sample.
pub fn path_first(names: &[String], healthy: &[bool], paths: &Paths, egress: &str, now_ms: i64) -> Option<usize> {
    let first = median(paths, names.first()?, egress, now_ms)?;
    names
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(i, _)| healthy.get(*i).copied().unwrap_or(false))
        .filter_map(|(i, name)| median(paths, name, egress, now_ms).map(|ms| (i, ms)))
        .filter(|(_, ms)| decisive(first, *ms))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// Why [`crate::rank_list::adapted`] moved a host first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adapted {
    /// Its data path ([`path_first`]).
    Path,
    /// Its data path is under [`PATH_MARGIN_MS`], and the first host has none
    /// ([`near_first`]).
    Near,
    /// Its recent opens.
    Opens,
}

impl Adapted {
    /// The line of a run that tries `host` before `first`.
    pub fn note(self, host: &str, first: &str) -> String {
        match self {
            Adapted::Path => format!("trying {host} first: its data path is faster than that of {first}"),
            Adapted::Near => {
                format!("trying {host} first: its data path is under {PATH_MARGIN_MS} ms, and {first} has none")
            }
            Adapted::Opens => format!("trying {host} first: its recent opens are faster than those of {first}"),
        }
    }
}

/// The index of the host of `names` to try first when the first host has no
/// data path of `egress`: of those that `healthy` marks, the host with the
/// fastest data path under [`PATH_MARGIN_MS`], the earlier on a tie. No host
/// can be [`decisive`]ly faster than such a host. When the first host gets a
/// sample, [`path_first`] decides again: a first host under the margin of
/// this host keeps its place, so the two near hosts can change places; a far
/// first host does not. `None` when the first host has a sample or no other
/// host is that fast.
pub fn near_first(names: &[String], healthy: &[bool], paths: &Paths, egress: &str, now_ms: i64) -> Option<usize> {
    if median(paths, names.first()?, egress, now_ms).is_some() {
        return None;
    }
    names
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(i, _)| healthy.get(*i).copied().unwrap_or(false))
        .filter_map(|(i, name)| median(paths, name, egress, now_ms).map(|ms| (i, ms)))
        .filter(|(_, ms)| *ms < PATH_MARGIN_MS)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// A sample to come of one session: the host that carries it and the
/// egress that its connection took ([`crate::split_http::OpenedStream`]).
/// It gives one sample at most ([`PathNote::credit`]).
#[derive(Debug)]
pub struct PathNote {
    cache: Cache,
    name: String,
    egress: String,
}

impl PathNote {
    /// The note of a relay stream of `name` whose connection took `egress`,
    /// the digest of one proxy ([`crate::rank::egress`]: 16 hexadecimal
    /// digits); `None` for no egress that the open proved, for no proxy
    /// ([`crate::rank::DIRECT`]), or for any other text.
    pub fn of_open(cache: &Cache, name: &str, egress: Option<&str>) -> Option<PathNote> {
        // The data paths are of Unix alone (T-869).
        let egress = egress.filter(|e| cfg!(unix) && is_digest(e))?;
        Some(PathNote { cache: cache.clone(), name: name.to_string(), egress: egress.to_string() })
    }

    /// The host, as [`crate::token::relay_name`] gives it.
    pub fn host(&self) -> &str {
        &self.name
    }

    /// The pair of the note ([`pair`]).
    pub fn key(&self) -> String {
        pair(&self.name, &self.egress)
    }

    /// Keep `took`, taken at `at_ms`, as the sample of the session, held
    /// until [`Credited::confirm`], in the file of the home of the cache. The lock is not waited for. A busy
    /// lock, a write that fails, or a write that did not keep the sample
    /// (too old, or the file had no room) gives no receipt. It does file
    /// work: call it where a thread may block.
    pub fn credit(self, took: Duration, at_ms: i64) -> Result<Credited, String> {
        let key = self.key();
        let ms = (took.as_secs_f64() * 10_000.0).round() / 10.0;
        let mut id = next_id();
        let committed = crate::rank_store::update(&self.cache, Wait::Never, |rank| {
            // An id that the pair has is not taken again.
            while rank.paths.get(&key).is_some_and(|s| s.iter().any(|s| s.id == id)) {
                id = next_id();
            }
            record(&mut rank.paths, &key, PathSample { at_ms, ms, id, held: true });
        })?;
        if !committed.rank.paths.get(&key).is_some_and(|s| s.iter().any(|s| s.id == id)) {
            return Err("the file did not keep the sample".into());
        }
        tracing::debug!(host = %self.name, ms, "the data path of the relay host");
        let (cache, name, home, home_id) = (self.cache, self.name, committed.home, committed.lock_id);
        Ok(Credited {
            cache,
            name,
            key,
            id,
            home,
            home_id,
            confirmed: Default::default(),
            withdrawn: Default::default(),
        })
    }
}

/// The receipt of a sample that a session gave: the file of the home that
/// took it, the pair and the id. [`Credited::withdraw`] takes it back.
#[derive(Debug)]
pub struct Credited {
    cache: Cache,
    name: String,
    key: String,
    id: u64,
    home: PathBuf,
    /// The identity of the lock file that the credit held in the home
    /// (`rank_store::Committed::lock_id`): the directory that took the
    /// sample.
    home_id: Option<(u64, u64)>,
    confirmed: std::sync::atomic::AtomicBool,
    withdrawn: std::sync::atomic::AtomicBool,
}

impl Credited {
    /// The host, as [`crate::token::relay_name`] gives it.
    pub fn host(&self) -> &str {
        &self.name
    }

    /// The directory of the file that took the sample.
    pub fn home(&self) -> &Path {
        &self.home
    }

    /// The session proved healthy (the caller's rule): readers count its
    /// sample from now on. True when the file of the home that took it
    /// was replaced with the sample confirmed, on disk for sure. A file that
    /// no longer has the sample (a new directory at the name of the home,
    /// a sample too old) is not changed: the sample stays held. Once true,
    /// each next call is true. It does file work: call it where a thread
    /// may block.
    pub fn confirm(&self) -> bool {
        let (key, id) = (self.key.clone(), self.id);
        self.change(&self.confirmed, move |paths| {
            let mine = paths.get_mut(&key).and_then(|s| s.iter_mut().find(|s| s.id == id));
            mine.map(|s| s.held = false).is_some()
        })
    }

    /// Take the sample back: its session stalled or failed after its first
    /// answer. True when the file of the directory that took it (the same
    /// lock file, by its identity under the lock) no longer has the sample,
    /// on disk for sure: this call took it out, or it went before (newer
    /// samples, its age, a forget that removed the file). False for a new
    /// directory at the name of the home, and for a failed read, lock or
    /// write: the sample, where it is, stays held, and no reader counts it.
    /// Once true, each next call is true. It does file work: call it where a
    /// thread may block.
    pub fn withdraw(&self) -> bool {
        use std::sync::atomic::Ordering;
        if self.withdrawn.load(Ordering::SeqCst) {
            return true;
        }
        let (key, id) = (self.key.clone(), self.id);
        let (removed, absent) = (std::cell::Cell::new(false), std::cell::Cell::new(false));
        let (dirs, read_dirs) = (self.cache.dirs(), self.cache.read_dirs());
        let committed = crate::rank_store::update_in(dirs, &read_dirs, Some(&self.home), Wait::Up(LOCK_WAIT), |rank| {
            removed.set(withdraw(&mut rank.paths, &key, id));
            absent.set(!removed.get());
        });
        let same = |lock_id: Option<(u64, u64)>| lock_id.is_some() && lock_id == self.home_id;
        let no_file = || std::fs::symlink_metadata(self.home.join(crate::rank::FILE)).is_err();
        let done = match committed {
            Ok(c) => c.durable && (removed.get() || (absent.get() && same(c.lock_id))),
            Err(_) => match self.home_id {
                Some(home_id) if no_file() => crate::rank_store::gone_in(&self.home, home_id).unwrap_or(false),
                _ => false,
            },
        };
        if done {
            tracing::debug!(host = %self.name, "the data path sample of a failed session is withdrawn");
        }
        self.withdrawn.store(done, Ordering::SeqCst);
        done
    }

    /// `change` of the data paths in the file of the home of the sample,
    /// under its lock; true when the change applied and the replace is on
    /// disk for sure. Once `done`, each next call is true.
    fn change(&self, done: &std::sync::atomic::AtomicBool, change: impl FnOnce(&mut Paths) -> bool) -> bool {
        use std::sync::atomic::Ordering;
        if done.load(Ordering::SeqCst) {
            return true;
        }
        let mut applied = false;
        let (dirs, read_dirs) = (self.cache.dirs(), self.cache.read_dirs());
        let committed = crate::rank_store::update_in(dirs, &read_dirs, Some(&self.home), Wait::Up(LOCK_WAIT), |rank| {
            applied = change(&mut rank.paths);
        });
        let now = committed.is_ok_and(|c| c.durable) && applied;
        done.store(now, Ordering::SeqCst);
        now
    }
}

#[cfg(all(test, unix))]
#[path = "rank_path_tests.rs"]
mod tests;
