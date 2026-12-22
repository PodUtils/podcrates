use super::*;
use crate::rank::{DIRECT, Entry, HOLDS, SAMPLE_HOLDS, SCHEMA};

const NOW: i64 = 1_800_000_000_000;

fn host(name: &str, opened: u32, p50: f64) -> Figures {
    Figures {
        host: format!("{name}:443"),
        tries: 3,
        opened,
        open_p50_ms: (opened > 0).then_some(p50),
        open_p95_ms: (opened > 0).then_some(p50),
        ..Figures::default()
    }
}

/// A rank made an hour ago from this host's egress, best first: c, the
/// default host, a; b never opened.
fn kept() -> Rank {
    let entry = Entry {
        made_ms: NOW - 3_600_000,
        hosts: vec![
            host("c.relay.test", 3, 100.0),
            host("d.relay.test", 3, 200.0),
            host("a.relay.test", 3, 300.0),
            host("b.relay.test", 0, 0.0),
        ],
        ..Entry::default()
    };
    Rank { schema: SCHEMA, egress: DIRECT.into(), by_target: [(T.to_string(), entry)].into(), ..Rank::default() }
}

/// The target of the sessions of the tests.
const T: &str = "github.com:22";

/// The egress of a host with no proxy, whatever this host's own is.
fn direct(_: &str) -> String {
    DIRECT.to_string()
}

fn pool() -> Vec<String> {
    ["a.relay.test", "b.relay.test", "c.relay.test", "e.relay.test"].iter().map(|s| s.to_string()).collect()
}

#[test]
fn a_rank_that_holds_orders_the_pool_and_the_rest_keep_their_order() {
    let ordered = alternates(pool(), Some(&kept()), T, DIRECT, NOW);
    assert_eq!(ordered, ["c.relay.test", "a.relay.test", "b.relay.test", "e.relay.test"]);
}

#[test]
fn a_rank_of_another_egress_an_old_one_or_none_gives_the_pools_order() {
    assert_eq!(alternates(pool(), Some(&kept()), T, "0123456789abcdef", NOW), pool(), "another egress");
    let late = NOW + HOLDS.as_millis() as i64;
    assert_eq!(alternates(pool(), Some(&kept()), T, DIRECT, late), pool(), "past HOLDS after it was made");
    assert_eq!(alternates(pool(), None, T, DIRECT, NOW), pool(), "no rank");
    let mut named = kept();
    named.by_target.get_mut(T).unwrap().named = true;
    assert_eq!(alternates(pool(), Some(&named), T, DIRECT, NOW), pool(), "a rank of hosts that the user named");
}

#[test]
fn the_samples_order_a_pool_where_no_rank_holds() {
    let mut old = kept();
    old.by_target.get_mut(T).unwrap().made_ms = NOW - 2 * SAMPLE_HOLDS.as_millis() as i64;
    add(&mut old.samples, &[("e.relay.test".into(), 150.0), ("a.relay.test".into(), 900.0)], &direct, NOW - 60_000);
    // A sample of another egress, or older than a day, counts for nothing.
    old.samples.entry("b.relay.test".into()).or_default().push(Sample {
        at_ms: NOW,
        egress: "elsewhere".into(),
        open_ms: 10.0,
    });
    old.samples.entry("c.relay.test".into()).or_default().push(Sample {
        at_ms: NOW - 2 * SAMPLE_HOLDS.as_millis() as i64,
        egress: DIRECT.into(),
        open_ms: 10.0,
    });
    let ordered = alternates(pool(), Some(&old), T, DIRECT, NOW);
    assert_eq!(ordered, ["e.relay.test", "a.relay.test", "b.relay.test", "c.relay.test"]);
}

#[test]
fn the_default_host_takes_its_place_in_the_rank_and_a_named_list_keeps_its_order() {
    let relay = |h: &str| Relay { host: h.into(), port: 443 };
    let list =
        RelayList { hosts: vec![relay("d.relay.test"), relay("a.relay.test"), relay("c.relay.test")], explicit: false };
    let names = |hosts: Vec<Relay>| hosts.into_iter().map(|r| r.host).collect::<Vec<_>>();
    assert_eq!(names(placed(&list, Some(&kept()), T, DIRECT, NOW).0), ["c.relay.test", "d.relay.test", "a.relay.test"]);
    assert_eq!(
        names(placed(&list, Some(&kept()), T, "elsewhere", NOW).0),
        ["d.relay.test", "a.relay.test", "c.relay.test"]
    );
    let named = RelayList { explicit: true, ..list.clone() };
    assert_eq!(
        names(placed(&named, Some(&kept()), T, DIRECT, NOW).0),
        ["d.relay.test", "a.relay.test", "c.relay.test"]
    );
}

/// The record of failures moves hosts within the list that the rank gave:
/// the rank's first host, failed 30 s ago, is tried last.
#[test]
fn a_host_that_failed_lately_goes_last_over_its_rank() {
    let relay = |h: &str| Relay { host: h.into(), port: 443 };
    let list =
        RelayList { hosts: vec![relay("d.relay.test"), relay("a.relay.test"), relay("c.relay.test")], explicit: false };
    let ranked = placed(&list, Some(&kept()), T, DIRECT, NOW).0;
    let mut records = crate::failures::Records::default();
    records.hosts.insert(
        "c.relay.test".into(),
        crate::failures::Record { at_ms: NOW - 30_000, reason: "no answer".into(), ..Default::default() },
    );
    let (order, _) = crate::failures::order(crate::failures::WEBSOCKET, &ranked, &records, NOW);
    let names: Vec<&str> = order.iter().map(|&i| ranked[i].host.as_str()).collect();
    assert_eq!(names, ["d.relay.test", "a.relay.test", "c.relay.test"]);
}

#[test]
fn each_host_keeps_its_last_samples() {
    let mut samples = BTreeMap::new();
    for i in 0..12 {
        add(&mut samples, &[("a.relay.test".into(), f64::from(i))], &direct, NOW + i64::from(i));
    }
    let kept = &samples["a.relay.test"];
    assert_eq!(kept.len(), SAMPLES);
    assert_eq!(kept.first().map(|s| s.open_ms), Some(4.0));
    assert_eq!(kept.last().map(|s| (s.open_ms, s.at_ms)), Some((11.0, NOW + 11)));
}

#[test]
fn the_switch_turns_the_order_off() {
    // The file's word, where no variable is given, which would win over it.
    let off = Settings { rank_by_file: false, ..Settings::default() };
    assert!(!enabled(&off));
    let on = Settings { rank_by_file: true, ..Settings::default() };
    assert!(enabled(&on));
}

/// The variable wins over the settings file, as the manual says; an empty
/// one is none (podssh T-608).
#[test]
fn the_variable_is_above_the_settings_file() {
    assert!(!enabled_from(Some("no"), true));
    assert!(!enabled_from(Some(" OFF "), true));
    assert!(enabled_from(Some("yes"), false), "the variable wins");
    assert!(enabled_from(Some("auto"), false), "auto is on");
    assert!(!enabled_from(Some(""), false), "an empty variable is none");
    assert!(enabled_from(None, true) && !enabled_from(None, false));
}

/// A target with no rank reads the order of the last rank and the answer
/// says so; its own rank, when it holds, wins.
#[test]
fn a_session_to_another_target_takes_the_order_of_the_last_rank_and_says_so() {
    let relay = |h: &str| Relay { host: h.into(), port: 443 };
    let list =
        RelayList { hosts: vec![relay("d.relay.test"), relay("a.relay.test"), relay("c.relay.test")], explicit: false };
    let names = |hosts: Vec<Relay>| hosts.into_iter().map(|r| r.host).collect::<Vec<_>>();
    let (own, which) = placed(&list, Some(&kept()), T, DIRECT, NOW);
    assert_eq!(
        (names(own), which),
        (["c.relay.test", "d.relay.test", "a.relay.test"].map(String::from).to_vec(), Some(Order::Own))
    );
    let (other, which) = placed(&list, Some(&kept()), "gitlab.com:22", DIRECT, NOW);
    assert_eq!(
        (names(other), which),
        (["c.relay.test", "d.relay.test", "a.relay.test"].map(String::from).to_vec(), Some(Order::Other))
    );
    let mut two = kept();
    let mut entry = two.by_target[T].clone();
    entry.made_ms = NOW - 60_000;
    entry.hosts = vec![host("a.relay.test", 3, 50.0), host("c.relay.test", 3, 90.0)];
    two.by_target.insert("gitlab.com:22".into(), entry);
    let (second, which) = placed(&list, Some(&two), "gitlab.com:22", DIRECT, NOW);
    assert_eq!((names(second)[0].as_str(), which), ("a.relay.test", Some(Order::Own)), "two targets, two orders");
    let (first, _) = placed(&list, Some(&two), T, DIRECT, NOW);
    assert_eq!(names(first)[0], "c.relay.test");
    assert_eq!(placed(&list, None, T, DIRECT, NOW).1, None, "no rank: the list as it is");
}

/// `Settings::adaptive_order`: a healthy host whose recent opens are 1.5
/// times and 100 ms faster than those of the first host goes first, the
/// fastest of them; too few, too old or other-egress samples, a margin that
/// is too small, or a host that failed lately keep the order.
#[test]
fn a_much_faster_healthy_host_goes_before_a_slow_first_host() {
    let relay = |h: &str| Relay { host: h.into(), port: 443 };
    let hosts = [relay("mw.relay.test"), relay("near.relay.test"), relay("other.relay.test")];
    let sample =
        |open_ms: f64, ago_ms: i64, egress: &str| Sample { at_ms: NOW - ago_ms, egress: egress.into(), open_ms };
    let rank = |mw: Vec<Sample>, near: Vec<Sample>, other: Vec<Sample>| Rank {
        samples: [
            ("mw.relay.test".to_string(), mw),
            ("near.relay.test".into(), near),
            ("other.relay.test".into(), other),
        ]
        .into(),
        ..Rank::default()
    };
    let slow = || vec![sample(698.0, 60_000, DIRECT), sample(610.0, 120_000, DIRECT), sample(382.0, 180_000, DIRECT)];
    let near = || vec![sample(317.0, 600_000, DIRECT), sample(301.0, 900_000, DIRECT)];
    let all = [true, true, true];
    let kept = rank(slow(), near(), vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&kept), DIRECT, NOW), Some(1), "610 against 317: 1.9 times and 293 ms");
    // The fastest healthy host of them.
    let faster = rank(slow(), near(), vec![sample(200.0, 1000, DIRECT), sample(210.0, 2000, DIRECT)]);
    assert_eq!(adapted_first(&hosts, &all, Some(&faster), DIRECT, NOW), Some(2));
    assert_eq!(adapted_first(&hosts, &[true, true, false], Some(&faster), DIRECT, NOW), Some(1), "a host that failed");
    // Each case that keeps the order.
    let close = rank(vec![sample(400.0, 1000, DIRECT), sample(380.0, 2000, DIRECT)], near(), vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&close), DIRECT, NOW), None, "1.2 times: not enough");
    let one = rank(slow(), vec![sample(100.0, 1000, DIRECT)], vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&one), DIRECT, NOW), Some(1), "one fast open of the near host");
    let single_first = rank(vec![sample(698.0, 1000, DIRECT)], near(), vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&single_first), DIRECT, NOW), None, "one sample of the first host");
    let old = ADAPT_HOLDS.as_millis() as i64;
    let stale = rank(slow(), vec![sample(100.0, old, DIRECT), sample(110.0, old + 1, DIRECT)], vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&stale), DIRECT, NOW), None, "samples older than ADAPT_HOLDS");
    let proxied =
        rank(slow(), vec![sample(100.0, 1000, "0123456789abcdef"), sample(110.0, 2000, "0123456789abcdef")], vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&proxied), DIRECT, NOW), None, "samples of another egress");
    let fast_mw = rank(vec![sample(120.0, 1000, DIRECT), sample(130.0, 2000, DIRECT)], near(), vec![]);
    assert_eq!(adapted_first(&hosts, &all, Some(&fast_mw), DIRECT, NOW), None, "the first host is the fast one");
    assert_eq!(adapted_first(&hosts, &all, None, DIRECT, NOW), None, "no samples at all");
    // The median of an even count is the mean of the middle pair: 550
    // against 500 meets neither threshold.
    let pair = rank(
        vec![sample(100.0, 1000, DIRECT), sample(1000.0, 2000, DIRECT)],
        vec![sample(500.0, 1000, DIRECT), sample(500.0, 2000, DIRECT)],
        vec![],
    );
    assert_eq!(adapted_first(&hosts, &all, Some(&pair), DIRECT, NOW), None, "550 against 500");
    let future = rank(slow(), vec![sample(100.0, -60_000, DIRECT), sample(110.0, i64::MIN / 2, DIRECT)], vec![]);
    assert_eq!(
        adapted_first(&hosts, &all, Some(&future), DIRECT, NOW),
        None,
        "samples from the future or of a bad clock"
    );
}

/// `adapt`, the order of a run: it moves the much faster host first only
/// with `adaptive_order` on, the rank on, a list that the user did not
/// name, a host that did not fail lately, and a host that goes out through
/// the egress of the first host now.
#[test]
fn the_order_of_a_run_adapts_only_where_it_may() {
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-relay-adapt").unwrap();
    let cache = crate::cache::Cache::in_dirs(vec![dir.clone()]);
    let now = crate::pool::now_ms();
    let sample = |open_ms: f64| Sample { at_ms: now - 60_000, egress: DIRECT.into(), open_ms };
    let rank = Rank {
        samples: [
            ("mw.relay.test".to_string(), vec![sample(600.0), sample(700.0)]),
            ("near.relay.test".into(), vec![sample(300.0), sample(310.0)]),
        ]
        .into(),
        ..Rank::default()
    };
    crate::rank::save(&cache, &rank).unwrap();
    let relay = |h: &str| Relay { host: h.into(), port: 443 };
    let listed = vec![relay("mw.relay.test"), relay("near.relay.test")];
    let list = |explicit: bool| RelayList { hosts: listed.clone(), explicit };
    let context =
        |settings: Settings| crate::context::Context::new(crate::testing::way(), cache.clone()).with_settings(settings);
    let on = Settings { adaptive_order: true, ..Settings::default() };
    let run = |ctx: &crate::context::Context, explicit: bool, records: &crate::failures::Records| {
        let mut order = vec![0, 1];
        let mut notes = Vec::new();
        adapt(ctx, &list(explicit), &listed, &mut order, records, &mut |n: &str| notes.push(n.to_string()));
        (order, notes)
    };
    let clean = crate::failures::Records::default();
    let (order, notes) = run(&context(on.clone()), false, &clean);
    assert_eq!(order, [1, 0], "650 against 305 ms");
    assert!(notes[0].contains("trying near.relay.test first"), "{notes:?}");
    assert_eq!(run(&context(Settings::default()), false, &clean).0, [0, 1], "adaptive_order off");
    assert_eq!(run(&context(on.clone()), true, &clean).0, [0, 1], "a list that the user named");
    let off = Settings { rank: Some("off".into()), ..on.clone() };
    assert_eq!(run(&context(off), false, &clean).0, [0, 1], "the rank off");
    let mut failed = crate::failures::Records::default();
    failed.update(crate::failures::WEBSOCKET, &[("near.relay.test".into(), "refused".into())], None, now);
    assert_eq!(run(&context(on.clone()), false, &failed).0, [0, 1], "the fast host failed lately");
    // The fast host goes through a proxy now; its samples are of the direct way.
    let proxied: crate::context::ProxyOf = std::sync::Arc::new(|host: &str| {
        (host == "near.relay.test").then(|| pod_proxy::Proxy::parse("http://192.0.2.8:3128").unwrap())
    });
    assert_eq!(run(&context(on).with_proxy_of(proxied), false, &clean).0, [0, 1], "another egress now");
    let _ = std::fs::remove_dir_all(dir);
}
