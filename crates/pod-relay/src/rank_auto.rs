//! A rank that the client makes unasked, in the background of a session
//! (podssh T-608): only when the user asks for it, with the settings file's
//! `auto` or the word `auto` of the setting of the rank, and within the
//! bounds of podssh's ruling Q89: once for each target and egress while its
//! figures hold ([`rank::HOLDS`], hours), [`MOST`]
//! hosts, one probe each [`GAP`] at most, after the session ran [`DELAY`],
//! and never while a race of relay hosts runs. Each probe names a target
//! with `?dial=lazy` and sends no byte, so the relay dials no target (the
//! lazy open); then each host that opened gets one round of the two legs
//! ([`rank::Round`], [`TARGET_PROBES`] for each run): a session that dials
//! the target and reads its first byte, and a lazy session beside it. This
//! module holds the setting, the count of races ([`Races`]), the plan and
//! the rank that each probe adds to; the probes are the binary's, one at a
//! time.

use std::future::Future;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use tokio::sync::Notify;

use crate::cache::Cache;
use crate::rank::{self, BACKGROUND, Entry, Probe, Rank};
use crate::relay::default_relay_host;
use crate::settings::Settings;

/// How long a session runs before its first probe: a short run, as a
/// command's, makes none.
pub const DELAY: Duration = Duration::from_secs(60);
/// The least time from one probe's start to the next one's.
pub const GAP: Duration = Duration::from_secs(10);
/// The most hosts of the rank of a target, over each session that adds to it.
pub const MOST: usize = 8;
/// The WebSocket pings of each probe: a few KiB in all.
pub const PINGS: usize = 3;
/// The query of each probe: the relay dials on the client's first byte, and
/// a probe sends none.
pub const LAZY: &str = "?dial=lazy";
/// How often a probe that waits for the end of a race looks again.
const CALM_STEP: Duration = Duration::from_millis(250);

/// What asks for a rank in the background, in the words that set it, or
/// none: never by default (podssh Q89).
pub fn asked_by(settings: &Settings) -> Option<&'static str> {
    asked_from(settings.rank.as_deref(), settings.rank_auto_by_file)
}

/// Whether a session may rank in its background.
pub fn asked(settings: &Settings) -> bool {
    asked_by(settings).is_some()
}

/// [`asked_by`] with the variable and the file's word given: the variable
/// when it is set and not empty, else the file, as for the rank itself.
pub fn asked_from(var: Option<&str>, file_auto: bool) -> Option<&'static str> {
    match var.map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty()) {
        Some(word) => (word == "auto").then_some("PODSSH_RELAY_RANK=auto"),
        None => file_auto.then_some("RelayRank auto"),
    }
}

/// The waits of a background run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    pub delay: Duration,
    pub gap: Duration,
}

/// podssh Q89's waits, or in a build with debug assertions those of
/// `Settings::rank_pace`, for tests: each release binary keeps podssh Q89's bounds.
pub fn pace(settings: &Settings) -> Pace {
    let bounds = Pace { delay: DELAY, gap: GAP };
    if !cfg!(debug_assertions) {
        return bounds;
    }
    settings.rank_pace.as_deref().and_then(pace_of).unwrap_or(bounds)
}

/// `DELAY_MS,GAP_MS`, two whole numbers of milliseconds; else none.
pub fn pace_of(text: &str) -> Option<Pace> {
    let (delay, gap) = text.split_once(',')?;
    let ms = |t: &str| t.trim().parse::<u64>().ok().map(Duration::from_millis);
    Some(Pace { delay: ms(delay)?, gap: ms(gap)? })
}

/// The races of relay hosts in progress in a run, and the signal of each
/// one's start: a value of the caller's `Context`.
#[derive(Debug, Default)]
pub struct Races {
    count: AtomicUsize,
    start: Notify,
}

/// A race in progress, counted for as long as this lives.
pub struct Racing(Arc<Races>);

/// Count a race that starts: a background probe waits for its end, and one
/// in flight is dropped, so the probe never runs beside a race.
pub fn racing(races: &Arc<Races>) -> Racing {
    races.count.fetch_add(1, Ordering::SeqCst);
    races.start.notify_waiters();
    Racing(races.clone())
}

impl Drop for Racing {
    fn drop(&mut self) {
        self.0.count.fetch_sub(1, Ordering::SeqCst);
    }
}

impl Races {
    /// Whether a race runs now.
    pub fn a_race_runs(&self) -> bool {
        self.count.load(Ordering::SeqCst) > 0
    }

    /// Wait until no race runs.
    pub async fn calm(&self) {
        while self.a_race_runs() {
            tokio::time::sleep(CALM_STEP).await;
        }
    }

    /// `work`, unless a race runs or starts before it ends: then `None`, and
    /// `work` is dropped with its connection.
    pub async fn unless_a_race<F: Future>(&self, work: F) -> Option<F::Output> {
        // Made before the check, so that a race that starts in between wakes it.
        let started = self.start.notified();
        if self.a_race_runs() {
            return None;
        }
        tokio::select! {
            out = work => Some(out),
            () = started => None,
        }
    }
}

/// `host` with `:443` left out, as a pool names its hosts.
fn bare(host: &str) -> &str {
    host.strip_suffix(":443").unwrap_or(host)
}

/// Whether two names are of one host.
fn same(a: &str, b: &str) -> bool {
    bare(a).eq_ignore_ascii_case(bare(b))
}

/// The hosts of a rank, in order: the default host, then its pool as
/// `/relays.json` gave it, [`MOST`] at most.
pub fn hosts(cache: &Cache) -> Vec<String> {
    let pool = crate::pool::alternates(cache, default_relay_host());
    first_hosts(std::iter::once(default_relay_host().to_string()).chain(pool))
}

/// The first [`MOST`] names of `names`, each once.
fn first_hosts(names: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in names {
        if out.len() < MOST && !out.iter().any(|h| same(h, &name)) {
            out.push(name);
        }
    }
    out
}

/// Whether `entry` is a background rank that a run goes on with: partial,
/// and still holding.
fn goes_on(entry: &Entry, now_ms: i64) -> bool {
    entry.holds(now_ms) && entry.background() && entry.partial && !entry.named
}

/// The hosts that a background run probes now for `target`, in order, or
/// `None` when no run is due: a rank of the target that holds for `egress`
/// blocks one, `relay rank`'s or a whole background rank, but a partial
/// background rank, which a run goes on with, probing only the hosts that
/// it lacks, so a rank of a target never holds more than [`MOST`].
pub fn plan(kept: Option<&Rank>, hosts: &[String], egress: &str, target: &str, now_ms: i64) -> Option<Vec<String>> {
    let first = first_hosts(hosts.iter().cloned());
    let Some(entry) = kept.and_then(|k| k.entry(target, now_ms, egress)) else { return Some(first) };
    if !goes_on(entry, now_ms) {
        return None;
    }
    let room = MOST.saturating_sub(entry.hosts.len());
    let lacks = |h: &String| !entry.hosts.iter().any(|f| same(&f.host, h));
    Some(first.into_iter().filter(lacks).take(room).collect())
}

/// What a background run adds a probe to.
pub struct Run<'a> {
    pub egress: &'a str,
    /// `HOST:PORT` of the target of the session: the probes name it, and
    /// only the round of the legs dials it.
    pub target: &'a str,
    pub now_ms: i64,
}

/// The rank after one background probe of `host`: the rank of the file for
/// the run's egress (the samples and the data paths of another file stay),
/// with the host's figures in the entry of the run's target; a partial
/// background entry that holds is the one that gains them, else the entry
/// is new. The hosts are in order, and the entry is `partial` while `more`
/// hosts of the plan wait. A writer of the file calls it in
/// [`crate::rank_store::update`].
pub fn with_probe(kept: Option<Rank>, run: &Run, host: &str, probe: Probe, more: bool) -> Rank {
    let mut made = match kept {
        Some(k) if k.is_for(run.egress) => k,
        old => {
            let old = old.unwrap_or_default();
            let (samples, paths) = (old.samples, old.paths);
            Rank { schema: rank::SCHEMA, egress: run.egress.to_string(), samples, paths, ..Rank::default() }
        }
    };
    let mut entry = match made.by_target.remove(run.target) {
        Some(e) if goes_on(&e, run.now_ms) => e,
        _ => Entry { made_ms: run.now_ms, rounds: 1, source: BACKGROUND.to_string(), ..Entry::default() },
    };
    let name = if host.contains(':') { host.to_string() } else { format!("{host}:443") };
    let legs = entry.hosts.iter().find(|f| same(&f.host, &name)).map(|f| (f.client_leg_ms, f.target_leg_ms));
    entry.hosts.retain(|f| !same(&f.host, &name));
    let mut figures = rank::figures(&name, &[probe]);
    if let Some((client, target)) = legs.filter(|_| figures.legs_ms().is_none()) {
        (figures.client_leg_ms, figures.target_leg_ms) = (client, target);
    }
    entry.hosts.push(figures);
    entry.hosts = rank::order(std::mem::take(&mut entry.hosts));
    entry.partial = more;
    made.background_ms = run.now_ms;
    made.put(run.target, entry, run.now_ms);
    made
}

/// The rounds of the legs of one run: each host of the plan that opened, so
/// that the rank of a target reaches [`rank::Basis::Legs`] in the run that
/// made it (the figures of a target expire together).
pub const TARGET_PROBES: usize = MOST;

/// The host of `target` that gets the next round of the legs: the first in
/// order that opened, has no legs, and is not in `tried` (the hosts that this
/// run gave a round, with a failure too). `None` when each host that opened
/// has its legs, or when [`TARGET_PROBES`] hosts were tried. A round dials
/// the target once, and [`GAP`] spaces the rounds, so the target sees
/// [`TARGET_PROBES`] connections at most for each rank.
pub fn legs_due<'a>(rank: &'a Rank, target: &str, tried: &[String]) -> Option<&'a str> {
    if tried.len() >= TARGET_PROBES {
        return None;
    }
    let entry = rank.by_target.get(target)?;
    let untried = |f: &&rank::Figures| !tried.iter().any(|t| same(t, &f.host));
    entry.hosts.iter().filter(untried).find(|f| f.opened > 0 && f.legs_ms().is_none()).map(|f| f.host.as_str())
}

/// `rank` with the legs of `host` for `target` from one `round`; the hosts go
/// in order again, by the two legs once each host has them. A host or a
/// target that the rank lacks changes nothing.
pub fn with_round(mut rank: Rank, target: &str, host: &str, round: rank::Round) -> Rank {
    if let Some(entry) = rank.by_target.get_mut(target) {
        if let Some(f) = entry.hosts.iter_mut().find(|f| same(&f.host, host)) {
            *f = std::mem::take(f).with_legs(&[round]);
        }
        entry.hosts = rank::order(std::mem::take(&mut entry.hosts));
    }
    rank
}

#[cfg(test)]
#[path = "rank_auto_tests.rs"]
mod tests;
