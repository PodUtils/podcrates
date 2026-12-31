use super::*;

const MS: Duration = Duration::from_millis(1);
const MIB: usize = 1 << 20;
const CHUNK: u64 = 32 << 10;

/// A link of 100 ms whose path is never full: each round the whole window is
/// in flight, and one answer comes for it.
struct Round {
    pace: Pace,
    now: Instant,
    sent: u64,
}

impl Round {
    fn new(most: usize) -> Round {
        let mut round = Round { pace: Pace::new(most), now: Instant::now(), sent: 0 };
        assert!(round.pace.sending(round.now, (0, CHUNK), 0, true), "a bulk copy starts with a question");
        round.sent = CHUNK;
        round
    }

    /// Send what the window lets go; the offset before it.
    fn fills(&mut self) -> u64 {
        let before = self.sent;
        self.sent = before.max(self.pace.acked + self.pace.window() as u64);
        self.pace.sending(self.now, (before, self.sent), 0, true);
        before
    }

    /// Fill the window, and hear the answer after `took`: the far end has each
    /// byte that went before the last ones.
    fn goes(&mut self, took: Duration) {
        let before = self.fills();
        self.now += took;
        self.pace.acknowledged(self.now, before, true);
    }
}

#[test]
fn a_full_window_doubles_while_no_queue_shows_and_stops_at_the_road_s() {
    let mut round = Round::new(6 * MIB);
    assert_eq!(round.pace.window(), START);
    let windows: Vec<usize> = (0..8)
        .map(|_| {
            round.goes(100 * MS);
            round.pace.window()
        })
        .collect();
    assert_eq!(round.pace.base(), Some(100 * MS));
    assert!(windows.windows(2).all(|two| two[0] <= two[1]), "{windows:?}");
    assert!(windows.contains(&(2 * START)) && windows.contains(&(4 * START)), "{windows:?}");
    assert_eq!(windows[7], 6 * MIB, "{windows:?}");
}

/// The start on a path of 10 Mbit/s: no acknowledgement makes room before a
/// full window came back with no queue, and here none does. The window falls to
/// what the path delivers before the answer comes.
#[test]
fn the_start_never_grows_before_a_slow_path() {
    let (mut pace, start) = (Pace::new(6 * MIB), Instant::now());
    assert!(pace.sending(start, (0, START as u64), 0, true));
    pace.acknowledged(start + 40 * MS, 0, true);
    assert_eq!((pace.base(), pace.window()), (Some(40 * MS), START));
    let mut heard = |at: u32, lumps: u64| {
        pace.acknowledged(start + at * MS, lumps * ACK_EVERY, false);
        pace.window()
    };
    assert_eq!([heard(92, 1), heard(145, 2), heard(197, 3), heard(250, 4)], [START; 4]);
    let after = heard(302, 5);
    assert!((FLOOR..START / 2).contains(&after), "{after} bytes for a path that takes 64 KiB in 52 ms");
}

/// A link that takes the place of another one over the same relay keeps the
/// base, and three quarters of the window until its first round.
#[test]
fn a_move_keeps_the_base_and_three_quarters_of_the_window() {
    let mut round = Round::new(6 * MIB);
    (0..8).for_each(|_| round.goes(100 * MS));
    let next = round.pace.moved(6 * MIB);
    assert_eq!((next.base(), next.window()), (Some(100 * MS), 6 * MIB / 4 * 3));
    let mut round = Round { pace: next, ..round };
    (0..4).for_each(|_| round.goes(100 * MS));
    assert_eq!(round.pace.window(), 6 * MIB);
    assert_eq!(round.pace.moved(PAIR_WINDOW).window(), PAIR_WINDOW, "never above the window of the road");
}

/// An echo, a shell, a small answer: nothing is asked, and the window stays.
#[test]
fn a_stream_of_small_messages_asks_nothing_and_never_grows() {
    let (mut pace, start) = (Pace::new(6 * MIB), Instant::now());
    for n in 0..2000_u32 {
        let (now, at) = (start + 20 * MS * n, u64::from(n) * 100);
        assert!(!pace.sending(now, (at, at + 100), at, false));
        assert!(!pace.acknowledged(now + 10 * MS, at + 100, false));
    }
    assert_eq!((pace.window(), pace.base()), (START, None));
}

/// The application of the far end stands still: the answers come, and no byte
/// moves. No question follows such an answer, and the window falls to the
/// floor and not to 0.
#[test]
fn an_answer_that_moves_nothing_brings_no_question() {
    let mut round = Round::new(6 * MIB);
    round.goes(100 * MS);
    round.goes(100 * MS);
    // The second call finds the window full, and asks.
    round.fills();
    round.fills();
    assert!(round.pace.question.is_some());
    let acked = round.pace.acked;
    round.now += 100 * MS;
    assert!(!round.pace.acknowledged(round.now, acked, true), "nothing moved");
    assert!(!round.pace.acknowledged(round.now + 100 * MS, acked, false));
    assert!(round.pace.window() >= FLOOR);
    assert!(round.pace.acknowledged(round.now + 200 * MS, acked + 1, false), "it moves: the next question goes");
}

/// The host slept, or the link was quiet for long: the window is that of a new
/// link at most, and the answer of before counts for nothing.
#[test]
fn a_restart_and_a_long_quiet_measure_from_the_start() {
    let grown = || {
        let mut round = Round::new(6 * MIB);
        (0..8).for_each(|_| round.goes(100 * MS));
        assert_eq!(round.pace.window(), 6 * MIB);
        round
    };
    let mut slept = grown();
    slept.pace.restart();
    assert_eq!((slept.pace.window(), slept.pace.base()), (START, None));
    let sent = slept.sent;
    slept.pace.acknowledged(slept.now + 3600 * 1000 * MS, sent, true);
    assert_eq!((slept.pace.window(), slept.pace.base()), (START, None), "an answer of before the sleep");
    let mut quiet = grown();
    let (later, sent) = (quiet.now + FORGET, quiet.sent);
    quiet.pace.sending(later, (sent, sent + 10), sent, false);
    assert_eq!((quiet.pace.window(), quiet.pace.base()), (START, None));
}

/// One measure of an empty path that is longer can hold the queue of another
/// stream: only a second one in a row makes the base larger. A shorter one
/// counts at once.
#[test]
fn a_longer_round_trip_counts_when_two_measures_show_it() {
    let mut pace = Pace::new(6 * MIB);
    let now = Instant::now();
    pace.measured(50 * MS, 400 * MS, now);
    assert_eq!((pace.base(), pace.check_at), (None, Some(now + CHECK_AGAIN)), "the first one changes nothing");
    pace.measured(50 * MS, 300 * MS, now);
    assert_eq!((pace.base(), pace.check_at), (Some(300 * MS), Some(now + CHECK_EVERY)));
    pace.measured(300 * MS, 40 * MS, now);
    assert_eq!(pace.base(), Some(40 * MS));
}

/// After a resume, the far end can have more than the start of the records
/// that go again, as its old link read on.
#[test]
fn records_that_go_again_below_an_acknowledgement_are_no_bytes_in_flight() {
    let (mut pace, now) = (Pace::new(6 * MIB), Instant::now());
    assert!(pace.sending(now, (1000, 1000 + CHUNK), 5000, true));
    pace.acknowledged(now + 100 * MS, 1000 + CHUNK, true);
    assert_eq!((pace.base(), pace.window()), (Some(100 * MS), START));
}

/// A road with a small window keeps it, and a window of nothing is one byte.
#[test]
fn the_window_is_never_above_the_road_s() {
    let mut round = Round::new(48 << 10);
    (0..5).for_each(|_| round.goes(100 * MS));
    assert_eq!(round.pace.window(), 48 << 10);
    assert_eq!(Pace::new(0).window(), 1);
}

#[test]
fn a_full_floor_window_can_measure_the_path_again() {
    let now = Instant::now();
    let mut pace = Pace::new(6 * MIB);
    pace.window = FLOOR;
    pace.base = Some(MS);
    pace.start = Start::Over;
    pace.check_at = Some(now + CHECK_EVERY);
    pace.asked = Some(now);

    // The two records fill the window, including their heads.
    let payload = FLOOR as u64 - 2 * crate::link::HEAD as u64;
    assert!(!pace.sending(now, (0, CHUNK), 0, true));
    let due = now + ASK_EVERY;
    assert!(pace.sending(due, (CHUNK, payload), 0, false), "a full window must get a new sample");
    pace.acknowledged(due + MS, CHUNK, true);
    assert!(pace.window() > FLOOR, "the fast answer must give the sender room");
}
