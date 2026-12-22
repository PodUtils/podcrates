//! The data path in the order of a run (T-869): [`adapted`] on its own, and
//! [`run_order`], the order that `open` dials, over a cache with the pool of
//! the ssh relay and its preferred middlewares.

use super::*;
use crate::failures::{Record, Records, WEBSOCKET};
use crate::rank_path::{PathSample, Paths, pair, record};

const NOW: i64 = 1_800_000_000_000;
const HOUR: i64 = 3600 * 1000;
/// The egress of a proxy: the same in each run.
const PROXIED: &str = "0123456789abcdef";

fn relay(host: &str) -> Relay {
    Relay { host: host.into(), port: 443 }
}

/// A rank with the open samples `opens` and the data paths `paths` (ms),
/// each of `egress`, taken `ago` ms before [`NOW`].
fn rank_of(opens: &[(&str, &[f64])], paths: &[(&str, &[f64])], egress: &str, ago: i64) -> Rank {
    let mut rank = Rank::default();
    for (host, ms) in opens {
        let each = ms.iter().map(|&open_ms| Sample { at_ms: NOW - 60_000, egress: egress.into(), open_ms });
        rank.samples.insert(host.to_string(), each.collect());
    }
    rank.paths = path_table(paths, egress, NOW - ago);
    rank
}

fn path_table(paths: &[(&str, &[f64])], egress: &str, at_ms: i64) -> Paths {
    let mut table = Paths::new();
    for (host, ms) in paths {
        for (i, &ms) in ms.iter().enumerate() {
            let sample = PathSample { at_ms, ms, id: i as u64, held: false };
            record(&mut table, &pair(host, egress), sample);
        }
    }
    table
}

/// The two hosts of the tests, the slow one first.
fn two() -> [Relay; 2] {
    [relay("mw.relay.test"), relay("near.relay.test")]
}

const NEUTRAL: &[f64] = &[300.0, 310.0];

/// The bounds count: 60 against 20 ms is 3 times and 40 ms. 119 against 40
/// misses the factor alone, 57 against 19 the margin alone; the order stays.
/// A first host with the decisively faster data path keeps its place
/// against a host whose opens are much faster.
#[test]
fn path_threshold_boundaries() {
    let all = [true, true];
    let case = |first: f64, near: f64| {
        let paths: &[(&str, &[f64])] = &[("mw.relay.test", &[first]), ("near.relay.test", &[near])];
        let kept = rank_of(&[("mw.relay.test", NEUTRAL), ("near.relay.test", NEUTRAL)], paths, PROXIED, HOUR);
        adapted(&two(), &all, Some(&kept), PROXIED, Some(443), NOW)
    };
    assert_eq!(case(60.0, 20.0), Some((1, Adapted::Path)), "60/20: both bounds met");
    assert_eq!(case(59.0, 19.0), Some((1, Adapted::Path)), "59/19: 3.1 times and 40 ms");
    assert_eq!(case(119.0, 40.0), None, "119/40: 2.98 times");
    assert_eq!(case(57.0, 19.0), None, "57/19: 38 ms");
    assert_eq!(case(59.0, 20.0), None, "59/20: neither");
    // The faster data path is first; the other opens much faster.
    let paths: &[(&str, &[f64])] = &[("mw.relay.test", &[20.0]), ("near.relay.test", &[60.0])];
    let opens: &[(&str, &[f64])] = &[("mw.relay.test", &[600.0, 610.0]), ("near.relay.test", &[100.0, 110.0])];
    let kept = rank_of(opens, paths, PROXIED, HOUR);
    assert_eq!(
        adapted(&two(), &all, Some(&kept), PROXIED, Some(443), NOW),
        None,
        "the incumbent with the faster data path"
    );
    let no_paths = rank_of(opens, &[], PROXIED, HOUR);
    assert_eq!(
        adapted(&two(), &all, Some(&no_paths), PROXIED, Some(443), NOW),
        Some((1, Adapted::Opens)),
        "without data paths"
    );
}

/// The table of a reopen to the middleware: opens 525-607 against 359-494
/// ms, 1.3 times, which the rule of the opens keeps; the data paths 150-230
/// against 14-55 ms move the near host first. A host that failed lately,
/// samples a day old, from the future or of another egress, keep the order.
#[test]
fn the_data_path_beats_an_open_time_table() {
    let opens: &[(&str, &[f64])] =
        &[("mw.relay.test", &[525.0, 560.0, 607.0]), ("near.relay.test", &[359.0, 420.0, 494.0])];
    let paths: &[(&str, &[f64])] =
        &[("mw.relay.test", &[150.0, 190.0, 230.0]), ("near.relay.test", &[14.0, 30.0, 55.0])];
    let all = [true, true];
    assert_eq!(
        adapted(&two(), &all, Some(&rank_of(opens, &[], PROXIED, HOUR)), PROXIED, Some(443), NOW),
        None,
        "1.3 times"
    );
    let at = |ago: i64| adapted(&two(), &all, Some(&rank_of(opens, paths, PROXIED, ago)), PROXIED, Some(443), NOW);
    assert_eq!(at(HOUR), Some((1, Adapted::Path)));
    assert_eq!(at(24 * HOUR - 1), Some((1, Adapted::Path)), "younger than a day");
    assert_eq!(at(24 * HOUR), None, "a day old");
    assert_eq!(at(-60_000), None, "from the future");
    let kept = rank_of(opens, paths, PROXIED, HOUR);
    assert_eq!(
        adapted(&two(), &[true, false], Some(&kept), PROXIED, Some(443), NOW),
        None,
        "the near host failed lately"
    );
    assert_eq!(adapted(&two(), &all, Some(&kept), "fedcba9876543210", Some(443), NOW), None, "another egress");
    // No proxy: no identity of the network, so no data path counts.
    let direct = rank_of(opens, paths, crate::rank::DIRECT, HOUR);
    assert_eq!(adapted(&two(), &all, Some(&direct), crate::rank::DIRECT, Some(443), NOW), None, "no proxy");
}

/// No host, an empty rank and an oversized history: no panic; each pair
/// counts its newest four samples by their time alone.
#[test]
fn empty_and_oversized_input() {
    let kept = rank_of(&[], &[("mw.relay.test", &[60.0])], PROXIED, HOUR);
    assert_eq!(adapted(&[], &[], Some(&kept), PROXIED, Some(443), NOW), None, "no host");
    assert_eq!(adapted(&two(), &[], Some(&Rank::default()), PROXIED, Some(443), NOW), None, "an empty rank, no health");
    // 100 samples of the first host: 96 old fast ones, then the 4 newest slow.
    let mut big = Rank::default();
    let key = pair("mw.relay.test", PROXIED);
    let mut each: Vec<PathSample> =
        (0..96).map(|i| PathSample { at_ms: NOW - HOUR - i, ms: 1.0, id: 0, held: false }).collect();
    each.extend((0..4).map(|i| PathSample { at_ms: NOW - i, ms: 600.0, id: 0, held: false }));
    big.paths.insert(key, each);
    big.paths.insert(pair("near.relay.test", PROXIED), vec![PathSample { at_ms: NOW, ms: 20.0, id: 0, held: false }]);
    for i in 0..500 {
        big.paths.insert(format!("{i:016x}@{PROXIED}"), vec![PathSample { at_ms: NOW, ms: 5.0, id: 0, held: false }]);
    }
    assert_eq!(
        adapted(&two(), &[true, true], Some(&big), PROXIED, Some(443), NOW),
        Some((1, Adapted::Path)),
        "600 against 20"
    );
    let mut bounded = big.paths.clone();
    crate::rank_path::bound(&mut bounded, NOW);
    assert_eq!(bounded.len(), crate::rank_path::MOST_PAIRS);
    assert!(bounded.values().all(|s| s.len() <= crate::rank_path::PATH_SAMPLES));
}

const BODY: &[u8] = include_bytes!("../tests/fixtures/pool/middlewares.json");
const LAX: &str = "mw-lax-1.ssh.relay.ajam.dev";
const T: &str = "github.com:22";

/// A cache with the pool of the ssh relay and its preferred middlewares,
/// and a context of `settings` whose hosts go through one proxy.
fn world(tag: &str, settings: Settings) -> (Context, RelayList, std::path::PathBuf) {
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), tag).unwrap();
    let cache = crate::cache::Cache::in_dirs(vec![dir.clone()]);
    let primary = crate::relay::default_relay_host();
    let pool = serde_json::json!({
        "fetched_ms": crate::pool::now_ms(),
        "hosts": crate::pool::parse_pool(BODY, primary).unwrap(),
        "preferred": crate::pool::middleware::preferred(BODY, primary),
    });
    cache.store_file(&crate::pool::file_name(primary), pool.to_string().as_bytes()).unwrap();
    let list = crate::relay::select_relays(None, None, &crate::pool::alternates(&cache, primary)).unwrap();
    let proxied: crate::context::ProxyOf =
        std::sync::Arc::new(|_: &str| Some(pod_proxy::Proxy::parse("http://192.0.2.8:3128").unwrap()));
    let ctx = Context::new(crate::testing::way(), cache).with_settings(settings).with_proxy_of(proxied);
    (ctx.with_fixed_proxy(Some(443)), list, dir)
}

fn adaptive() -> Settings {
    Settings { adaptive_order: true, ..Settings::default() }
}

/// The data paths `paths` of the egress of the proxy, taken `ago` ms ago.
fn seed(ctx: &Context, paths: &[(&str, &[f64])], egress: Option<&str>, ago: i64) {
    let egress = egress.map_or_else(|| egress_for(ctx, LAX), str::to_string);
    let at = crate::pool::now_ms() - ago;
    let wait = crate::rank_store::Wait::Up(crate::rank_store::LOCK_WAIT);
    crate::rank_store::update(&ctx.cache, wait, |rank| rank.paths = path_table(paths, &egress, at)).unwrap();
}

/// The hosts that a run dials, in order, and its notes.
fn dials(ctx: &Context, list: &RelayList, records: &Records) -> (Vec<String>, Vec<String>) {
    let mut notes = Vec::new();
    let order = run_order(ctx, list, list, T, records, &mut |n: &str| notes.push(n.to_string()));
    (order.into_iter().map(|r| r.host).collect(), notes)
}

/// The first host has no data path: a healthy host under 40 ms goes first,
/// as no host can be decisively faster. A host at 40 ms or more, a host that
/// is not healthy, or a held sample: the order stays (the opens are equal).
/// With a sample of the first host, the rule of the factor and the margin
/// decides again.
#[test]
fn a_near_host_goes_before_a_first_host_with_no_sample() {
    let case = |paths: &[(&str, &[f64])], healthy: [bool; 2]| {
        let kept = rank_of(&[("mw.relay.test", NEUTRAL), ("near.relay.test", NEUTRAL)], paths, PROXIED, HOUR);
        adapted(&two(), &healthy, Some(&kept), PROXIED, Some(443), NOW)
    };
    let all = [true, true];
    assert_eq!(case(&[("near.relay.test", &[11.0])], all), Some((1, Adapted::Near)), "11 ms");
    assert_eq!(case(&[("near.relay.test", &[39.9])], all), Some((1, Adapted::Near)), "39.9 ms");
    assert_eq!(case(&[("near.relay.test", &[40.0])], all), None, "40 ms: the first host could be faster");
    assert_eq!(case(&[("near.relay.test", &[11.0])], [true, false]), None, "not healthy");
    assert_eq!(case(&[("mw.relay.test", &[30.0]), ("near.relay.test", &[11.0])], all), None, "first sampled, 30/11");
    let mut held = rank_of(&[("mw.relay.test", NEUTRAL), ("near.relay.test", NEUTRAL)], &[], PROXIED, HOUR);
    let sample = PathSample { at_ms: NOW - HOUR, ms: 11.0, id: 1, held: true };
    record(&mut held.paths, &pair("near.relay.test", PROXIED), sample);
    assert_eq!(adapted(&two(), &all, Some(&held), PROXIED, Some(443), NOW), None, "a held sample");
    // The states in turn: the first host sampled far (decisive), then near
    // (it keeps its place), then its sample withdrawn (the near host again).
    type Step<'a> = (&'a [(&'a str, &'a [f64])], Option<(usize, Adapted)>);
    let steps: [Step; 3] = [
        (&[("mw.relay.test", &[150.0]), ("near.relay.test", &[11.0])], Some((1, Adapted::Path))),
        (&[("mw.relay.test", &[30.0]), ("near.relay.test", &[11.0])], None),
        (&[("near.relay.test", &[11.0])], Some((1, Adapted::Near))),
    ];
    for (paths, want) in steps {
        assert_eq!(case(paths, all), want, "{paths:?}");
    }
    // A first host on another port than the fixed one has no sample by rule:
    // no promotion by its absence.
    let kept = rank_of(
        &[("mw.relay.test", NEUTRAL), ("near.relay.test", NEUTRAL)],
        &[("near.relay.test", &[11.0])],
        PROXIED,
        HOUR,
    );
    let mixed = [Relay { host: "mw.relay.test".into(), port: 8443 }, relay("near.relay.test")];
    assert_eq!(adapted(&mixed, &all, Some(&kept), PROXIED, Some(443), NOW), None, "first host on 8443");
}

/// A restart with a data path of the default host alone (12 ms) and none of
/// the preferred middleware of the Worker: the default host is first.
#[test]
fn restart_with_a_near_path_alone_dials_it_first() {
    let primary = crate::relay::default_relay_host();
    let (ctx, list, dir) = world("pod-relay-path-near", adaptive());
    seed(&ctx, &[(primary, &[12.0])], None, HOUR);
    let (order, notes) = dials(&ctx, &list, &Records::default());
    assert_eq!(order[0], primary, "{order:?}");
    assert!(notes.iter().any(|n| n.contains("under 40 ms, and mw-lax-1") && n.contains("has none")), "{notes:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A restart three hours after the sessions: the preferred middleware of
/// the Worker at 180 ms and the default host at 25 ms; the first dial is the
/// default host. A day old, from the future, of another egress or with the
/// adaptation off: the middleware first, as before.
#[test]
fn restart_uses_local_path_over_worker_preference() {
    let primary = crate::relay::default_relay_host();
    let paths: &[(&str, &[f64])] = &[(LAX, &[180.0]), (primary, &[25.0])];
    let (ctx, list, dir) = world("pod-relay-path-restart", adaptive());
    seed(&ctx, paths, None, 3 * HOUR);
    let (order, notes) = dials(&ctx, &list, &Records::default());
    assert_eq!(order[0], primary, "{order:?}");
    assert!(notes.iter().any(|n| n.contains("its data path is faster than that of mw-lax-1")), "{notes:?}");
    for (why, egress, ago) in [
        ("a day old", None, 24 * HOUR),
        ("from the future", None, -60_000),
        ("another egress", Some("fedcba9876543210"), HOUR),
    ] {
        seed(&ctx, paths, egress, ago);
        assert_eq!(dials(&ctx, &list, &Records::default()).0[0], LAX, "{why}");
    }
    let (off, _, off_dir) = world("pod-relay-path-off", Settings::default());
    seed(&off, paths, None, 3 * HOUR);
    assert_eq!(dials(&off, &list, &Records::default()).0[0], LAX, "the adaptation off");
    let _ = (std::fs::remove_dir_all(dir), std::fs::remove_dir_all(off_dir));
}

/// The default host with a 15 ms data path that failed to open lately, or
/// rests after its strikes, goes last: the healthy middleware is first. A
/// host that the list does not have is never dialed, whatever its sample.
#[test]
fn open_failure_beats_fast_path() {
    let primary = crate::relay::default_relay_host();
    let (ctx, list, dir) = world("pod-relay-path-failure", adaptive());
    seed(&ctx, &[(LAX, &[180.0]), (primary, &[15.0]), ("unlisted.relay.test", &[1.0])], None, HOUR);
    let now = crate::pool::now_ms();
    let mut failed = Records::default();
    failed.update(WEBSOCKET, &[(primary.to_string(), "refused".into())], None, now);
    let mut resting = Records::default();
    let rest = Record { strikes: crate::failures::STRIKES, struck_ms: now - 1000, ..Record::default() };
    resting.hosts.insert(primary.to_string(), rest);
    for (why, records) in [("a fresh failure", failed), ("a rest after strikes", resting)] {
        let (order, _) = dials(&ctx, &list, &records);
        assert_eq!(order[0], LAX, "{why}: {order:?}");
        assert_eq!(order.last().map(String::as_str), Some(primary), "{why}");
        assert!(!order.iter().any(|h| h == "unlisted.relay.test"), "{why}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// Only the default host has a data path, at 79, 80 and 81 ms, with no
/// sample of the preferred middleware: the middleware gets its first dial
/// each time (no rule of a known host over an unknown one). Once its own
/// sessions give it 240 ms against 80, the default host goes first.
#[test]
fn unknown_preferred_is_not_starved() {
    let primary = crate::relay::default_relay_host();
    let (ctx, list, dir) = world("pod-relay-path-unknown", adaptive());
    for ms in [79.0, 80.0, 81.0] {
        seed(&ctx, &[(primary, &[ms])], None, HOUR);
        assert_eq!(dials(&ctx, &list, &Records::default()).0[0], LAX, "{ms} ms");
    }
    seed(&ctx, &[(LAX, &[240.0]), (primary, &[80.0])], None, HOUR);
    assert_eq!(dials(&ctx, &list, &Records::default()).0[0], primary);
    let _ = std::fs::remove_dir_all(dir);
}

/// The egress of an open is kept only when the caller's proxy is fixed for
/// the process, the relay is on port 443 (the port that `proxy_of` answers
/// for), and the proxy is the same before the dial and after the upgrade.
#[test]
fn an_open_proves_only_a_fixed_proxy_on_port_443() {
    let cache = crate::cache::Cache::none();
    let proxy: crate::context::ProxyOf =
        std::sync::Arc::new(|_: &str| pod_proxy::Proxy::parse("http://192.0.2.8:3128").ok());
    let ctx = Context::new(crate::testing::way(), cache).with_proxy_of(proxy);
    let fixed = ctx.clone().with_fixed_proxy(Some(443));
    let digest = crate::rank::egress(Some(("192.0.2.8", 3128)));
    let at = |port: u16| Relay { host: "a.relay.test".into(), port };
    assert_eq!(proven_egress(&fixed, &at(443), Some(digest.clone())), Some(digest.clone()));
    assert_eq!(proven_egress(&ctx, &at(443), Some(digest.clone())), None, "no word that the proxy is fixed");
    assert_eq!(proven_egress(&fixed, &at(8443), Some(digest.clone())), None, "another port");
    assert_eq!(proven_egress(&fixed, &at(443), None), None, "no egress before the dial");
    assert_eq!(proven_egress(&fixed, &at(443), Some("fedcba9876543210".into())), None, "another proxy before");
    // A selector that gives another proxy at each look.
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicU16::new(3000));
    let moving: crate::context::ProxyOf = std::sync::Arc::new(move |_: &str| {
        let port = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        pod_proxy::Proxy::parse(&format!("http://192.0.2.8:{port}")).ok()
    });
    let moving = fixed.clone().with_proxy_of(moving).with_fixed_proxy(Some(443));
    let before = egress_for(&moving, "a.relay.test");
    assert_eq!(proven_egress(&moving, &at(443), Some(before)), None, "the proxy changed");
    // A new selector or a new dialer ends the word, by a method or by the
    // field: a selector that gives A again (A->B->A) proves nothing.
    let again: crate::context::ProxyOf =
        std::sync::Arc::new(|_: &str| pod_proxy::Proxy::parse("http://192.0.2.8:3128").ok());
    assert_eq!(fixed.clone().with_proxy_of(again.clone()).fixed_port(), None, "with_proxy_of");
    assert_eq!(fixed.clone().with_way(crate::testing::way()).fixed_port(), None, "with_way");
    let mut field = fixed.clone();
    field.proxy_of = again;
    assert_eq!(field.fixed_port(), None, "the field proxy_of");
    let mut dial = fixed.clone();
    dial.way = crate::testing::way();
    assert_eq!(dial.fixed_port(), None, "the field way");
    assert_eq!(proven_egress(&field, &at(443), Some(digest.clone())), None);
    assert_eq!(fixed.fixed_port(), Some(443), "the word of the context itself holds");
    // The order reads no data path where the word does not hold: the same
    // rule for the promotion and for the first host.
    let all = [true, true];
    let paths: &[(&str, &[f64])] = &[("mw.relay.test", &[60.0]), ("near.relay.test", &[20.0])];
    let kept = rank_of(&[], paths, PROXIED, HOUR);
    assert_eq!(adapted(&two(), &all, Some(&kept), PROXIED, None, NOW), None, "no word");
    assert_eq!(adapted(&two(), &all, Some(&kept), PROXIED, Some(8443), NOW), None, "relays on another port");
    let veto: &[(&str, &[f64])] = &[("mw.relay.test", &[20.0]), ("near.relay.test", &[60.0])];
    let opens: &[(&str, &[f64])] = &[("mw.relay.test", &[600.0, 610.0]), ("near.relay.test", &[100.0, 110.0])];
    let kept = rank_of(opens, veto, PROXIED, HOUR);
    assert_eq!(adapted(&two(), &all, Some(&kept), PROXIED, None, NOW), Some((1, Adapted::Opens)), "no veto either");
    let held = {
        let mut kept = rank_of(&[], paths, PROXIED, HOUR);
        kept.paths.values_mut().flatten().for_each(|s| s.held = true);
        kept
    };
    assert_eq!(adapted(&two(), &all, Some(&held), PROXIED, Some(443), NOW), None, "held samples");
}
