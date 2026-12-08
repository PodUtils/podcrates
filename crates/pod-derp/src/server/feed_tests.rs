//! The rules of the feed, from podssh's `relay_serve/derp_keys.rs`
//! (PodUtils/podssh@f88aedc9), each with a copy in memory.

use pod_core::Level;

use super::*;

const A: &str = "nodekey:0101010101010101010101010101010101010101010101010101010101010101\n";
const MIN: Duration = Duration::from_secs(60);

/// The copy that the caller keeps: its bytes and its age.
#[derive(Default)]
struct Copy {
    bytes: Option<Vec<u8>>,
    age: Option<Duration>,
    touches: usize,
}

impl Copy {
    fn step(&mut self, feed: &mut Feed, got: Result<Answer, String>) -> Step {
        let age = self.age;
        feed.answer(got, age, &mut |store| {
            match store {
                Store::Write(bytes) => self.bytes = Some(bytes.to_vec()),
                Store::Touch if self.bytes.is_none() => return Err("no copy to touch".into()),
                Store::Touch => self.touches += 1,
            }
            self.age = Some(Duration::ZERO);
            Ok(())
        })
    }
}

fn ok(body: &str, headers: &[(&str, &str)]) -> Result<Answer, String> {
    Ok(Answer {
        status: 200,
        reason: "OK".into(),
        headers: headers.iter().map(|(n, v)| (n.to_string(), v.to_string())).collect(),
        body: body.as_bytes().to_vec(),
    })
}

fn status(status: u16, headers: &[(&str, &str)]) -> Result<Answer, String> {
    Ok(Answer { status, reason: "Other".into(), ..ok("", headers).unwrap() })
}

fn feed() -> Feed {
    Feed::new("https://ts.example/...", STALE)
}

#[test]
fn a_200_is_the_list_written_whole_and_said_at_a_change_alone() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    let step = copy.step(&mut feed, ok(A, &[("ETag", "\"v1\"")]));
    assert_eq!(copy.bytes.as_deref(), Some(A.as_bytes()));
    let said = step.say.expect("the first list is said");
    assert_eq!(said.level, Level::Info);
    assert!(said.text.starts_with("DERP: 1 node keys from https://ts.example/... (allowlist ok)"), "{said}");
    assert_eq!(step.wait, EVERY);
    assert_eq!(copy.step(&mut feed, ok(A, &[])).say, None, "the same list says nothing");
    let two = format!("{A}{}\n", "02".repeat(32));
    assert!(copy.step(&mut feed, ok(&two, &[])).say.is_some(), "a change of the count is said");
}

#[test]
fn an_empty_200_is_the_list_and_denies_each_node_with_a_warning() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    copy.step(&mut feed, ok(A, &[]));
    let step = copy.step(&mut feed, ok("", &[("X-Allowlist-State", "Missing")]));
    assert_eq!(copy.bytes.as_deref(), Some(&b""[..]), "the empty list is the copy");
    let said = step.say.expect("a warning");
    assert_eq!(said.level, Level::Warn);
    assert!(said.text.contains("holds no key (allowlist missing)") && said.text.contains("refuses every node"));
    assert_eq!(feed.health(copy.age)["keys"], 0);
    assert_eq!(feed.health(copy.age)["state"], "missing");
}

#[test]
fn a_304_to_the_etag_keeps_the_copy_fresh() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    assert_eq!(feed.ask(false).if_none_match, None, "no tag before a 200");
    copy.step(&mut feed, ok(A, &[("etag", "\"v1\"")]));
    assert_eq!(feed.ask(true).if_none_match.as_deref(), Some("\"v1\""));
    assert_eq!(feed.ask(false).if_none_match, None, "a copy that went has no tag");
    copy.age = Some(10 * MIN);
    let step = copy.step(&mut feed, status(304, &[]));
    assert_eq!((step.say, copy.touches, copy.age), (None, 1, Some(Duration::ZERO)));
    assert_eq!(copy.bytes.as_deref(), Some(A.as_bytes()));
    let headers = feed.ask(true).headers("secret-of-test");
    assert!(headers.contains(&("Authorization", "Bearer secret-of-test".into())));
    assert!(headers.contains(&("If-None-Match", "\"v1\"".into())));
}

#[test]
fn a_503_or_another_answer_keeps_the_copy_and_retry_after_delays_the_next_ask() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    copy.step(&mut feed, ok(A, &[]));
    copy.age = Some(5 * MIN);
    let step = copy.step(&mut feed, status(503, &[("Retry-After", "120")]));
    assert_eq!(copy.bytes.as_deref(), Some(A.as_bytes()), "the copy stays");
    assert_eq!(copy.age, Some(5 * MIN), "and is not made fresh");
    let said = step.say.expect("the first failure is said");
    assert!(said.text.contains("HTTP 503") && said.text.contains("the copy of 5 min ago stays"), "{said}");
    assert_eq!(step.wait, Duration::from_secs(120));
    // A run of failures says one line; the waits stay within their bounds.
    let step = copy.step(&mut feed, status(429, &[("Retry-After", "99999")]));
    assert_eq!((step.say, step.wait), (None, RETRY_MOST));
    assert_eq!(copy.step(&mut feed, status(401, &[("Retry-After", "1")])).wait, EVERY);
    assert_eq!(copy.step(&mut feed, Err("connect: refused".into())).wait, EVERY);
    // The same list again ends the run, and says so.
    assert!(copy.step(&mut feed, ok(A, &[])).say.is_some());
}

#[test]
fn a_list_that_does_not_parse_keeps_the_copy() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    copy.step(&mut feed, ok(A, &[]));
    let step = copy.step(&mut feed, ok("not a key\n", &[]));
    assert!(step.say.unwrap().text.contains("the answer: line 1: not a node key"));
    assert_eq!(copy.bytes.as_deref(), Some(A.as_bytes()));
    let bad = Answer { body: vec![0xff, 0xfe], ..ok("", &[]).unwrap() };
    let mut fresh = (Feed::new("h", STALE), Copy::default());
    let said = fresh.1.step(&mut fresh.0, Ok(bad)).say.unwrap();
    assert!(said.text.contains("not UTF-8") && said.text.contains("no copy yet, and DERP admits nobody"));
    assert_eq!(fresh.1.bytes, None);
}

#[test]
fn a_failure_past_the_grace_says_that_derp_admits_nobody() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    copy.step(&mut feed, ok(A, &[]));
    copy.age = Some(STALE + MIN);
    let said = copy.step(&mut feed, status(503, &[])).say.unwrap();
    assert!(said.text.contains("past its grace, and DERP admits nobody"), "{said}");
}

#[test]
fn the_state_of_an_answer_is_a_short_word_and_ok_with_none() {
    assert_eq!(state_of(None), "ok");
    assert_eq!(state_of(Some(" Missing ")), "missing");
    for odd in ["", "ok\r\nX: y", "a-b", &"x".repeat(33)] {
        assert_eq!(state_of(Some(odd)), "unknown", "{odd:?}");
    }
}

#[test]
fn health_names_the_state_the_keys_and_the_age() {
    let (mut feed, mut copy) = (feed(), Copy::default());
    let none = feed.health(None);
    assert_eq!((none["state"].as_str(), none["keys"].is_null(), none["age_s"].is_null()), (Some("copy"), true, true));
    copy.step(&mut feed, ok(A, &[]));
    let held = feed.health(Some(MIN));
    assert_eq!(
        (held["state"].as_str(), held["keys"].as_u64(), held["age_s"].as_u64()),
        (Some("ok"), Some(1), Some(60))
    );
}

#[test]
fn a_bearer_is_one_line_of_visible_ascii() {
    assert_eq!(bearer("tok-of-test\nmore\n").unwrap().as_str(), "tok-of-test");
    for bad in ["", "\n", "a b", "caf\u{e9}"] {
        assert!(bearer(bad).is_err(), "{bad:?}");
    }
    let why = read_bearer(Path::new("/nonexistent/bearer")).unwrap_err();
    assert!(why.starts_with("/nonexistent/bearer: "), "{why}");
}
