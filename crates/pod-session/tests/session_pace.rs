//! The window that follows the path (`pod_session::pace`), over simulated
//! paths: what one stream carries, and how long a small message behind a bulk
//! copy takes, with the fixed window of 768 KiB, the fixed one of 6 MiB, and
//! the rule. Each number is of the simulation (`pace_path`), so it is the same
//! on each host; the bounds leave a margin for a change of the rule.
//!
//! `cargo test -p pod-session --test session_pace -- --nocapture` prints the
//! table.

mod pace_path;

use pace_path::{MS, Path, Pongs, Rule, SECOND, Seen, Stream, carry};
use pod_session::pace::Pace;
use pod_session::replay::{PAIR_WINDOW, PAIR_WINDOW_MAX};

fn paced() -> Rule {
    Rule::Paced(Box::new(Pace::new(PAIR_WINDOW_MAX)))
}

/// One stream of `rule` over `path`.
fn alone(path: &Path, rule: Rule, seconds: u64) -> Stream {
    carry(path, vec![rule], 0, seconds).remove(0)
}

/// A path, the part of the run that counts, and the bounds: the least part of
/// what 6 MiB carry, and the most delay of a small message in ms (p95), with
/// the rule.
struct Row {
    name: &'static str,
    path: Path,
    part: (u64, u64),
    carries: f64,
    waits: u64,
}

fn shown(seen: Seen) -> String {
    format!("{:.2} MB/s, {} / {} ms", seen.mb_s, seen.p50, seen.p95)
}

/// Each row: the rate stays near that of 6 MiB, and the delay near that of a
/// path with a short queue.
#[test]
fn the_rule_keeps_the_rate_and_takes_the_queue_away() {
    let slower = Path { mbit: vec![(0, 100), (8 * SECOND, 10)], ..Path::new(100, 150) };
    let faster = Path { mbit: vec![(0, 10), (8 * SECOND, 100)], ..Path::new(100, 150) };
    let longer = Path { round_trip: vec![(0, 40 * MS), (8 * SECOND, 190 * MS)], ..Path::new(100, 40) };
    let lossy = Path { lost: 50, ..Path::new(100, 150) };
    let small_reads = Path { chunk: 5000, ..Path::new(100, 150) };
    let row = |name, path, part, carries, waits| Row { name, path, part, carries, waits };
    let rows = [
        row("10 Mbit/s, 40 ms", Path::new(10, 40), (2, 20), 0.95, 170),
        row("100 Mbit/s, 150 ms", Path::new(100, 150), (2, 20), 0.95, 200),
        row("1 Gbit/s, 150 ms", Path::new(1000, 150), (2, 20), 0.97, 160),
        row("10 Mbit/s, 290 ms", Path::new(10, 290), (3, 20), 0.90, 330),
        row("100 Mbit/s, 290 ms", Path::new(100, 290), (3, 20), 0.92, 270),
        row("100, now 10 Mbit/s, 150 ms", slower, (12, 24), 0.90, 320),
        row("10, now 100 Mbit/s, 150 ms", faster, (10, 20), 0.92, 200),
        row("100 Mbit/s, 40 ms, now 190 ms", longer, (14, 24), 0.92, 230),
        row("100 Mbit/s, 150 ms, 2 % lost", lossy, (2, 30), 0.75, 500),
        row("100 Mbit/s, 150 ms, reads of 5000 bytes", small_reads, (2, 20), 0.95, 200),
    ];
    println!("| Path | 768 KiB: rate, delay p50 / p95 | 6 MiB | the rule |\n| --- | --- | --- | --- |");
    for Row { name, path, part, carries, waits } in rows {
        let (from, to) = (part.0 as f64, part.1 as f64);
        let of = |rule| alone(&path, rule, part.1).seen(from, to);
        let (small, wide, rule) = (of(Rule::Fixed(PAIR_WINDOW)), of(Rule::Fixed(PAIR_WINDOW_MAX)), of(paced()));
        println!("| {name} | {} | {} | {} |", shown(small), shown(wide), shown(rule));
        assert!(rule.mb_s >= carries * wide.mb_s, "{name}: {rule:?}, and 6 MiB: {wide:?}");
        assert!(rule.p95 <= waits, "{name}: {rule:?}");
    }
}

/// What the rule repairs: 6 MiB before a slow path hold each later byte for
/// seconds, and 768 KiB on a long path carry a part of its speed.
#[test]
fn a_fixed_window_is_too_large_for_a_slow_path_or_too_small_for_a_fast_one() {
    let (slow, fast) = (Path::new(10, 40), Path::new(100, 150));
    let wide = alone(&slow, Rule::Fixed(PAIR_WINDOW_MAX), 20).seen(2.0, 14.0);
    assert!(wide.p95 > 4000, "{wide:?}");
    let small = alone(&fast, Rule::Fixed(PAIR_WINDOW), 20).seen(2.0, 20.0);
    let rule = alone(&fast, paced(), 20).seen(2.0, 20.0);
    assert!(rule.mb_s > 2.0 * small.mb_s, "{rule:?}, and 768 KiB: {small:?}");
}

/// A copy of 20 MB gains from its start on: the window doubles in each round
/// from 768 KiB, once the first full window came back with no queue.
#[test]
fn a_short_copy_reaches_the_speed_of_the_path_in_some_round_trips() {
    for (mbit, round_trip) in [(100, 150), (1000, 150), (1000, 290)] {
        let path = Path::new(mbit, round_trip);
        let took = |rule| alone(&path, rule, 30).done(20_000_000).expect("a whole copy") / MS;
        let (small, wide, rule) = (took(Rule::Fixed(PAIR_WINDOW)), took(Rule::Fixed(PAIR_WINDOW_MAX)), took(paced()));
        println!("20 MB at {mbit} Mbit/s, {round_trip} ms: 768 KiB {small} ms, 6 MiB {wide} ms, the rule {rule} ms");
        assert!(rule * 2 < small, "{rule} ms, and 768 KiB: {small} ms");
        assert!(rule <= wide + 4 * round_trip, "{rule} ms, and 6 MiB: {wide} ms");
    }
}

/// The start puts no larger queue before a slow path than 768 KiB do: nothing
/// grows before a full window came back with no queue.
#[test]
fn the_start_brings_a_slow_path_no_more_queue_than_768_kib() {
    for round_trip in [40, 150, 290] {
        for chunk in [32 << 10, 4 << 10] {
            let path = Path { chunk, ..Path::new(10, round_trip) };
            let worst = |rule| alone(&path, rule, 6).worst(1.0);
            let (small, rule) = (worst(Rule::Fixed(PAIR_WINDOW)), worst(paced()));
            println!("10 Mbit/s, {round_trip} ms, reads of {chunk}: at most {rule} ms, and {small} ms with 768 KiB");
            assert!(rule <= small + 10, "{rule} ms, and {small} ms with 768 KiB");
        }
    }
}

/// A path that the window does not fill is never drained for a measure, and a
/// question goes for each round trip at most.
#[test]
fn the_measure_costs_a_fast_path_nothing_and_asks_one_time_for_each_round_trip() {
    let path = Path::new(1000, 150);
    let (rule, wide) = (alone(&path, paced(), 30), alone(&path, Rule::Fixed(PAIR_WINDOW_MAX), 30));
    let (rule_seen, wide_seen) = (rule.seen(2.0, 30.0), wide.seen(2.0, 30.0));
    assert!(rule_seen.mb_s > 0.97 * wide_seen.mb_s, "{rule_seen:?}, and 6 MiB: {wide_seen:?}");
    for (mbit, round_trip) in [(1000, 150), (100, 150), (10, 40)] {
        let pings = alone(&Path::new(mbit, round_trip), paced(), 30).pings as u64;
        assert!(pings <= 30_000 / round_trip + 2, "{pings} questions in 30 s at {round_trip} ms");
    }
}

/// A far end that answers late, or no more, or never, stops no stream: the
/// window is one of before at least, and a slow path keeps its short queue.
#[test]
fn a_far_end_that_answers_late_or_never_stops_no_stream() {
    let path = |pongs| Path { pongs, ..Path::new(100, 150) };
    let small = alone(&path(Pongs::Late(0)), Rule::Fixed(PAIR_WINDOW), 40).seen(6.0, 40.0);
    for pongs in [Pongs::Late(300 * MS), Pongs::Late(2 * SECOND), Pongs::Until(0), Pongs::Until(5 * SECOND)] {
        let rule = alone(&path(pongs), paced(), 40).seen(6.0, 40.0);
        assert!(rule.mb_s > 0.95 * small.mb_s, "{pongs:?}: {rule:?}, and 768 KiB: {small:?}");
    }
    let silent = Path { pongs: Pongs::Until(5 * SECOND), ..Path::new(10, 40) };
    let rule = alone(&silent, paced(), 40).seen(6.0, 40.0);
    assert!(rule.mb_s > 1.1 && rule.p95 < 250, "{rule:?}");
}

/// A far application that takes 1 MB a second gets each byte at that speed,
/// and less of the copy waits before a small message than with 768 KiB. One
/// that stands still and goes on gets the speed of the path again.
#[test]
fn a_far_application_that_reads_slowly_gets_its_speed_and_a_shorter_queue() {
    let path = Path { reader: vec![(0, 1_000_000)], ..Path::new(100, 150) };
    let (rule, small) = (alone(&path, paced(), 24), alone(&path, Rule::Fixed(PAIR_WINDOW), 24));
    let (rule, small) = (rule.seen(4.0, 24.0), small.seen(4.0, 24.0));
    assert!(rule.mb_s > 0.95 && rule.p95 < small.p95, "{rule:?}, and 768 KiB: {small:?}");
    let (fast, stands) = (1_000_000_000, 100_000);
    let reader = vec![(0, fast), (5 * SECOND, stands), (20 * SECOND, fast)];
    let after = alone(&Path { reader, ..Path::new(100, 150) }, paced(), 32).seen(24.0, 32.0);
    assert!(after.mb_s > 11.0, "{after:?}");
}

/// Streams that share a path: the path stays full, each one gets a fifth of
/// its fair part at least, and a small message waits less than with 6 MiB for
/// each.
#[test]
fn streams_that_share_a_path_leave_each_one_a_fifth_of_its_part() {
    for (mbit, round_trip, count) in [(100, 150, 2), (10, 40, 2), (100, 150, 4), (10, 150, 4)] {
        let path = Path::new(mbit, round_trip);
        for apart in [100, 1300, 4100] {
            let rules = |rule: fn() -> Rule| (0..count).map(|_| rule()).collect::<Vec<_>>();
            let of = |rules| {
                let streams = carry(&path, rules, apart * MS, 60);
                streams.iter().map(|stream| stream.seen(20.0, 60.0)).collect::<Vec<Seen>>()
            };
            let (rule, wide) = (of(rules(paced)), of(rules(|| Rule::Fixed(PAIR_WINDOW_MAX))));
            let sum: f64 = rule.iter().map(|seen| seen.mb_s).sum();
            let least = rule.iter().map(|seen| seen.mb_s).fold(f64::MAX, f64::min) * count as f64 / sum;
            let name = format!("{count} streams, {mbit} Mbit/s, {round_trip} ms, {apart} ms apart");
            println!("{name}: {sum:.2} MB/s, least part {least:.2}, p95 {} ms", rule[0].p95);
            assert!(sum > 0.95 * mbit as f64 / 8.0, "{name}: {rule:?}");
            assert!(least > 0.2, "{name}: {rule:?}");
            assert!(rule[0].p95 < wide[0].p95, "{name}: {rule:?}, and 6 MiB: {wide:?}");
        }
    }
}
