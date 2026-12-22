//! The rank of the relay hosts as measured from this host (podssh T-606): each
//! host's probes, its figures, the order of the hosts, and the private file
//! of the cache that keeps a rank for each target for hours, for the egress
//! that measured it.
//! The probes come from the caller, which measures one host at a time, so
//! that a run makes one outbound connection at a time (rule 2 of AGENTS.md).
//!
//! The order (podssh T-605): the share of probes that failed first, then the
//! median time to open, then its p95; two medians closer than [`TIE_MS`] or
//! [`TIE_SHARE`] of the larger are a tie. A run of hosts within the tie of its
//! fastest keeps the order that the hosts came in, so that one run's noise
//! moves no host ([`order`]).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::cache;

/// The file of the rank, in the cache, beside the record of failures.
pub const FILE: &str = "relay-rank.json";
/// The form of the file.
pub const SCHEMA: u32 = 3;
/// How long the figures of a target hold: the network of a host and the
/// target leg change within hours.
pub const HOLDS: Duration = Duration::from_secs(4 * 3600);
/// How long a sample of a race holds.
pub const SAMPLE_HOLDS: Duration = Duration::from_secs(24 * 3600);
/// The most targets that a rank keeps: the oldest goes first.
pub const MOST_TARGETS: usize = 8;
/// Two medians closer than this, in ms, are the same.
pub const TIE_MS: f64 = 50.0;
/// Two medians closer than this share of the larger are the same.
pub const TIE_SHARE: f64 = 0.10;
/// The egress of a host with no proxy.
pub const DIRECT: &str = "direct";
/// The source of a rank that `podssh relay rank` made, and of each file of
/// before podssh T-608, which names none.
pub const ON_DEMAND: &str = "relay rank";
/// The source of a rank that a session made in its background (podssh T-608).
pub const BACKGROUND: &str = "background";

/// One probe of one host: the time to open a session (the dial, TLS and the
/// upgrade, the token's time left out, as a session pays it once for days),
/// the median of its pings, or why it failed. `open_ms` is a lazy open: it
/// sends no byte, so the relay dials no target. `round` is a round of the
/// two legs ([`Round`]); `None` for a probe that did not dial the target.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Probe {
    pub open_ms: Option<f64>,
    pub ping_ms: Option<f64>,
    pub round: Option<Round>,
    pub why: Option<String>,
}

/// One round of the two legs of a host, in ms (podssh `relay_rank_legs`):
/// of a session to the target, its connect and TLS (`pre_ms`) and its time
/// from the connect to the first byte of the target (`first_ms`; an SSH
/// server speaks first); of a lazy session beside it, its upgrade (`up_ms`).
/// A relay can answer the upgrade before its dial of the target ends, and a
/// second connection to one host opens faster on a warm path, so only what
/// follows the TLS of each session is compared, never two whole opens.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Round {
    pub pre_ms: f64,
    pub first_ms: f64,
    pub up_ms: f64,
}

impl Round {
    /// This host to the relay: the connect and TLS, and the upgrade of the
    /// lazy session.
    pub fn client_ms(&self) -> f64 {
        self.pre_ms + self.up_ms
    }

    /// What the target adds to the time to its first byte: the relay to the
    /// target and back. Not bounded here; the median is.
    pub fn target_ms(&self) -> f64 {
        self.first_ms - self.pre_ms - self.up_ms
    }
}

/// The two legs of `rounds`, `(client, target)` in ms: each the median of
/// its rounds, the target leg never below 0; `None` for no round.
pub fn legs(rounds: &[Round]) -> Option<(f64, f64)> {
    let mut client: Vec<f64> = rounds.iter().map(Round::client_ms).collect();
    let mut target: Vec<f64> = rounds.iter().map(Round::target_ms).collect();
    client.sort_by(f64::total_cmp);
    target.sort_by(f64::total_cmp);
    Some((nearest(&client, 50.0)?, nearest(&target, 50.0)?.max(0.0)))
}

impl Probe {
    /// Whether the session opened.
    pub fn opened(&self) -> bool {
        self.open_ms.is_some() && self.why.is_none()
    }
}

/// What the probes of one host say.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Figures {
    pub host: String,
    pub tries: u32,
    pub opened: u32,
    /// The median of the lazy opens.
    pub open_p50_ms: Option<f64>,
    pub open_p95_ms: Option<f64>,
    pub ping_p50_ms: Option<f64>,
    /// The client leg, this host to the relay: the median of its rounds
    /// ([`legs`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client_leg_ms: Option<f64>,
    /// The target leg, the relay to the target and back: the median of its
    /// rounds ([`legs`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target_leg_ms: Option<f64>,
    /// The words of its last failure, if one failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

impl Figures {
    /// The share of its probes that failed; all of them for none.
    pub fn failed_share(&self) -> f64 {
        if self.tries == 0 {
            return 1.0;
        }
        f64::from(self.tries - self.opened) / f64::from(self.tries)
    }

    /// The two legs together, the time of a session to its target; `None`
    /// when either is missing.
    pub fn legs_ms(&self) -> Option<f64> {
        Some(self.client_leg_ms? + self.target_leg_ms?)
    }

    /// `self` with the legs of `rounds`; with no round, as it is.
    pub fn with_legs(mut self, rounds: &[Round]) -> Figures {
        if let Some((client, target)) = legs(rounds) {
            (self.client_leg_ms, self.target_leg_ms) = (Some(client), Some(target));
        }
        self
    }
}

/// The nearest-rank percentile `percent` of values in order, as `podssh
/// ping` gives its own; `None` for none.
pub fn nearest(sorted: &[f64], percent: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let at = ((percent / 100.0 * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len());
    Some(sorted[at - 1])
}

/// The figures of `host` from its probes.
pub fn figures(host: &str, probes: &[Probe]) -> Figures {
    let mut opens: Vec<f64> = probes.iter().filter(|p| p.opened()).filter_map(|p| p.open_ms).collect();
    let mut pings: Vec<f64> = probes.iter().filter(|p| p.opened()).filter_map(|p| p.ping_ms).collect();
    let rounds: Vec<Round> = probes.iter().filter(|p| p.opened()).filter_map(|p| p.round).collect();
    opens.sort_by(f64::total_cmp);
    pings.sort_by(f64::total_cmp);
    Figures {
        host: host.to_string(),
        tries: probes.len() as u32,
        opened: opens.len() as u32,
        open_p50_ms: nearest(&opens, 50.0),
        open_p95_ms: nearest(&opens, 95.0),
        ping_p50_ms: nearest(&pings, 50.0),
        client_leg_ms: None,
        target_leg_ms: None,
        why: probes.iter().rev().find_map(|p| if p.opened() { None } else { p.why.clone() }),
    }
    .with_legs(&rounds)
}

/// The figure that orders the hosts of a rank.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    /// The lazy open, `open_p50_ms`: some host that opened has no legs.
    Client,
    /// The two legs together, [`Figures::legs_ms`]: each host that opened
    /// has them, so the target leg counts.
    Legs,
}

impl Basis {
    /// The word for output.
    pub fn word(self) -> &'static str {
        match self {
            Basis::Client => "client leg",
            Basis::Legs => "client and target legs",
        }
    }
}

/// The figure that [`order`] uses for `hosts`: the two legs when each host
/// that opened has them, else the lazy open.
pub fn basis(hosts: &[Figures]) -> Basis {
    let mut opened = hosts.iter().filter(|h| h.opened > 0).peekable();
    if opened.peek().is_some() && opened.all(|h| h.legs_ms().is_some()) { Basis::Legs } else { Basis::Client }
}

/// The median of `f` by `basis`.
fn median(f: &Figures, basis: Basis) -> Option<f64> {
    match basis {
        Basis::Client => f.open_p50_ms,
        Basis::Legs => f.legs_ms(),
    }
}

/// Whether two medians are the same, within the tie.
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() < TIE_MS.max(TIE_SHARE * a.max(b))
}

/// Whether `a` goes strictly before `b`; a tie never moves `a` up.
pub fn before(a: &Figures, b: &Figures) -> bool {
    before_by(a, b, Basis::Client)
}

/// [`before`] by the median of `basis`; the p95 of the client leg breaks a tie.
pub fn before_by(a: &Figures, b: &Figures, basis: Basis) -> bool {
    let (sa, sb) = (a.failed_share(), b.failed_share());
    if (sa - sb).abs() > f64::EPSILON {
        return sa < sb;
    }
    let (Some(a50), Some(b50)) = (median(a, basis), median(b, basis)) else { return false };
    if !same(a50, b50) {
        return a50 < b50;
    }
    match (a.open_p95_ms, b.open_p95_ms) {
        (Some(a95), Some(b95)) => !same(a95, b95) && a95 < b95,
        _ => false,
    }
}

/// The hosts in the order to try them: by the share that failed, then the
/// median of [`basis`], then the p95 of the lazy open. Each run of hosts
/// within the tie of the run's fastest keeps the order that the hosts came
/// in, so that one run's noise moves no host. The order is transitive: no
/// host goes before one whose median is lower by more than the tie
/// (PodUtils/podssh#419). A host that never opened goes last.
pub fn order(hosts: Vec<Figures>) -> Vec<Figures> {
    let by = basis(&hosts);
    let exact = |a: f64, b: f64| (a - b).abs() <= f64::EPSILON;
    let mut out: Vec<usize> = Vec::with_capacity(hosts.len());
    for failed in runs((0..hosts.len()).collect(), &|i| Some(hosts[i].failed_share()), exact) {
        for tied in runs(failed, &|i| median(&hosts[i], by), same) {
            out.extend(runs(tied, &|i| hosts[i].open_p95_ms, same).into_iter().flatten());
        }
    }
    let mut taken: Vec<Option<Figures>> = hosts.into_iter().map(Some).collect();
    out.into_iter().filter_map(|i| taken[i].take()).collect()
}

/// `ids` sorted by `key` (none last), cut into runs: each id whose key is
/// `tie` with the key of its run's first id joins that run; the ids of a run
/// go back to their order in `ids`. A sort, then runs from the fastest,
/// keeps the order transitive where `tie` is not.
fn runs(mut ids: Vec<usize>, key: &dyn Fn(usize) -> Option<f64>, tie: fn(f64, f64) -> bool) -> Vec<Vec<usize>> {
    let at = |i: usize| key(i).unwrap_or(f64::INFINITY);
    let given: Vec<usize> = ids.clone();
    ids.sort_by(|&a, &b| at(a).total_cmp(&at(b)));
    let joins = |first: usize, id: usize| match (key(first), key(id)) {
        (Some(a), Some(b)) => tie(a, b),
        (None, None) => true,
        _ => false,
    };
    let mut out: Vec<Vec<usize>> = Vec::new();
    for id in ids {
        match out.last_mut() {
            Some(run) if joins(run[0], id) => run.push(id),
            _ => out.push(vec![id]),
        }
    }
    for run in &mut out {
        // The first id stays the run's fastest until the cut is done.
        run.sort_by_key(|id| given.iter().position(|g| g == id));
    }
    out
}

/// The egress of a run, so that a rank holds only where it was made: the
/// first 16 hexadecimal digits of the SHA-256 of the proxy's host and port,
/// or [`DIRECT`]. No credential and no name of the proxy is kept.
pub fn egress(proxy: Option<(&str, u16)>) -> String {
    match proxy {
        None => DIRECT.to_string(),
        Some((host, port)) => {
            let digest = Sha256::digest(format!("{}:{port}", host.to_ascii_lowercase()).as_bytes());
            digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
        }
    }
}

/// A rank, as the cache keeps it: the figures of the hosts for each target,
/// from one egress.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rank {
    pub schema: u32,
    pub egress: String,
    /// The figures for each target, `HOST:PORT`: [`MOST_TARGETS`] at most.
    pub by_target: BTreeMap<String, Entry>,
    /// The samples of the sessions' own races (podssh T-607), by host: kept with
    /// or without a rank, and read where none holds.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub samples: BTreeMap<String, Vec<crate::rank_list::Sample>>,
    /// When the last background rank was made, in ms since the epoch; kept
    /// across ranks, as the samples are, for `status` and `doctor`.
    pub background_ms: i64,
    /// The data path of the hosts, by host and egress ([`crate::rank_path`]):
    /// a reader of before skips it, and a writer of before drops it. Of
    /// Unix alone: off Unix it is never read nor written.
    #[cfg_attr(unix, serde(skip_serializing_if = "BTreeMap::is_empty"))]
    #[cfg_attr(not(unix), serde(skip))]
    pub paths: crate::rank_path::Paths,
}

/// The rank of one target.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    /// When it was made, in ms since the epoch.
    pub made_ms: i64,
    pub rounds: u32,
    /// Whether the user named the hosts (`--relay-host`): then the rank is
    /// of those hosts, not of the default list.
    pub named: bool,
    /// The hosts, in the order to try them.
    pub hosts: Vec<Figures>,
    /// Who made it: [`ON_DEMAND`] or [`BACKGROUND`]; empty reads as `relay rank`.
    pub source: String,
    /// A background rank that its session left before each host of its
    /// plan: a later session goes on with it (podssh T-608).
    pub partial: bool,
}

/// Whose order a session reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// The rank of the target of the session.
    Own,
    /// The session has no rank for its target: the order is of the newest
    /// rank of another target.
    Other,
}

impl Order {
    /// The words for output.
    pub fn word(self) -> &'static str {
        match self {
            Order::Own => "the rank of this target",
            Order::Other => "no rank of this target; the order is of the last rank of another target",
        }
    }
}

impl Entry {
    /// Whether a session made it in its background (podssh T-608).
    pub fn background(&self) -> bool {
        self.source == BACKGROUND
    }

    /// Its age at `now_ms`; `None` for a time from the future, of a clock
    /// that moved.
    pub fn age(&self, now_ms: i64) -> Option<Duration> {
        (self.made_ms > 0 && self.made_ms <= now_ms).then(|| Duration::from_millis((now_ms - self.made_ms) as u64))
    }

    /// Whether its figures are younger than [`HOLDS`] at `now_ms`.
    pub fn holds(&self, now_ms: i64) -> bool {
        self.age(now_ms).is_some_and(|age| age < HOLDS)
    }

    /// The figure that ordered its hosts.
    pub fn basis(&self) -> Basis {
        basis(&self.hosts)
    }

    /// The first host that opened.
    pub fn first(&self) -> Option<&Figures> {
        self.hosts.iter().find(|h| h.opened > 0)
    }
}

impl Rank {
    /// Whether the file is of this form and of `egress`.
    pub fn is_for(&self, egress: &str) -> bool {
        self.schema == SCHEMA && self.egress == egress
    }

    /// The entry of `target` when it holds at `now_ms` for `egress`.
    pub fn entry(&self, target: &str, now_ms: i64, egress: &str) -> Option<&Entry> {
        self.by_target.get(target).filter(|e| self.is_for(egress) && e.holds(now_ms))
    }

    /// Whether a rank of `target` holds at `now_ms` for `egress`.
    pub fn holds(&self, target: &str, now_ms: i64, egress: &str) -> bool {
        self.entry(target, now_ms, egress).is_some()
    }

    /// What a session to `target` reads: its own entry, else the newest
    /// entry that holds, marked [`Order::Other`]; `None` when none holds.
    pub fn for_target(&self, target: &str, now_ms: i64, egress: &str) -> Option<(Order, &Entry)> {
        if let Some(own) = self.entry(target, now_ms, egress) {
            return Some((Order::Own, own));
        }
        self.by_target
            .values()
            .filter(|e| self.is_for(egress) && e.holds(now_ms))
            .max_by_key(|e| e.made_ms)
            .map(|e| (Order::Other, e))
    }

    /// Keep `entry` for `target`; drop each entry past [`HOLDS`], then the
    /// oldest while more than [`MOST_TARGETS`] remain.
    pub fn put(&mut self, target: &str, entry: Entry, now_ms: i64) {
        self.by_target.insert(target.to_string(), entry);
        self.by_target.retain(|_, e| e.holds(now_ms));
        while self.by_target.len() > MOST_TARGETS {
            let Some(oldest) = self.by_target.iter().min_by_key(|(_, e)| e.made_ms).map(|(t, _)| t.clone()) else {
                break;
            };
            self.by_target.remove(&oldest);
        }
    }
}

/// The rank kept in the cache, if one reads: the file of the directory
/// that writers use first ([`crate::rank_store::read`]).
pub fn load(cache: &cache::Cache) -> Option<Rank> {
    crate::rank_store::read(cache.dirs(), &cache.read_dirs())
}

/// [`load`] over explicit directories (for tests).
pub fn load_from(dirs: &[PathBuf]) -> Option<Rank> {
    cache::load_file_from(dirs, FILE).and_then(|text| serde_json::from_str(&text).ok())
}

/// Keep `rank` in the cache, a private file, with no lock; where it went.
/// A writer of the file uses [`crate::rank_store::update`].
pub fn save(cache: &cache::Cache, rank: &Rank) -> Result<PathBuf, String> {
    save_in(cache.dirs(), rank)
}

/// [`save`] over explicit directories (for tests).
pub fn save_in(dirs: &[PathBuf], rank: &Rank) -> Result<PathBuf, String> {
    let body = serde_json::to_vec_pretty(rank).map_err(|e| e.to_string())?;
    cache::store_file_in_first(dirs, FILE, &body)
}

/// Forget the rank, each copy under the lock of its directory
/// ([`crate::rank_store::forget`]); why it was kept, when it was.
pub fn forget(cache: &cache::Cache) -> Result<(), String> {
    crate::rank_store::forget(cache)
}

#[cfg(test)]
#[path = "rank_tests.rs"]
mod tests;
