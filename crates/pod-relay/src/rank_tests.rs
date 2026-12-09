use super::*;

fn opened(ms: f64) -> Probe {
    Probe { open_ms: Some(ms), ping_ms: Some(ms / 4.0), why: None, ..Probe::default() }
}

fn failed(why: &str) -> Probe {
    Probe { open_ms: None, ping_ms: None, why: Some(why.into()), ..Probe::default() }
}

fn names(hosts: &[Figures]) -> Vec<&str> {
    hosts.iter().map(|h| h.host.as_str()).collect()
}

#[test]
fn the_figures_are_the_nearest_rank_of_the_probes_that_opened() {
    let f = figures("a", &[opened(300.0), opened(100.0), failed("refused"), opened(200.0)]);
    assert_eq!((f.tries, f.opened), (4, 3));
    assert_eq!((f.open_p50_ms, f.open_p95_ms, f.ping_p50_ms), (Some(200.0), Some(300.0), Some(50.0)));
    assert_eq!(f.why.as_deref(), Some("refused"));
    assert_eq!(f.failed_share(), 0.25);
    let none = figures("b", &[]);
    assert_eq!((none.open_p50_ms, none.failed_share()), (None, 1.0));
    assert_eq!(nearest(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0], 95.0), Some(10.0));
}

/// A host that is slow once in three is ranked by its median, not by its
/// last probe: a rank by the last probe would put it last.
#[test]
fn a_host_slow_once_in_three_keeps_its_place_by_its_median() {
    let steady = figures("steady", &[opened(400.0), opened(410.0), opened(405.0)]);
    let once = figures("once", &[opened(150.0), opened(160.0), opened(900.0)]);
    assert_eq!(names(&order(vec![steady, once])), ["once", "steady"]);
}

#[test]
fn fewer_failures_come_first_then_the_median_then_the_p95() {
    let fast_but_failing = figures("flaky", &[opened(100.0), failed("cut")]);
    let slow = figures("slow", &[opened(600.0), opened(620.0)]);
    let fast = figures("fast", &[opened(200.0), opened(210.0)]);
    let dead = figures("dead", &[failed("no answer"), failed("no answer")]);
    let ranked = order(vec![dead, fast_but_failing, slow, fast]);
    assert_eq!(names(&ranked), ["fast", "slow", "flaky", "dead"]);
    // Same median within the tie, a p95 far apart: the lower p95 first.
    let wide = figures("wide", &[opened(300.0), opened(310.0), opened(900.0)]);
    let tight = figures("tight", &[opened(305.0), opened(310.0), opened(320.0)]);
    assert_eq!(names(&order(vec![wide, tight])), ["tight", "wide"]);
}

/// Within 50 ms, or 10 % of the larger, two hosts keep the order that they
/// came in, so that the noise of one run moves nothing.
#[test]
fn a_tie_keeps_the_order_given() {
    let a = figures("a", &[opened(187.0)]);
    let b = figures("b", &[opened(138.0)]);
    assert_eq!(names(&order(vec![a.clone(), b.clone()])), ["a", "b"]);
    assert_eq!(names(&order(vec![b, a])), ["b", "a"]);
    let c = figures("c", &[opened(1000.0)]);
    let d = figures("d", &[opened(920.0)]);
    assert_eq!(names(&order(vec![c, d])), ["c", "d"], "80 ms is less than 10 % of 1000 ms");
}

#[test]
fn the_egress_keeps_no_name_of_the_proxy() {
    assert_eq!(egress(None), DIRECT);
    let e = egress(Some(("Proxy.Example", 3128)));
    assert_eq!(e.len(), 16);
    assert!(e.chars().all(|c| c.is_ascii_hexdigit()), "{e}");
    assert!(!e.contains("proxy"));
    assert_eq!(e, egress(Some(("proxy.example", 3128))), "the case of a name changes nothing");
    assert_ne!(e, egress(Some(("proxy.example", 8080))));
}

#[test]
fn the_figures_of_a_target_hold_for_hours_for_its_egress() {
    let now = 1_800_000_000_000;
    let entry = Entry { made_ms: now - 3_600_000, ..Entry::default() };
    let rank = Rank {
        schema: SCHEMA,
        egress: DIRECT.into(),
        by_target: [("t:22".to_string(), entry.clone())].into(),
        ..Rank::default()
    };
    assert!(rank.holds("t:22", now, DIRECT));
    assert!(!rank.holds("u:22", now, DIRECT), "another target");
    assert!(!rank.holds("t:22", now, "0123456789abcdef"), "another egress");
    assert!(!rank.holds("t:22", now + HOLDS.as_millis() as i64, DIRECT), "past the TTL");
    assert!(HOLDS < Duration::from_secs(24 * 3600), "hours, not a day");
    let future = Rank { by_target: [("t:22".to_string(), Entry { made_ms: now + 1, ..entry })].into(), ..rank.clone() };
    assert!(!future.holds("t:22", now, DIRECT), "from the future");
    assert!(!Rank { schema: SCHEMA - 1, ..rank }.holds("t:22", now, DIRECT), "another form");
}

/// A session with no figures for its target reads the newest ones that hold,
/// and the answer says so.
#[test]
fn a_session_with_an_unknown_target_falls_back_to_the_last_rank_and_says_so() {
    let now = 1_800_000_000_000;
    let made = |ago: i64, host: &str| Entry {
        made_ms: now - ago,
        hosts: vec![figures(host, &[opened(1.0)])],
        ..Entry::default()
    };
    let mut rank = Rank { schema: SCHEMA, egress: DIRECT.into(), ..Rank::default() };
    rank.put("old:22", made(3_000_000, "old"), now);
    rank.put("new:22", made(60_000, "new"), now);
    let (which, entry) = rank.for_target("new:22", now, DIRECT).unwrap();
    assert_eq!((which, entry.hosts[0].host.as_str()), (Order::Own, "new"));
    let (which, entry) = rank.for_target("unknown:22", now, DIRECT).unwrap();
    assert_eq!((which, entry.hosts[0].host.as_str()), (Order::Other, "new"), "the last rank");
    assert!(Order::Other.word().contains("no rank of this target"));
    assert!(rank.for_target("unknown:22", now, "0123456789abcdef").is_none(), "another egress");
    assert!(rank.for_target("unknown:22", now + HOLDS.as_millis() as i64, DIRECT).is_none(), "all past the TTL");
}

#[test]
fn the_file_is_private_and_reads_back() {
    let dir = std::env::temp_dir().join(format!("podssh-rank-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dirs = vec![dir.clone()];
    let entry = Entry {
        made_ms: 1,
        rounds: 3,
        named: false,
        hosts: order(vec![figures("b", &[opened(500.0)]), figures("a", &[opened(100.0)])]),
        source: BACKGROUND.into(),
        partial: true,
    };
    let rank = Rank {
        schema: SCHEMA,
        egress: DIRECT.into(),
        by_target: [("github.com:22".to_string(), entry)].into(),
        samples: Default::default(),
        background_ms: 1,
    };
    // The mode of the file is checked on Unix alone.
    #[cfg_attr(not(unix), allow(unused_variables))]
    let path = save_in(&dirs, &rank).unwrap();
    assert_eq!(load_from(&dirs), Some(rank.clone()));
    assert_eq!(rank.by_target["github.com:22"].first().map(|h| h.host.as_str()), Some("a"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "{path:?}");
    }
    cache::remove_named_from(&dirs, FILE);
    assert_eq!(load_from(&dirs), None);
    let _ = std::fs::remove_dir_all(&dir);
}

/// An entry of before podssh T-608 names no source: a rank of `relay rank`, whole.
#[test]
fn an_entry_of_before_the_background_rank_reads_as_one_of_relay_rank() {
    let old: Rank =
        serde_json::from_str(r#"{"schema":3,"egress":"direct","by_target":{"t:22":{"made_ms":5}}}"#).unwrap();
    let e = &old.by_target["t:22"];
    assert!(!e.background() && !e.partial && old.background_ms == 0, "{old:?}");
    assert!(old.holds("t:22", 6, DIRECT));
}

/// A file of the form 2 keeps one rank at its top: it is refused, and it
/// reads, so that its samples stay.
#[test]
fn a_file_of_the_form_2_is_refused() {
    let old: Rank =
        serde_json::from_str(r#"{"schema":2,"made_ms":5,"egress":"direct","target":"t:22","hosts":[]}"#).unwrap();
    assert!(old.by_target.is_empty() && !old.is_for(DIRECT));
    assert!(!old.holds("t:22", 6, DIRECT));
}

fn with_total(ms: f64, total: f64) -> Probe {
    Probe { total_ms: Some(total), ..opened(ms) }
}

/// Host A is first by the client leg and B is first by the total: the target
/// leg of A is long.
#[test]
fn the_client_leg_and_the_target_leg_disagree_in_order() {
    let a = figures("a", &[with_total(100.0, 900.0)]);
    let b = figures("b", &[with_total(400.0, 600.0)]);
    assert_eq!(a.target_leg_ms(), Some(800.0));
    assert_eq!(b.target_leg_ms(), Some(200.0));
    let by_client = |x: &Figures, y: &Figures| before_by(x, y, Basis::Client);
    assert!(by_client(&a, &b) && !by_client(&b, &a), "A is first by the client leg");
    assert!(before_by(&b, &a, Basis::Total), "B is first by the total");
    assert_eq!(basis(&[a.clone(), b.clone()]), Basis::Total);
    assert_eq!(names(&order(vec![a, b])), ["b", "a"]);
}

/// A host with no total leaves the order to the client leg.
#[test]
fn a_probe_with_no_total_leaves_the_target_leg_unknown() {
    let a = figures("a", &[opened(100.0)]);
    assert_eq!((a.total_p50_ms, a.target_leg_ms()), (None, None));
    let b = figures("b", &[with_total(400.0, 600.0)]);
    assert_eq!(basis(&[a.clone(), b.clone()]), Basis::Client);
    assert_eq!(names(&order(vec![b, a])), ["a", "b"]);
    let total_only = Figures { open_p50_ms: None, total_p50_ms: Some(5.0), ..Figures::default() };
    assert_eq!(total_only.target_leg_ms(), None);
    assert_eq!(Basis::Total.word(), "total");
}

#[test]
fn the_total_is_kept_in_the_file_and_left_out_when_none() {
    let with = serde_json::to_string(&figures("a", &[with_total(100.0, 300.0)])).unwrap();
    assert!(with.contains("\"total_p50_ms\":300.0"), "{with}");
    let without = serde_json::to_string(&figures("a", &[opened(100.0)])).unwrap();
    assert!(!without.contains("total_p50_ms"), "{without}");
}
