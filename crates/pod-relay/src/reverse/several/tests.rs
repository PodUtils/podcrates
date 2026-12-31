//! The order of the relays, what the end of a leg says of its relay, the
//! refusals of a pair, the settings of a session, and the backoff.

use pod_session::replay::PAIR_WINDOW;
use pod_session::resume::MOVE_BYTES;
use tokio::time::Instant;

use super::super::operator::Outcome;
use super::leg::{Ended, said_of};
use super::legs::{Soon, order};
use super::*;
use crate::pair::parse;
use crate::relay::{Relay, UNLIMITED};

const MIB: u64 = 1 << 20;
const NOW: i64 = 1_791_500_000_000;
const HOUR: i64 = 3600 * 1000;
/// A made-up connect token.
const CONNECT: &str = "testonlyconnect0000000000000000000000000000000000000000000000000";

/// The operator's part of a pair at `host`.
fn part(host: &str, once: bool) -> OperatorPart {
    let body = serde_json::json!({
        "name": "podssh-test-pair-0123456789abcdef0",
        "node_token": "testonlynode0000000000000000000000000000000000000000000000000000",
        "connect_token": CONNECT,
        "stop_token": "testonlystop0000000000000000000000000000000000000000000000000000",
        "expires": NOW + HOUR, "once": once,
    });
    let relay = Relay { host: host.into(), port: 443 };
    OperatorPart::of(&parse(&relay, body.to_string().as_bytes(), NOW).expect("a pair"))
}

fn config(parts: Vec<OperatorPart>) -> Config {
    Config {
        places: parts.into_iter().map(Place::from).collect(),
        trust: Trust::Default,
        ctx: crate::testing::context(),
        timeout: Duration::from_secs(1),
        limits: OperatorLimits::default(),
        wire: Wire::Tls,
    }
}

fn ended(code: u16, reason: &str) -> Ended {
    said_of(Outcome::Ended { code, reason: reason.into() })
}

#[test]
fn a_loss_asks_the_next_relay_first_and_a_move_the_same_one() {
    let none = [None, None, None];
    assert_eq!(order(2, false, &none), [0, 1, 2], "the first leg asks the list in its order");
    assert_eq!(order(0, false, &none), [1, 2, 0], "the relay of the lost leg comes last");
    assert_eq!(order(0, true, &none), [0, 1, 2]);
    let one_over = [None, Some("over".to_string()), None];
    assert_eq!(order(0, false, &one_over), [2, 0], "a relay whose pair is over is not asked");
    assert_eq!(order(1, true, &one_over), [2, 0]);
    assert_eq!(order(0, false, &[None]), [0], "one relay is asked again");
    assert!(order(0, false, &[Some("over".to_string())]).is_empty());
}

#[test]
fn only_a_stopped_or_an_expired_pair_takes_its_relay_out() {
    let expired = ended(1001, "pair expired");
    assert_eq!(expired, Ended { words: Some("relay close 1001: pair expired".into()), over: Some(PairEnd::Expired) });
    assert_eq!(ended(1001, "operator stopped reverse relay").over, Some(PairEnd::Stopped));
    let stopped = Outcome::NeverReady { code: Some(1001), reason: "operator stopped reverse relay".into() };
    assert_eq!(said_of(stopped).over, Some(PairEnd::Stopped));
    let passing = [
        (1000, ""),
        (1001, ""),
        (1001, "going away"),
        (1003, "invalid token frame"),
        (1003, "unknown session id"),
        (1003, "binary frames required"),
        (1006, "the relay connection broke"),
        (1008, "wait for ready"),
        (1009, "session byte cap"),
        (1009, "frame byte cap"),
        (1011, "node disconnected"),
        (1011, "relay backpressure"),
        (1012, "relay restarting"),
        (1013, "node open timeout"),
        (4000, "a proxy's own"),
    ];
    for (code, reason) in passing {
        let said = ended(code, reason);
        assert!(said.over.is_none(), "{code} {reason}");
        assert!(said.words.is_some_and(|words| words.starts_with(&format!("relay close {code}"))), "{code} {reason}");
    }
    let never = Outcome::NeverReady { code: Some(1011), reason: "node unavailable".into() };
    assert_eq!(said_of(never), Ended { words: Some("relay close 1011: node unavailable".into()), over: None });
    let silent = Outcome::NeverReady { code: None, reason: "no ready".into() };
    assert_eq!(said_of(silent), Ended { words: Some("no ready".into()), over: None });
    assert_eq!(said_of(Outcome::LocalEnd), Ended::default());
}

#[test]
fn a_miss_is_final_when_each_relay_would_say_the_same_again() {
    let refused = |status: u16, body: &str| ConnectError::Refused { status, body: body.into(), relay: true };
    let finals = [
        refused(403, "reverse: forbidden"),
        refused(426, "another dialect"),
        refused(503, "reverse: unavailable"),
        ConnectError::Config("no such path".into()),
        ConnectError::Dial(DialError::BadProxy("a proxy that no dial can use".into())),
        ConnectError::Dial(DialError::InvalidTarget("no name".into())),
        ConnectError::Ended("over".into()),
    ];
    for e in finals {
        let words = e.to_string();
        assert!(Missed(vec![("a".into(), Miss::Connect(e))]).is_final(), "{words}");
    }
    let late = || Miss::Connect(ConnectError::Timeout { step: "connect", after: Duration::from_secs(20) });
    let unheard = |over: bool| {
        let over = over.then_some(PairEnd::Expired);
        Miss::Unheard { why: "relay close 1011: node unavailable".into(), over }
    };
    for again in [late(), Miss::Connect(refused(503, "busy")), Miss::Connect(refused(429, "")), unheard(false)] {
        let words = again.to_string();
        assert!(!Missed(vec![("a".into(), again)]).is_final(), "{words}");
    }
    assert!(Missed(vec![("a".into(), unheard(true))]).is_final(), "its pair is over");
    let forbidden = Miss::Connect(refused(403, "reverse: forbidden"));
    let one = Missed(vec![("a".into(), forbidden), ("b".into(), late())]);
    assert!(!one.is_final(), "the relay that said nothing can come back");
    let words = one.to_string();
    assert!(words.starts_with("a: ") && words.contains("; b: "), "{words}");
}

#[test]
fn a_pair_whose_token_takes_one_upgrade_is_refused_with_no_token_in_the_words() {
    let two = config(vec![part("a.example", false), part("b.example", false)]);
    let several = Several::new(two).unwrap_or_else(|why| panic!("{why}"));
    let Err(why) = Several::new(config(vec![part("a.example", false), part("b.example", true)])) else {
        panic!("a pair of one use was taken");
    };
    assert!(why.contains("b.example") && why.contains("one use") && why.contains("once"), "{why}");
    assert!(!why.contains(CONNECT), "{why}");
    let why = several.replace(1, part("b.example", true)).expect_err("a new pair of one use");
    assert!(why.contains("one use") && !why.contains(CONNECT), "{why}");
    assert!(Several::new(config(Vec::new())).is_err(), "no relay");
}

#[test]
fn a_new_pair_is_of_the_relay_of_its_place() {
    let relays = Relays::new(config(vec![part("a.example", false), part("b.example", false)]));
    relays.replace(0, part("a.example", false)).expect("the same relay");
    let why = relays.replace(0, part("b.example", false)).expect_err("another relay");
    assert!(why.contains("a.example") && why.contains("b.example") && !why.contains(CONNECT), "{why}");
    let why = relays.replace(2, part("a.example", false)).expect_err("no such place");
    assert!(why.contains("place 2 of 2"), "{why}");
}

#[test]
fn a_session_takes_the_window_of_the_pair_s_road_and_the_smallest_known_cap() {
    let plain = settled(Settings::default(), under(&[None, None]));
    assert_eq!((plain.window, plain.move_bytes), (Some(PAIR_WINDOW), MOVE_BYTES), "no cap is known");
    let own = Settings { window: Some(64 << 10), move_bytes: MIB, ..Settings::default() };
    let kept = settled(own, None);
    assert_eq!((kept.window, kept.move_bytes), (Some(64 << 10), MIB), "the caller's own stay");
    let moves = |caps: &[Option<u64>]| settled(Settings::default(), under(caps)).move_bytes;
    assert_eq!(moves(&[Some(UNLIMITED), Some(UNLIMITED)]), 0, "no relay has a cap: no move for bytes");
    assert_eq!(moves(&[Some(UNLIMITED), None]), MOVE_BYTES, "the cap that nobody knows can be 64 MiB");
    assert_eq!(moves(&[Some(UNLIMITED), Some(8 * MIB)]), 6 * MIB);
    assert_eq!(moves(&[Some(8 * MIB), Some(64 * MIB)]), 6 * MIB);
    let small = settled(Settings::default(), under(&[Some(MIB), None]));
    assert!(small.under_cap(MIB).is_ok(), "the window goes under a small cap too: {:?}", small.window);
}

/// A relay that said that it has no cap gives no move, also when the caller
/// does not say it again: the kept document has the cap beside the queue.
#[test]
fn the_kept_document_of_a_relay_gives_its_cap_and_its_queue() {
    use crate::forward_layer::{kept, offer};
    let dir = std::env::temp_dir().join(format!("pod-relay-several-cap-{}", std::process::id()));
    let cache = crate::cache::Cache::in_dirs(vec![dir.clone()]);
    let relay = Relay { host: "a.example".into(), port: 443 };
    let limits = r#""max_reverse_session_bytes":9007199254740991,"reverse_queue_bytes":8388608"#;
    let body = format!(r#"{{"forward":{{"layer":true}},"limits":{{{limits}}}}}"#);
    kept::keep_now(&cache, &relay, &offer::of(body.as_bytes(), &relay));
    let several = |byte_cap| {
        let places = vec![Place { byte_cap, ..Place::from(part("a.example", false)) }];
        let ctx = crate::context::Context::new(crate::testing::way(), cache.clone());
        Several::new(Config { places, ctx, ..config(Vec::new()) }).unwrap_or_else(|why| panic!("{why}"))
    };
    let (kept, said) = (several(None), several(Some(8 * MIB)));
    let _ = std::fs::remove_dir_all(&dir);
    let of = |several: &Several| several.now(Settings::default());
    assert_eq!((of(&kept).move_bytes, of(&kept).window), (0, Some(6 << 20)));
    assert_eq!(of(&said).move_bytes, 6 * MIB, "the caller's word goes first");
}

/// The window of a session is that of the relay that holds the least, as its
/// legs go to each of them; one that published nothing counts as 1 MiB.
#[test]
fn the_window_of_a_session_follows_the_smallest_published_queue() {
    let of = |queues: &[Option<u64>]| settled(following(Settings::default(), window_of(queues)), None);
    let window = |queues: &[Option<u64>]| of(queues).window;
    assert_eq!(window(&[None]), Some(PAIR_WINDOW), "nothing published");
    assert_eq!(window(&[None, None]), Some(PAIR_WINDOW));
    assert_eq!(window(&[Some(8 * MIB)]), Some(6 << 20));
    assert_eq!(window(&[Some(8 * MIB), Some(4 * MIB)]), Some(3 << 20));
    assert_eq!(window(&[Some(8 * MIB), None]), Some(PAIR_WINDOW), "one that nobody knows holds 1 MiB");
    assert_eq!(window(&[Some(MIB / 2), None]), Some(384 << 10));
    assert_eq!(of(&[Some(8 * MIB)]).replay_capacity, 6 << 20, "a buffer as large as the window");
    assert_eq!(of(&[Some(4 * MIB)]).replay_capacity, Settings::default().replay_capacity);
    // The pair's road that the caller named is the road's window too, and
    // one of the caller's own stays.
    let named = following(Settings::default().on_the_pair(), window_of(&[Some(8 * MIB)]));
    assert_eq!(named.window, Some(6 << 20));
    let own = Settings { window: Some(64 << 10), ..Settings::default() };
    assert_eq!(following(own, window_of(&[Some(8 * MIB)])).window, Some(64 << 10));
    // A small cap of the bytes still lowers it.
    let capped = settled(following(Settings::default(), window_of(&[Some(8 * MIB)])), under(&[Some(8 * MIB)]));
    assert_eq!(capped.window, Some(1 << 20));
    assert!(capped.under_cap(8 * MIB).is_ok());
}

/// What a relay said on a leg counts for the next session with no kept page,
/// under what the caller gave; a relay that nobody knows still counts as 1 MiB.
#[test]
fn a_session_follows_what_the_relay_said_in_the_ready_of_its_leg() {
    use crate::reverse::said::Said;
    let place = |queue_bytes, byte_cap| Place { queue_bytes, byte_cap, ..Place::from(part("a.example", false)) };
    let several = |places: Vec<Place>, said: &[(usize, Said)]| {
        let several = Several::new(Config { places, ..config(Vec::new()) }).unwrap_or_else(|why| panic!("{why}"));
        said.iter().for_each(|(at, said)| several.relays.hear(*at, *said));
        several
    };
    let no_cap = Some(crate::relay::JS_MAX_SAFE_INTEGER);
    let said = Said { queue_bytes: Some(8 * MIB), session_bytes: no_cap };
    let of = |several: Several, given: Settings| {
        let now = several.now(given);
        (now.window, now.move_bytes)
    };
    let (default, before) = (Settings::default(), pod_session::resume::MOVE_BYTES);
    assert_eq!(of(several(vec![place(None, None)], &[]), default), (Some(PAIR_WINDOW), before), "an older relay");
    assert_eq!(of(several(vec![place(None, None)], &[(0, said)]), default), (Some(6 << 20), 0));
    let small = Said { queue_bytes: Some(MIB / 2), ..said };
    assert_eq!(of(several(vec![place(None, None)], &[(0, small)]), default).0, Some(384 << 10));
    let limited = place(Some(2 * MIB), Some(64 * MIB));
    assert_eq!(of(several(vec![limited], &[(0, said)]), default), (Some(1536 << 10), 48 * MIB), "the caller's limits");
    let two = || vec![place(None, None), place(None, None)];
    assert_eq!(of(several(two(), &[(0, said)]), default).0, Some(PAIR_WINDOW), "the second one said nothing yet");
    assert_eq!(of(several(two(), &[(0, said), (1, said)]), default).0, Some(6 << 20));
    let own = Settings { window: Some(64 << 10), ..default };
    assert_eq!(of(several(vec![place(None, None)], &[(0, said)]), own).0, Some(64 << 10));
    let tiny = Said { queue_bytes: Some(64 << 10), ..said };
    assert_eq!(of(several(vec![place(None, None)], &[(0, tiny)]), own).0, Some(48 << 10));
}

/// The operator's part says what each relay published, and the sessions of a
/// caller that sends on many at once share the window.
#[test]
fn the_sessions_that_share_a_queue_stay_under_it_together() {
    let place = |queue_bytes| Place { queue_bytes, ..Place::from(part("a.example", false)) };
    let several = |queue_bytes| {
        let config = Config { places: vec![place(queue_bytes)], ..config(Vec::new()) };
        Several::new(config).unwrap_or_else(|why| panic!("{why}"))
    };
    let window = |several: Several| several.now(Settings::default()).window;
    assert_eq!((window(several(None)), window(several(Some(8 * MIB)))), (Some(PAIR_WINDOW), Some(6 << 20)));
    for streams in [4, 16] {
        let sharing = several(None).sharing(streams);
        let settings = sharing.now(Settings::default());
        let each = settings.window.expect("a window");
        assert!(streams * each <= PAIR_WINDOW, "{streams} sessions of {each} bytes");
        assert!(streams * each > PAIR_WINDOW / 2, "the queue is of use: {streams} sessions of {each} bytes");
    }
    assert_eq!(several(None).sharing(0).streams, 1);
}

#[test]
fn legs_that_end_soon_after_a_loss_count_and_one_that_lived_does_not() {
    let start = Instant::now();
    let soon_after = LIVED - Duration::from_millis(1);
    let mut soon = Soon::default();
    soon.took(false, start);
    assert_eq!(soon.lost(start), 0, "the first leg of a session");
    for times in 1..=3 {
        soon.took(true, start);
        assert_eq!(soon.lost(start + soon_after), times);
        assert_eq!(soon.lost(start + soon_after), 0, "an attempt that opened no leg has the driver's own backoff");
    }
    soon.took(true, start);
    assert_eq!(soon.lost(start + LIVED), 0, "a leg that lived");
    soon.took(true, start);
    assert_eq!(soon.lost(start), 1, "the count starts again");
    soon.took(true, start);
    soon.took(false, start);
    assert_eq!(soon.lost(start), 0, "a move: the leg before it did its work");
}

/// A spare that cannot open leaves the current leg in service. A later loss
/// gets the full wait for a new pair.
#[tokio::test(start_paused = true)]
async fn a_failed_spare_keeps_the_replacement_wait_for_a_later_loss() {
    use crate::reverse::wire::{Carrier, Door};
    use pod_core::BoxFuture;
    use pod_session::resume::Next;
    use pod_ws::session::RelaySession;
    use tokio::io::DuplexStream;

    struct Refused;
    impl Door for Refused {
        fn open<'a>(
            &'a self,
            _: &'a str,
            _: Duration,
        ) -> BoxFuture<'a, Result<RelaySession<DuplexStream>, ConnectError>> {
            Box::pin(async {
                Err(ConnectError::Refused { status: 403, body: "reverse: forbidden".into(), relay: true })
            })
        }

        fn label(&self) -> String {
            "refused".into()
        }
    }

    let mut config = config(vec![part("a.example", false)]);
    config.wire = Wire::Carrier(Carrier::of(Refused));
    let several = Several::new(config).unwrap();
    let wait = Duration::from_secs(2);
    let legs = Legs::new(several.relays.clone(), several.replacement_wait);
    let now = Instant::now();
    assert!(matches!(legs.next(false).await, Next::Stop(_)));
    assert_eq!(now.elapsed(), Duration::ZERO);

    let several = several.wait_for_replacement(wait);
    let legs = Legs::new(several.relays.clone(), several.replacement_wait);
    assert!(matches!(legs.next(true).await, Next::Stop(_)));
    tokio::time::advance(wait).await;
    let loss = Instant::now();
    assert!(matches!(legs.next(false).await, Next::Stop(_)));
    assert!(loss.elapsed() >= wait, "the later loss waited {:?}", loss.elapsed());
}
