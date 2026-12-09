use super::*;
use crate::rank::{DIRECT, Entry, Figures, HOLDS, MOST_TARGETS, ON_DEMAND, SCHEMA};

const NOW: i64 = 1_800_000_000_000;

/// The default host and nine hosts of its pool, one named twice.
fn pool() -> Vec<String> {
    let all = ["tcp", "a", "b", "A", "c", "d", "e", "f", "g", "h"];
    all.iter().map(|h| format!("{h}.relay.test")).collect()
}

fn opened(ms: f64) -> Probe {
    Probe { open_ms: Some(ms), ping_ms: Some(ms / 4.0), why: None, ..Probe::default() }
}

fn run() -> Run<'static> {
    Run { egress: DIRECT, target: "github.com:22", now_ms: NOW }
}

const TARGET: &str = "github.com:22";

fn entry(rank: &Rank) -> &Entry {
    &rank.by_target[TARGET]
}

fn hosts_of(rank: &Rank) -> Vec<&str> {
    entry(rank).hosts.iter().map(|f| f.host.as_str()).collect()
}

/// `rank` with its entry of `TARGET` changed by `f`.
fn edited(mut rank: Rank, f: impl FnOnce(&mut Entry)) -> Rank {
    f(rank.by_target.get_mut(TARGET).unwrap());
    rank
}

#[test]
fn with_no_rank_the_plan_is_the_first_eight_hosts_each_once() {
    let plan = plan(None, &pool(), DIRECT, TARGET, NOW).expect("a run is due");
    assert_eq!(plan.len(), MOST);
    assert_eq!(&plan[..4], ["tcp.relay.test", "a.relay.test", "b.relay.test", "c.relay.test"]);
    assert_eq!(plan.last().map(String::as_str), Some("g.relay.test"));
}

/// Once a day: a rank that holds for this egress blocks a run, whoever made
/// it; one of another egress, or a day old, does not.
#[test]
fn a_rank_that_holds_blocks_a_run_and_another_egress_or_a_day_does_not() {
    let made = with_probe(None, &run(), "tcp.relay.test", opened(100.0), false);
    assert!(plan(Some(&made), &pool(), DIRECT, TARGET, NOW + 1).is_none(), "a whole background rank");
    let on_demand = edited(made.clone(), |e| e.source = ON_DEMAND.into());
    assert!(plan(Some(&on_demand), &pool(), DIRECT, TARGET, NOW + 1).is_none(), "a rank of relay rank");
    let before = edited(made.clone(), |e| (e.source, e.partial) = (String::new(), true));
    assert!(plan(Some(&before), &pool(), DIRECT, TARGET, NOW + 1).is_none(), "a rank of before T-608");
    let named = edited(made.clone(), |e| (e.named, e.partial) = (true, true));
    assert!(plan(Some(&named), &pool(), DIRECT, TARGET, NOW + 1).is_none(), "a rank of hosts that the user named");
    assert_eq!(plan(Some(&made), &pool(), "0123456789abcdef", TARGET, NOW + 1).map(|p| p.len()), Some(MOST));
    let late = NOW + HOLDS.as_millis() as i64;
    assert_eq!(plan(Some(&made), &pool(), DIRECT, TARGET, late).map(|p| p.len()), Some(MOST), "after the TTL");
    assert_eq!(
        plan(Some(&made), &pool(), DIRECT, "other.test:22", NOW + 1).map(|p| p.len()),
        Some(MOST),
        "another target"
    );
}

/// A session that ended early keeps what it measured; the next one of the
/// day goes on with the hosts that the rank lacks, never one twice, and
/// never past eight in all.
#[test]
fn a_partial_rank_goes_on_with_the_hosts_that_it_lacks() {
    let mut made = with_probe(None, &run(), "tcp.relay.test", opened(300.0), true);
    made = with_probe(Some(made), &run(), "a.relay.test", opened(100.0), true);
    let e = entry(&made);
    assert!(e.partial && e.background() && e.made_ms == NOW && made.background_ms == NOW);
    assert_eq!(hosts_of(&made), ["a.relay.test:443", "tcp.relay.test:443"], "in order");
    let later = NOW + 3_600_000;
    let left = plan(Some(&made), &pool(), DIRECT, TARGET, later).expect("it goes on");
    assert_eq!(left.len(), MOST - 2);
    assert_eq!(&left[..2], ["b.relay.test", "c.relay.test"]);
    // A host of the pool that the rank has under another case, or with
    // its port, is not probed again.
    assert!(!left.iter().any(|h| h.eq_ignore_ascii_case("a.relay.test")), "{left:?}");
    let next = Run { now_ms: later, ..run() };
    let went_on = with_probe(Some(made.clone()), &next, "b.relay.test", opened(200.0), false);
    assert_eq!(entry(&went_on).made_ms, NOW, "the TTL runs from its first probe");
    assert!(!entry(&went_on).partial);
    assert_eq!(hosts_of(&went_on), ["a.relay.test:443", "b.relay.test:443", "tcp.relay.test:443"]);
    assert!(plan(Some(&went_on), &pool(), DIRECT, TARGET, later).is_none(), "whole: no run until the TTL ends");
    // A pool that grew finds no room past eight.
    let full = edited(made, |e| e.hosts = vec![Figures { host: "x:443".into(), ..Figures::default() }; MOST]);
    assert_eq!(plan(Some(&full), &pool(), DIRECT, TARGET, later), Some(Vec::new()));
}

/// A new rank keeps the samples of the races that the file held.
#[test]
fn a_new_rank_keeps_the_samples_of_the_file() {
    let mut old = Rank { schema: SCHEMA, ..Rank::default() };
    crate::rank_list::add(&mut old.samples, &[("a.relay.test".into(), 150.0)], &|_: &str| DIRECT.to_string(), NOW);
    let made = with_probe(Some(old.clone()), &run(), "tcp.relay.test", opened(100.0), true);
    assert_eq!(made.samples, old.samples);
    assert_eq!((made.egress.as_str(), entry(&made).rounds), (DIRECT, 1));
}

#[test]
fn the_variable_asks_above_the_file_and_nothing_asks_by_default() {
    assert_eq!(asked_from(None, false), None, "never by default");
    assert_eq!(asked_from(None, true), Some("RelayRank auto"));
    assert_eq!(asked_from(Some(" Auto "), false), Some("PODSSH_RELAY_RANK=auto"));
    assert_eq!(asked_from(Some("yes"), true), None, "the variable wins");
    assert_eq!(asked_from(Some("no"), true), None);
    assert_eq!(asked_from(Some(""), true), Some("RelayRank auto"), "an empty variable is none");
}

#[test]
fn the_pace_of_the_tests_is_two_numbers() {
    let ms = Duration::from_millis;
    assert_eq!(pace_of("400,1200"), Some(Pace { delay: ms(400), gap: ms(1200) }));
    assert_eq!(pace_of(" 0 , 5 "), Some(Pace { delay: ms(0), gap: ms(5) }));
    for bad in ["", "400", "a,b", "400;1200", "-1,2"] {
        assert_eq!(pace_of(bad), None, "{bad}");
    }
    assert_eq!((DELAY, GAP, MOST), (Duration::from_secs(60), Duration::from_secs(10), 8), "Q89's bounds");
}

/// A probe never runs beside a race: one that waits for its turn while a
/// race runs, and one in flight when a race starts, is dropped.
#[tokio::test(start_paused = true)]
async fn a_race_drops_a_probe_in_flight_and_holds_the_next() {
    let probe = async {
        tokio::time::sleep(Duration::from_secs(5)).await;
        "measured"
    };
    let races = std::sync::Arc::new(Races::default());
    let theirs = races.clone();
    let racer = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let race = racing(&theirs);
        tokio::time::sleep(Duration::from_secs(2)).await;
        drop(race);
    });
    let started = tokio::time::Instant::now();
    assert_eq!(races.unless_a_race(probe).await, None, "dropped as the race started");
    assert_eq!(started.elapsed(), Duration::from_secs(1));
    assert_eq!(races.unless_a_race(async { "measured" }).await, None, "none while it runs");
    races.calm().await;
    assert!(!races.a_race_runs());
    assert!(started.elapsed() >= Duration::from_secs(3), "{:?}", started.elapsed());
    assert_eq!(races.unless_a_race(async { "measured" }).await, Some("measured"));
    racer.await.unwrap();
}

/// One round with `client` and `target` legs, in ms.
fn round(client: f64, target: f64) -> rank::Round {
    rank::Round { pre_ms: client / 2.0, up_ms: client / 2.0, first_ms: client + target }
}

/// The round of the legs goes to the first host in order that has none, each
/// host once, and each host that opened has its legs after its turn.
#[test]
fn each_host_that_opened_gets_one_round_of_the_legs_and_the_order_follows_the_legs() {
    let mut rank = with_probe(None, &run(), "a.relay.test", opened(100.0), true);
    rank = with_probe(Some(rank), &run(), "b.relay.test", opened(400.0), false);
    let mut tried: Vec<String> = Vec::new();
    assert_eq!(legs_due(&rank, TARGET, &tried), Some("a.relay.test:443"));
    rank = with_round(rank, TARGET, "a.relay.test", round(100.0, 800.0));
    tried.push("a.relay.test:443".into());
    assert_eq!(legs_due(&rank, TARGET, &tried), Some("b.relay.test:443"));
    assert_eq!(entry(&rank).basis(), rank::Basis::Client, "b has no legs yet");
    rank = with_round(rank, TARGET, "b.relay.test:443", round(400.0, 200.0));
    assert_eq!(legs_due(&rank, TARGET, &tried), None);
    assert_eq!(entry(&rank).basis(), rank::Basis::Legs, "one run is enough");
    assert_eq!(hosts_of(&rank), ["b.relay.test:443", "a.relay.test:443"]);
    assert_eq!(entry(&rank).hosts[1].target_leg_ms, Some(800.0));
    let same_rank = with_round(rank.clone(), TARGET, "zz.relay.test", round(1.0, 1.0));
    assert_eq!(same_rank, rank, "a host that the rank lacks changes nothing");
    let other = with_round(rank.clone(), "other.test:22", "a.relay.test", round(1.0, 1.0));
    assert_eq!(other, rank, "a target that it lacks");
}

/// A host whose round failed is not asked twice, and a run asks for
/// `TARGET_PROBES` at most.
#[test]
fn a_failed_round_is_not_repeated_and_a_run_asks_for_no_more_than_the_bound() {
    let rank = with_probe(None, &run(), "a.relay.test", opened(100.0), false);
    assert_eq!(legs_due(&rank, TARGET, &["A.relay.test".to_string()]), None, "tried, whatever the case");
    assert_eq!(TARGET_PROBES, MOST, "each host of a plan that opened: the entry reaches the legs in its run");
    let tried: Vec<String> = (0..TARGET_PROBES).map(|i| format!("x{i}")).collect();
    assert_eq!(legs_due(&rank, TARGET, &tried), None);
}

#[test]
fn a_new_probe_of_a_host_keeps_its_legs() {
    let rank = with_probe(None, &run(), "a.relay.test", opened(100.0), true);
    let rank = with_round(rank, TARGET, "a.relay.test", round(100.0, 800.0));
    let again = with_probe(Some(rank), &run(), "a.relay.test", opened(120.0), false);
    let a = &entry(&again).hosts[0];
    assert_eq!((a.client_leg_ms, a.target_leg_ms, a.open_p50_ms), (Some(100.0), Some(800.0), Some(120.0)));
}

/// Two targets get two orders from one rank: the probes of each go to its
/// own entry.
#[test]
fn two_targets_get_two_orders() {
    let other = Run { target: "gitlab.com:22", ..run() };
    let mut rank = with_probe(None, &run(), "a.relay.test", opened(100.0), true);
    rank = with_probe(Some(rank), &run(), "b.relay.test", opened(400.0), false);
    rank = with_probe(Some(rank), &other, "a.relay.test", opened(700.0), true);
    rank = with_probe(Some(rank), &other, "b.relay.test", opened(200.0), false);
    let names = |t: &str| rank.by_target[t].hosts.iter().map(|f| f.host.clone()).collect::<Vec<_>>();
    assert_eq!(names(TARGET), ["a.relay.test:443", "b.relay.test:443"]);
    assert_eq!(names("gitlab.com:22"), ["b.relay.test:443", "a.relay.test:443"]);
}

/// The bound is `MOST_TARGETS`, and the oldest target goes first.
#[test]
fn the_bound_drops_the_oldest_target() {
    let mut rank: Option<Rank> = None;
    for i in 0..=MOST_TARGETS {
        let target = format!("t{i}.test:22");
        let r = Run { target: &target, now_ms: NOW + i as i64 * 1000, ..run() };
        rank = Some(with_probe(rank, &r, "a.relay.test", opened(100.0), false));
    }
    let rank = rank.unwrap();
    assert_eq!(rank.by_target.len(), MOST_TARGETS);
    assert!(!rank.by_target.contains_key("t0.test:22"), "the oldest went");
    assert!(rank.by_target.contains_key(&format!("t{MOST_TARGETS}.test:22")));
}

/// The figures of a target end after the TTL, and the next run makes new ones
/// with no old legs.
#[test]
fn the_ttl_ends_the_figures_of_a_target() {
    let rank = with_probe(None, &run(), "a.relay.test", opened(100.0), false);
    let rank = with_round(rank, TARGET, "a.relay.test", round(100.0, 800.0));
    let late = Run { now_ms: NOW + HOLDS.as_millis() as i64, ..run() };
    assert!(rank.holds(TARGET, late.now_ms - 1, DIRECT) && !rank.holds(TARGET, late.now_ms, DIRECT));
    let again = with_probe(Some(rank), &late, "a.relay.test", opened(110.0), false);
    assert_eq!(entry(&again).made_ms, late.now_ms);
    assert_eq!(entry(&again).hosts[0].legs_ms(), None);
}

/// A file of the old form holds nothing and keeps its samples.
#[test]
fn a_file_of_the_old_form_is_refused_and_a_new_rank_keeps_its_samples() {
    let mut old = Rank { schema: SCHEMA - 1, ..Rank::default() };
    crate::rank_list::add(&mut old.samples, &[("a.relay.test".into(), 150.0)], &|_: &str| DIRECT.to_string(), NOW);
    assert!(!old.is_for(DIRECT));
    assert!(plan(Some(&old), &pool(), DIRECT, TARGET, NOW).is_some());
    let made = with_probe(Some(old.clone()), &run(), "a.relay.test", opened(100.0), false);
    assert_eq!((made.schema, made.samples), (SCHEMA, old.samples));
}
