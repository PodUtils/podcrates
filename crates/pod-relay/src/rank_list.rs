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
/// the rank is on or off, as they cost nothing to keep.
pub fn keep(ctx: &Context, samples: &Samples) {
    let taken: Vec<(String, f64)> = std::mem::take(&mut *samples.lock().unwrap_or_else(|e| e.into_inner()));
    if taken.is_empty() {
        return;
    }
    let now = crate::pool::now_ms();
    let mut kept = rank::load(&ctx.cache).unwrap_or(Rank { schema: rank::SCHEMA, ..Rank::default() });
    if kept.schema != rank::SCHEMA {
        kept = Rank { schema: rank::SCHEMA, samples: kept.samples, ..Rank::default() };
    }
    // The egress of each host by its name alone: a port is no proxy's.
    let egress = |name: &str| egress_for(ctx, name.rsplit_once(':').map_or(name, |(host, _)| host));
    add(&mut kept.samples, &taken, &egress, now);
    let _ = rank::save(&ctx.cache, &kept);
}

/// `taken` into `samples`, each with the egress that `egress` names for
/// its host, each host's last [`SAMPLES`] kept.
pub fn add(
    samples: &mut BTreeMap<String, Vec<Sample>>,
    taken: &[(String, f64)],
    egress: &dyn Fn(&str) -> String,
    now_ms: i64,
) {
    for (host, open_ms) in taken {
        let each = samples.entry(host.clone()).or_default();
        each.push(Sample { at_ms: now_ms, egress: egress(host), open_ms: *open_ms });
        let over = each.len().saturating_sub(SAMPLES);
        each.drain(..over);
    }
}

/// Which order a run of the default list to `target` takes now, in a word,
/// for `status` and `doctor`: `rank`, `rank of another target`, `samples`,
/// `pool`, or `off`. `samples` is the word only where a host of the list
/// (the default host and the cached pool) has a timing of this egress.
pub fn order_now(ctx: &Context, primary: &str, target: &str) -> &'static str {
    if !enabled(&ctx.settings) {
        return "off";
    }
    let mut names = vec![primary.to_string()];
    names.extend(crate::pool::alternates(&ctx.cache, primary));
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    word(rank::load(&ctx.cache).as_ref(), &names, target, &egress_for(ctx, primary), crate::pool::now_ms())
}

/// [`order_now`] for the hosts `names` of the list, with the rank kept: a
/// word of the rank where one holds, `samples` only when a host of `names`
/// has a timing, else `pool`.
fn word(kept: Option<&Rank>, names: &[&str], target: &str, egress: &str, now_ms: i64) -> &'static str {
    let Some(kept) = kept else { return "pool" };
    match kept.for_target(target, now_ms, egress).filter(|(_, e)| !e.named) {
        Some((Order::Own, _)) => return "rank",
        Some((Order::Other, _)) => return "rank of another target",
        None => {}
    }
    let some = names.iter().any(|n| kept.samples.get(*n).is_some_and(|s| sampled(n, s, egress, now_ms).is_some()));
    if some { "samples" } else { "pool" }
}

#[cfg(test)]
#[path = "rank_list_tests.rs"]
mod tests;
