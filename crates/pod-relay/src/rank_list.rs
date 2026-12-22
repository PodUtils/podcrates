//! The default list of relay hosts takes the rank (podssh T-607): the pool's hosts
//! in the order that a rank measured from this host gives, the default host
//! at its own place among them, and samples of each session's own race,
//! which order the pool where no rank holds. A list that the user named
//! keeps its order; the record of failures still moves hosts within any
//! list (`failures::order`). The samples cost no connection: they are the
//! times of the race's own attempts: a rank costs no connection that the
//! user did not ask for.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::context::Context;
use crate::rank::{self, Figures, Order, Probe, Rank};
use crate::relay::{Relay, RelayList};
use crate::settings::Settings;

/// The samples kept of each host.
pub const SAMPLES: usize = 8;

/// [`adapted_first`]: a host goes first when the median of its recent opens
/// is at least this factor faster than the one of the first host...
pub const ADAPT_FACTOR: f64 = 1.5;
/// ... and at least this many milliseconds faster.
pub const ADAPT_MARGIN_MS: f64 = 100.0;
/// ... with at least this many samples of the first host (one sample is
/// noise) and one sample of the faster host (one fast open is enough to try
/// it again; its next samples correct it)...
pub const ADAPT_MIN_SAMPLES: usize = 2;
/// ... each of them younger than this, of the same egress.
pub const ADAPT_HOLDS: Duration = Duration::from_secs(2 * 3600);

/// Whether the rank and the samples order the default list: not with the
/// word `no` of the setting of the rank (or `off`, `0`), nor with the
/// settings file's `no` where the variable is unset or empty, as the file is
/// below the variable.
pub fn enabled(settings: &Settings) -> bool {
    enabled_from(settings.rank.as_deref(), settings.rank_by_file)
}

/// [`enabled`] with the variable and the settings file's word given.
pub fn enabled_from(var: Option<&str>, file_on: bool) -> bool {
    match var.map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty()) {
        Some(word) => !matches!(word.as_str(), "no" | "off" | "0"),
        None => file_on,
    }
}

/// One sample: a session of the race that opened, timed from its dial to
/// the upgrade, the token's time left out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    pub at_ms: i64,
    pub egress: String,
    pub open_ms: f64,
}

/// The samples of one run: each host that opened, and its time.
pub type Samples = Mutex<Vec<(String, f64)>>;

/// The egress of a run to `host`: the proxy that it goes through, by its
/// digest, or `direct`.
pub fn egress_for(ctx: &Context, host: &str) -> String {
    match (ctx.proxy_of)(host) {
        Some(proxy) => rank::egress(Some((&proxy.host, proxy.port))),
        None => rank::egress(None),
    }
}

/// The egress that an open of `relay` proved, from `before`, its egress
/// before the dial ([`crate::open::Opened::egress`]): only for a relay on
/// the port of the word of the caller ([`Context::fixed_port`]), with the
/// same egress now. Else `None`.
pub(crate) fn proven_egress(ctx: &Context, relay: &Relay, before: Option<String>) -> Option<String> {
    let fixed = ctx.fixed_port() == Some(relay.port);
    before.filter(|e| fixed && *e == egress_for(ctx, &relay.host))
}

/// `host` with its `:443` left out, as a pool names its hosts.
fn bare(host: &str) -> &str {
    host.strip_suffix(":443").unwrap_or(host)
}

/// A host's opened figures from its samples of `egress` within a day.
fn sampled(host: &str, samples: &[Sample], egress: &str, now_ms: i64) -> Option<Figures> {
    let day = rank::SAMPLE_HOLDS.as_millis() as i64;
    let probes: Vec<Probe> = samples
        .iter()
        .filter(|s| s.egress == egress && s.at_ms <= now_ms && now_ms - s.at_ms < day)
        .map(|s| Probe { open_ms: Some(s.open_ms), ping_ms: None, why: None, ..Probe::default() })
        .collect();
    (!probes.is_empty()).then(|| rank::figures(host, &probes))
}

/// Where `names` go, by the rank that holds for `target`, else by the rank
/// of the last other target, else by the samples: the indexes of `names` in
/// order; those that none names keep their order, after the others. Which
/// rank it was comes with them, `None` for samples or none.
fn by_measure(
    names: &[&str],
    kept: Option<&Rank>,
    target: &str,
    egress: &str,
    now_ms: i64,
    samples: bool,
) -> (Vec<usize>, Option<Order>) {
    let rest = |taken: &[usize]| (0..names.len()).filter(|i| !taken.contains(i)).collect::<Vec<_>>();
    let Some(kept) = kept else { return ((0..names.len()).collect(), None) };
    if let Some((which, entry)) = kept.for_target(target, now_ms, egress).filter(|(_, e)| !e.named) {
        let mut taken = Vec::new();
        for host in entry.hosts.iter().filter(|h| h.opened > 0) {
            if let Some(i) = names.iter().position(|n| n.eq_ignore_ascii_case(bare(&host.host)))
                && !taken.contains(&i)
            {
                taken.push(i);
            }
        }
        let mut order = taken.clone();
        order.extend(rest(&taken));
        return (order, Some(which));
    }
    if !samples {
        return ((0..names.len()).collect(), None);
    }
    let figures: Vec<(usize, Figures)> = names
        .iter()
        .enumerate()
        .filter_map(|(i, n)| kept.samples.get(*n).and_then(|s| sampled(n, s, egress, now_ms)).map(|f| (i, f)))
        .collect();
    let ordered = rank::order(figures.iter().map(|(_, f)| f.clone()).collect());
    let mut taken: Vec<usize> = Vec::new();
    for f in ordered {
        if let Some((i, _)) = figures.iter().find(|(_, g)| g.host == f.host) {
            taken.push(*i);
        }
    }
    let mut order = taken.clone();
    order.extend(rest(&taken));
    (order, None)
}

/// The pool of the default list in the order that this host measured: by
/// the rank of `target` when one holds for this egress, else by the last
/// rank of another target, else by the samples, else as `/relays.json` gave
/// it. The default list takes its first hosts.
pub fn alternates(pool: Vec<String>, kept: Option<&Rank>, target: &str, egress: &str, now_ms: i64) -> Vec<String> {
    let names: Vec<&str> = pool.iter().map(String::as_str).collect();
    let (order, _) = by_measure(&names, kept, target, egress, now_ms, true);
    order.into_iter().map(|i| pool[i].clone()).collect()
}

/// The list as a run tries it: a list that the user named as it is; the
/// default list with each host at its place in the rank that holds, the
/// default host among them, and which rank gave the order. Only a rank
/// moves the default host: the samples come from the hosts that a run
/// tried, under its own conditions.
pub fn placed(
    list: &RelayList,
    kept: Option<&Rank>,
    target: &str,
    egress: &str,
    now_ms: i64,
) -> (Vec<Relay>, Option<Order>) {
    if list.explicit {
        return (list.hosts.clone(), None);
    }
    let named: Vec<String> = list.hosts.iter().map(crate::token::relay_name).collect();
    let names: Vec<&str> = named.iter().map(String::as_str).collect();
    let (order, which) = by_measure(&names, kept, target, egress, now_ms, false);
    (order.into_iter().map(|i| list.hosts[i].clone()).collect(), which)
}

/// The list of a run to `target`, read from the cache: [`placed`] with the
/// rank kept when the rank is on, else the list as it is; then the
/// preferred middlewares of the cached pool first (PodUtils/podssh#404,
/// [`crate::pool::middleware::first`]). A list that the user named stays as
/// it is. The [`Order`] is `Other` when the order is of another target: the
/// caller says so.
pub fn placed_now(ctx: &Context, list: &RelayList, target: &str) -> (Vec<Relay>, Option<Order>) {
    if list.explicit {
        return (list.hosts.clone(), None);
    }
    let (order, which) = if enabled(&ctx.settings) { ranked(ctx, list, target) } else { (list.hosts.clone(), None) };
    (crate::pool::middleware::first(order, &crate::pool::preferred(&ctx.cache, &list.primary().host)), which)
}

pub use crate::rank_path::Adapted;

/// The index of the host of `hosts` (the order of a run, its first host
/// first) to try first in place of the first host (`Settings::adaptive_order`),
/// of the hosts that `healthy` marks, and why. First the data path
/// ([`crate::rank_path::path_first`], samples of a day; with no sample of
/// the first host, [`crate::rank_path::near_first`]); else the opens: a
/// host whose recent opens of `egress` (one or more) have a median
/// [`ADAPT_FACTOR`] and [`ADAPT_MARGIN_MS`] faster than those of the first
/// host ([`ADAPT_MIN_SAMPLES`] or more), the fastest of them, but not one
/// whose data path is decisively slower than the first host's. None when the
/// samples are too few or too old, or no host is that much faster: the order
/// stays. The samples are of the sessions of the runs: no connection. The
/// data paths count only for a host on `fixed_port` ([`Context::fixed_port`])
/// and an `egress` that is a proxy's digest: the same rule as their write,
/// for the promotion and for the first host alike.
pub fn adapted(
    hosts: &[Relay],
    healthy: &[bool],
    kept: Option<&Rank>,
    egress: &str,
    fixed_port: Option<u16>,
    now_ms: i64,
) -> Option<(usize, Adapted)> {
    let kept = kept?;
    let names: Vec<String> = hosts.iter().map(crate::token::relay_name).collect();
    names.first()?;
    let mut eligible = crate::rank_path::Paths::new();
    if cfg!(unix) && crate::rank_path::is_digest(egress) {
        for (_, name) in hosts.iter().zip(&names).filter(|(r, _)| fixed_port == Some(r.port)) {
            let key = crate::rank_path::pair(name, egress);
            if let Some(samples) = kept.paths.get(&key) {
                eligible.insert(key, samples.clone());
            }
        }
    }
    let paths = &eligible;
    if let Some(i) = crate::rank_path::path_first(&names, healthy, paths, egress, now_ms) {
        return Some((i, Adapted::Path));
    }
    // The first host on another port has no sample by the rule of the write:
    // no promotion by its absence.
    let first_on_port = hosts.first().is_some_and(|r| fixed_port == Some(r.port));
    if let Some(i) = crate::rank_path::near_first(&names, healthy, paths, egress, now_ms).filter(|_| first_on_port) {
        return Some((i, Adapted::Near));
    }
    let path = |i: usize| crate::rank_path::median(paths, &names[i], egress, now_ms);
    let first_path = path(0);
    // A first host with a much faster data path keeps its place.
    let path_worse =
        |i: usize| first_path.zip(path(i)).is_some_and(|(first, it)| crate::rank_path::decisive(it, first));
    let holds = ADAPT_HOLDS.as_millis() as i64;
    let median = |name: &str, least: usize| -> Option<f64> {
        let mut opens: Vec<f64> = kept
            .samples
            .get(name)?
            .iter()
            .filter(|s| s.egress == egress && now_ms.checked_sub(s.at_ms).is_some_and(|age| (0..holds).contains(&age)))
            .map(|s| s.open_ms)
            .filter(|ms| ms.is_finite() && *ms >= 0.0)
            .collect();
        if opens.len() < least {
            return None;
        }
        opens.sort_by(f64::total_cmp);
        let mid = opens.len() / 2;
        Some(if opens.len().is_multiple_of(2) { (opens[mid - 1] + opens[mid]) / 2.0 } else { opens[mid] })
    };
    let first = median(names.first()?, ADAPT_MIN_SAMPLES)?;
    let (best, ms) = names
        .iter()
        .enumerate()
        .skip(1)
        .filter(|(i, _)| healthy.get(*i).copied().unwrap_or(false) && !path_worse(*i))
        .filter_map(|(i, name)| median(name, 1).map(|ms| (i, ms)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    (first >= ms * ADAPT_FACTOR && first - ms >= ADAPT_MARGIN_MS).then_some((best, Adapted::Opens))
}

/// The index of [`adapted`] alone, with no data path (no
/// [`Context::fixed_port`]).
pub fn adapted_first(
    hosts: &[Relay],
    healthy: &[bool],
    kept: Option<&Rank>,
    egress: &str,
    now_ms: i64,
) -> Option<usize> {
    adapted(hosts, healthy, kept, egress, None, now_ms).map(|(i, _)| i)
}

/// [`adapted_first`] on the order of a run (`order`, indexes of `listed`),
/// with `Settings::adaptive_order` on and a list that the user did not name:
/// after each other order, so that a proven host or a preferred middleware
/// does not keep a much slower host first. A host that failed lately (the
/// record of failures) is not healthy.
pub(crate) fn adapt(
    ctx: &Context,
    list: &RelayList,
    listed: &[Relay],
    order: &mut Vec<usize>,
    records: &crate::failures::Records,
    notes: &mut (dyn FnMut(&str) + Send),
) {
    // The rank off (`enabled`) leaves the samples out of the order too.
    if !ctx.settings.adaptive_order || list.explicit || !enabled(&ctx.settings) {
        return;
    }
    let now_ms = crate::pool::now_ms();
    let hosts: Vec<Relay> = order.iter().map(|&i| listed[i].clone()).collect();
    let Some(primary) = hosts.first() else { return };
    let egress = egress_for(ctx, &primary.host);
    // A host that failed lately, or that goes out through another egress
    // now than the first host, is not a candidate: its samples are not of
    // the way that it takes.
    let healthy: Vec<bool> = hosts
        .iter()
        .map(|r| {
            records.get(crate::failures::WEBSOCKET, &r.host).and_then(|e| e.last(now_ms)).is_none()
                && egress_for(ctx, &r.host) == egress
        })
        .collect();
    let kept = rank::load(&ctx.cache);
    let Some((i, why)) = adapted(&hosts, &healthy, kept.as_ref(), &egress, ctx.fixed_port(), now_ms) else { return };
    let (host, first) = (crate::token::relay_name(&hosts[i]), crate::token::relay_name(primary));
    notes(&why.note(&host, &first));
    let fast = order.remove(i);
    order.insert(0, fast);
}

/// The hosts of a run to `target` in the order that it tries them: the
/// order of the rank and of the preferred middlewares of `refreshed`
/// ([`placed_now`]), the record of failures ([`crate::failures::order`]),
/// then [`adapt`] for the list `relays`. Each move is a line of `notes`.
pub(crate) fn run_order(
    ctx: &Context,
    relays: &RelayList,
    refreshed: &RelayList,
    target: &str,
    records: &crate::failures::Records,
    notes: &mut (dyn FnMut(&str) + Send),
) -> Vec<Relay> {
    let (listed, which) = placed_now(ctx, refreshed, target);
    if which == Some(Order::Other) {
        notes(Order::Other.word());
    }
    let now = crate::pool::now_ms();
    let (mut order, moved) = crate::failures::order(crate::failures::WEBSOCKET, &listed, records, now);
    for note in moved {
        notes(&note);
    }
    adapt(ctx, relays, &listed, &mut order, records, notes);
    order.into_iter().map(|i| listed[i].clone()).collect()
}

/// [`placed`] with the rank kept, and the order by measured rate in shadow.
fn ranked(ctx: &Context, list: &RelayList, target: &str) -> (Vec<Relay>, Option<Order>) {
    let egress = egress_for(ctx, &list.primary().host);
    let now = crate::pool::now_ms();
    let (order, which) = placed(list, rank::load(&ctx.cache).as_ref(), target, &egress, now);
    // The order by measured rate, in shadow (T-814): a line where it
    // differs, and no change of the order.
    let names: Vec<String> = order.iter().map(crate::token::relay_name).collect();
    let by_rate = crate::rates::order(&names, &crate::rates::load(&ctx.cache), &egress, now);
    if by_rate.iter().map(|(n, _)| n).ne(names.iter()) {
        let shown: Vec<String> =
            by_rate.iter().map(|(n, r)| r.map_or_else(|| n.clone(), |r| format!("{n} {r:.1} MiB/s"))).collect();
        tracing::debug!(order = %names.join(", "), by_rate = %shown.join(", "), "the order by measured rate differs");
    }
    (order, which)
}

/// A session of the race that opened, timed; by the host's name, with its
/// port when it is not 443, as a pool and a rank name it.
pub fn sample(samples: &Samples, relay: &Relay, took: Duration) {
    let mut kept = samples.lock().unwrap_or_else(|e| e.into_inner());
    kept.push((crate::token::relay_name(relay), took.as_secs_f64() * 1000.0));
}

/// Keep the samples of a run in the rank's file, the last [`SAMPLES`] of
/// each host, with when and the egress; with or without a rank, whether
/// the rank is on or off, as they cost nothing to keep. Under the lock of
/// the file ([`crate::rank_store::update`]), which it waits for: call it
/// where a thread may block, or call [`keep_later`].
pub fn keep(ctx: &Context, samples: &Samples) {
    let taken = Taken::of(ctx, samples);
    taken.keep(ctx);
}

/// [`keep`] off the async workers: the time and the egress of the samples
/// are taken now, the file work runs where a thread may block
/// (`spawn_blocking`), and the run goes on at once. With no runtime, at
/// once.
pub fn keep_later(ctx: &Context, samples: &Samples) {
    let taken = Taken::of(ctx, samples);
    if taken.samples.is_empty() {
        return;
    }
    let ctx = ctx.clone();
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => drop(runtime.spawn_blocking(move || taken.keep(&ctx))),
        Err(_) => taken.keep(&ctx),
    }
}

/// The samples of a run, with their time and the egress of each host at
/// the end of the run.
struct Taken {
    samples: Vec<(String, f64)>,
    egress: BTreeMap<String, String>,
    now_ms: i64,
}

impl Taken {
    fn of(ctx: &Context, samples: &Samples) -> Taken {
        let samples: Vec<(String, f64)> = std::mem::take(&mut *samples.lock().unwrap_or_else(|e| e.into_inner()));
        // The egress of each host by its name alone: a port is no proxy's.
        let egress_of = |name: &str| egress_for(ctx, name.rsplit_once(':').map_or(name, |(host, _)| host));
        let egress = samples.iter().map(|(name, _)| (name.clone(), egress_of(name))).collect();
        Taken { samples, egress, now_ms: crate::pool::now_ms() }
    }

    fn keep(&self, ctx: &Context) {
        if self.samples.is_empty() {
            return;
        }
        let egress = |name: &str| self.egress.get(name).cloned().unwrap_or_default();
        // A file that is not kept costs the next run its order, nothing else.
        let wait = crate::rank_store::Wait::Up(crate::rank_store::LOCK_WAIT);
        let _ = crate::rank_store::update(&ctx.cache, wait, |kept| {
            add(&mut kept.samples, &self.samples, &egress, self.now_ms)
        });
    }
}

/// Drop the oldest open samples (eight at most) of `samples`, each host
/// with none left too: the room of a file that is too large. Whether one
/// went.
pub(crate) fn drop_oldest(samples: &mut BTreeMap<String, Vec<Sample>>) -> bool {
    // The eight oldest by the time of each, a tie by the host, then by the
    // place in the host's list: the same eight for each run.
    let mut all: Vec<(i64, String, usize)> = samples
        .iter()
        .flat_map(|(host, each)| each.iter().enumerate().map(move |(i, s)| (s.at_ms, host.clone(), i)))
        .collect();
    if all.is_empty() {
        return false;
    }
    all.sort();
    all.truncate(8);
    for (host, each) in samples.iter_mut() {
        let mut i = 0;
        each.retain(|_| {
            let go = all.iter().any(|(_, h, at)| h == host && *at == i);
            i += 1;
            !go
        });
    }
    samples.retain(|_, each| !each.is_empty());
    true
}

/// `taken` into `samples`, each with the egress that `egress` names for
/// its host, taken at `now_ms`; each host keeps its [`SAMPLES`] newest by
/// the time of each sample (a late write of an old run evicts no newer
/// sample).
pub fn add(
    samples: &mut BTreeMap<String, Vec<Sample>>,
    taken: &[(String, f64)],
    egress: &dyn Fn(&str) -> String,
    now_ms: i64,
) {
    for (host, open_ms) in taken {
        let each = samples.entry(host.clone()).or_default();
        each.push(Sample { at_ms: now_ms, egress: egress(host), open_ms: *open_ms });
        each.sort_by_key(|s| s.at_ms);
        let over = each.len().saturating_sub(SAMPLES);
        each.drain(..over);
    }
}

/// Which order a run of the default list to `target` takes now, in a word,
/// for `status` and `doctor`: `rank`, `rank of another target`, `samples`,
/// `pool`, or `off`.
pub fn order_now(ctx: &Context, primary: &str, target: &str) -> &'static str {
    if !enabled(&ctx.settings) {
        return "off";
    }
    let Some(kept) = rank::load(&ctx.cache) else { return "pool" };
    let (egress, now) = (egress_for(ctx, primary), crate::pool::now_ms());
    match kept.for_target(target, now, &egress).filter(|(_, e)| !e.named) {
        Some((Order::Own, _)) => return "rank",
        Some((Order::Other, _)) => return "rank of another target",
        None => {}
    }
    let some = kept.samples.iter().any(|(host, s)| sampled(host, s, &egress, now).is_some());
    if some { "samples" } else { "pool" }
}

#[cfg(test)]
#[path = "rank_list_tests.rs"]
mod tests;

#[cfg(all(test, unix))]
#[path = "rank_path_order_tests.rs"]
mod path_tests;
