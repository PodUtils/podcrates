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

/// A chain of ties (PodUtils/podssh#419): 224 ties 240 and 260, 260 ties
/// 287, but 287 is past the tie of 224. In any order given, 287 stays last;
/// an insertion that stops at the first tie put 224 behind 287.
#[test]
fn a_chain_of_ties_keeps_the_slow_host_last() {
    let hosts = || [224.0, 240.0, 260.0, 287.0].map(|ms| figures(&format!("h{ms}"), &[opened(ms)]));
    let given = hosts();
    for first in 0..4 {
        let mut turned: Vec<Figures> = given.to_vec();
        turned.rotate_left(first);
        let mut back = turned.clone();
        back.reverse();
        for list in [turned, back] {
            let ranked = order(list.clone());
            assert_eq!(names(&ranked)[3], "h287", "from {:?}", names(&list));
        }
    }
    // The run of the fastest keeps the order given.
    let [a, b, c, d] = hosts();
    assert_eq!(names(&order(vec![d, c, b, a])), ["h260", "h240", "h224", "h287"]);
}

/// No host goes before one with the same share of failures whose median is
/// lower by more than the tie, for many lists in many orders.
#[test]
fn no_host_goes_before_one_faster_by_more_than_the_tie() {
    let mut seed: u64 = 0x5eed;
    let mut next = |n: u64| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) % n
    };
    for _ in 0..500 {
        let count = 2 + next(10) as usize;
        let list: Vec<Figures> = (0..count)
            .map(|i| {
                let ms = 100.0 + next(400) as f64;
                let probes = if next(5) == 0 { vec![opened(ms), failed("cut")] } else { vec![opened(ms)] };
                figures(&format!("h{i}"), &probes)
            })
            .collect();
        let ranked = order(list.clone());
        assert_eq!(ranked.len(), list.len());
        for (i, a) in ranked.iter().enumerate() {
            for b in &ranked[i + 1..] {
                assert!(a.failed_share() <= b.failed_share(), "{:?}", names(&ranked));
                if a.failed_share() < b.failed_share() {
                    continue;
                }
                let (a50, b50) = (a.open_p50_ms.unwrap(), b.open_p50_ms.unwrap());
                assert!(b50 >= a50 || same(a50, b50), "{} ({a50}) before {} ({b50})", a.host, b.host);
            }
        }
    }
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
        paths: Default::default(),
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

/// A lazy open of `ms` with one round of the legs: `client` and `target` in ms,
/// the connect and TLS half of the client leg.
fn with_legs(ms: f64, client: f64, target: f64) -> Probe {
    let round = Round { pre_ms: client / 2.0, up_ms: client / 2.0, first_ms: client + target };
    Probe { round: Some(round), ..opened(ms) }
}

/// Host A is first by the client leg and B is first by the two legs: the
/// target leg of A is long.
#[test]
fn the_client_leg_and_the_target_leg_disagree_in_order() {
    let a = figures("a", &[with_legs(100.0, 100.0, 800.0)]);
    let b = figures("b", &[with_legs(400.0, 400.0, 200.0)]);
    assert_eq!((a.client_leg_ms, a.target_leg_ms), (Some(100.0), Some(800.0)));
    assert_eq!((b.client_leg_ms, b.target_leg_ms), (Some(400.0), Some(200.0)));
    let by_client = |x: &Figures, y: &Figures| before_by(x, y, Basis::Client);
    assert!(by_client(&a, &b) && !by_client(&b, &a), "A is first by the client leg");
    assert!(before_by(&b, &a, Basis::Legs), "B is first by the two legs");
    assert_eq!(basis(&[a.clone(), b.clone()]), Basis::Legs);
    assert_eq!(names(&order(vec![a, b])), ["b", "a"]);
}

/// The relay answers the upgrade before its dial of the target ends, so two
/// whole opens are the same; the first byte of the target holds the dial. The
/// target leg is what follows the TLS of each session, round by round.
#[test]
fn the_target_leg_is_the_first_byte_less_the_tls_and_the_lazy_upgrade() {
    let rounds = [
        Round { pre_ms: 120.0, up_ms: 30.0, first_ms: 650.0 },
        Round { pre_ms: 100.0, up_ms: 40.0, first_ms: 600.0 },
        Round { pre_ms: 300.0, up_ms: 30.0, first_ms: 2000.0 },
    ];
    // Client legs 150, 140, 330; target legs 500, 460, 1670.
    assert_eq!(legs(&rounds), Some((150.0, 500.0)));
    let probes: Vec<Probe> = rounds.iter().map(|r| Probe { round: Some(*r), ..opened(150.0) }).collect();
    let f = figures("a", &probes);
    assert_eq!((f.client_leg_ms, f.target_leg_ms, f.legs_ms()), (Some(150.0), Some(500.0), Some(650.0)));
    // A first byte before the upgrade of the lazy session ends gives no
    // target leg below 0.
    assert_eq!(legs(&[Round { pre_ms: 100.0, up_ms: 50.0, first_ms: 120.0 }]), Some((150.0, 0.0)));
    assert_eq!(legs(&[]), None);
    // A round of a probe that failed does not count.
    let lost = Probe { round: Some(Round { pre_ms: 1.0, up_ms: 1.0, first_ms: 9000.0 }), ..failed("refused") };
    assert_eq!(figures("b", &[lost]).target_leg_ms, None);
}

/// A host with no legs leaves the order to the lazy open.
#[test]
fn a_probe_with_no_round_leaves_the_target_leg_unknown() {
    let a = figures("a", &[opened(100.0)]);
    assert_eq!((a.client_leg_ms, a.target_leg_ms, a.legs_ms()), (None, None, None));
    let b = figures("b", &[with_legs(400.0, 400.0, 200.0)]);
    assert_eq!(basis(&[a.clone(), b.clone()]), Basis::Client);
    assert_eq!(names(&order(vec![b, a])), ["a", "b"]);
    let target_only = Figures { target_leg_ms: Some(5.0), ..Figures::default() };
    assert_eq!(target_only.legs_ms(), None);
    assert_eq!(Basis::Legs.word(), "client and target legs");
}

#[test]
fn the_legs_are_kept_in_the_file_and_left_out_when_none() {
    let with = serde_json::to_string(&figures("a", &[with_legs(100.0, 100.0, 300.0)])).unwrap();
    assert!(with.contains("\"client_leg_ms\":100.0") && with.contains("\"target_leg_ms\":300.0"), "{with}");
    let without = serde_json::to_string(&figures("a", &[opened(100.0)])).unwrap();
    assert!(!without.contains("leg_ms"), "{without}");
}

/// Off Unix the data paths of a file are neither read nor written: an
/// ordinary rewrite of a file from Unix keeps the other fields and drops them.
#[cfg(not(unix))]
#[test]
fn off_unix_a_rewrite_drops_the_data_paths() {
    let text = r#"{"schema":3,"egress":"direct","by_target":{},"samples":{"a.relay.test":[{"at_ms":1,"egress":"e","open_ms":2.0}]},"background_ms":7,"paths":{"k@e":[{"at_ms":1,"ms":2.0,"id":3}]}}"#;
    let rank: Rank = serde_json::from_str(text).unwrap();
    assert!(rank.paths.is_empty());
    assert_eq!((rank.background_ms, rank.samples.len()), (7, 1));
    let again = serde_json::to_string(&rank).unwrap();
    assert!(!again.contains("paths"), "{again}");
}
