//! The tests of the renewal that a node does by itself, on a paused clock and
//! a relay of the test: the time of each request, the token, the lines and
//! the file.

use std::sync::Mutex;

use super::*;
use crate::pair::{parse, store_in_first};
use crate::relay::Relay;

/// A time of the tests, in ms since the epoch.
const NOW: i64 = 1_700_000_000_000;
const LIFE_MS: i64 = PAIR_LIFE_MS as i64;
const HOUR: Duration = Duration::from_secs(3600);

/// What the relay of a test answers to a token of a pair.
type Answers = Box<dyn Fn(&Pair, &str, i64) -> Result<Renewed, PairError> + Send + Sync>;

/// One request: when it came, the name of its pair and its token.
type Request = (Duration, String, String);

/// What a test sees of the renewal.
#[derive(Default)]
struct Seen {
    asked: Mutex<Vec<Request>>,
    said: Mutex<Vec<String>>,
    kept: Mutex<Vec<i64>>,
    steps: Mutex<Vec<Step>>,
}

struct Fake {
    started: Instant,
    seen: Arc<Seen>,
    answers: Answers,
    on: bool,
}

impl World for Fake {
    fn on(&self) -> bool {
        self.on
    }

    fn now_ms(&self) -> i64 {
        NOW + self.started.elapsed().as_millis() as i64
    }

    fn renew<'a>(&'a self, pair: &'a Pair, token: &'a str) -> BoxFuture<'a, Result<Renewed, PairError>> {
        let request = (self.started.elapsed(), pair.name.clone(), token.to_string());
        self.seen.asked.lock().unwrap().push(request);
        let answer = (self.answers)(pair, token, self.now_ms());
        Box::pin(async move { answer })
    }

    fn keep(&self, _: &Pair, ends_ms: i64) -> Result<(), PairError> {
        self.seen.kept.lock().unwrap().push(ends_ms);
        Ok(())
    }

    fn say(&self, line: String) {
        self.seen.said.lock().unwrap().push(line);
    }

    fn step(&self, step: Step) {
        self.seen.steps.lock().unwrap().push(step);
    }
}

fn relay() -> Relay {
    Relay { host: "relay.test".into(), port: 443 }
}

/// A made-up token of the test, which names its `role`.
fn token(role: &str) -> String {
    format!("testonly{}", role.repeat(56 / role.len()))
}

/// A whole pair `name` that ends at `ends_ms`.
fn pair(name: &str, ends_ms: i64) -> Pair {
    let body = serde_json::json!({
        "name": name, "node_token": token("n"), "connect_token": token("c"), "stop_token": token("s"),
        "expires": ends_ms,
    });
    parse(&relay(), body.to_string().as_bytes(), ends_ms - LIFE_MS).expect("a pair of the test")
}

fn renewed(now_ms: i64) -> Result<Renewed, PairError> {
    Ok(Renewed::Until(now_ms + LIFE_MS))
}

fn forbidden() -> Result<Renewed, PairError> {
    Err(PairError::Forbidden { detail: ": reverse: forbidden".into(), once: false })
}

/// The renewal of `own` for `limit` of the paused clock, at a relay that
/// gives `answers`.
async fn run(
    own: &Own,
    limit: Duration,
    answers: impl Fn(&Pair, &str, i64) -> Result<Renewed, PairError> + Send + Sync + 'static,
) -> Arc<Seen> {
    let seen = Arc::new(Seen::default());
    let world = Fake { started: Instant::now(), seen: seen.clone(), answers: Box::new(answers), on: true };
    assert!(tokio::time::timeout(limit, own.keep(world)).await.is_err(), "the renewal never ends by itself");
    seen
}

fn joined(pair: &Pair) -> Own {
    let own = Own::default();
    own.joined(pair);
    own
}

/// The times of the requests of `seen`.
fn times(seen: &Seen) -> Vec<Duration> {
    seen.asked.lock().unwrap().iter().map(|(at, ..)| *at).collect()
}

#[tokio::test(start_paused = true)]
async fn a_node_renews_at_half_of_the_life_and_its_pair_never_ends() {
    let mut first = pair("p-1", NOW + LIFE_MS);
    let own = joined(&first);
    let seen = run(&own, 200 * HOUR, |_, _, now| renewed(now)).await;
    let times = times(&seen);
    assert!((5..=6).contains(&times.len()), "{times:?}");
    let mut before = Duration::ZERO;
    for at in &times {
        let waited = *at - before;
        assert!(waited > 32 * HOUR && waited <= 36 * HOUR + Duration::from_secs(1), "{waited:?} of {times:?}");
        before = *at;
    }
    assert!(seen.asked.lock().unwrap().iter().all(|(_, _, sent)| *sent == token("s")), "the stop token");
    assert!(seen.said.lock().unwrap().is_empty(), "a renewal that goes well says nothing");
    own.sync(&mut first);
    assert_eq!(Some(&first.expires_ms), seen.kept.lock().unwrap().last(), "the node and the file have the new end");
    assert!(first.expires_ms > NOW + 200 * HOUR.as_millis() as i64);
}

/// A pair past the half of its life is renewed within the short random wait.
#[tokio::test(start_paused = true)]
async fn an_old_pair_is_renewed_soon() {
    let own = joined(&pair("p-1", NOW + 10 * HOUR.as_millis() as i64));
    let seen = run(&own, HOUR, |_, _, now| renewed(now)).await;
    let times = times(&seen);
    assert!(times.len() == 1 && times[0] <= SPREAD, "{times:?}");
}

#[tokio::test(start_paused = true)]
async fn a_relay_that_renews_nothing_is_said_once_with_the_end() {
    let own = joined(&pair("p-1", NOW + LIFE_MS));
    let seen = run(&own, 80 * HOUR, |_, _, _| Ok(Renewed::NotServed)).await;
    let said = seen.said.lock().unwrap().clone();
    let end = pod_core::clock::utc_minutes(((NOW + LIFE_MS) / 1000) as u64);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].starts_with("the relay renews no pair; ") && said[0].contains(&end), "{said:?}");
    let times = times(&seen);
    assert!((2..=8).contains(&times.len()), "asked again now and then: {times:?}");
    assert!(times.iter().all(|at| *at < 72 * HOUR), "no request for a pair that ended: {times:?}");
}

#[tokio::test(start_paused = true)]
async fn a_failure_is_tried_again_with_no_storm_and_said_once() {
    let own = joined(&pair("p-1", NOW + LIFE_MS));
    let timed_out = || {
        let after = Duration::from_secs(20);
        Err(PairError::Connect(pod_ws::ConnectError::Timeout { step: "the HTTPS request", after }))
    };
    let seen = run(&own, 80 * HOUR, move |_, _, _| timed_out()).await;
    let times = times(&seen);
    assert!((30..160).contains(&times.len()), "{} requests", times.len());
    for two in times.windows(2) {
        assert!(two[1] - two[0] >= FAILED_LEAST, "{two:?}");
    }
    assert!(times.iter().all(|at| *at < 72 * HOUR), "no request for a pair that ended");
    let said = seen.said.lock().unwrap().clone();
    assert!(said.len() == 1 && said[0].starts_with("the pair is not renewed ("), "{said:?}");
    let steps = seen.steps.lock().unwrap();
    assert!(steps.iter().all(|step| matches!(step, Step::NotRenewed(_))), "{steps:?}");
    assert_eq!(steps.len(), times.len(), "a value for each failure");
}

/// The wait of a `429` is kept, and a success after a failure is said.
#[tokio::test(start_paused = true)]
async fn a_braked_renewal_waits_as_asked_and_then_says_that_it_went_well() {
    let own = joined(&pair("p-1", NOW + 10 * HOUR.as_millis() as i64));
    let count = Mutex::new(0);
    let seen = run(&own, 3 * HOUR, move |_, _, now| {
        let mut count = count.lock().unwrap();
        *count += 1;
        match *count {
            1 => Err(PairError::RateLimited { retry_after: Some("1800".into()), detail: String::new() }),
            _ => renewed(now),
        }
    })
    .await;
    let times = times(&seen);
    assert!(times.len() == 2 && times[1] - times[0] >= HOUR / 2, "{times:?}");
    let said = seen.said.lock().unwrap().clone();
    assert!(said.len() == 2 && said[1].starts_with("the pair is renewed; it ends at "), "{said:?}");
    let steps = seen.steps.lock().unwrap();
    assert!(matches!(&steps[..], [Step::NotRenewed(_), Step::Renewed(_)]), "{steps:?}");
}

/// The node token where the pair has no stop token, or where its owner
/// rotated it; never the connect token.
#[tokio::test(start_paused = true)]
async fn the_token_is_the_stop_token_or_the_node_token() {
    let given = Pair::for_node(relay(), "p-1", &token("n")).unwrap();
    let seen = run(&joined(&given), HOUR, |_, _, now| renewed(now)).await;
    let asked = seen.asked.lock().unwrap().clone();
    assert!(asked.len() == 1 && asked[0].2 == token("n"), "the end is not known, so it is asked at once");
    let own = joined(&pair("p-1", NOW + HOUR.as_millis() as i64));
    let seen = run(&own, HOUR / 2, |_, sent, now| if sent == token("s") { forbidden() } else { renewed(now) }).await;
    let sent: Vec<String> = seen.asked.lock().unwrap().iter().map(|(_, _, sent)| sent.clone()).collect();
    assert_eq!(sent, [token("s"), token("n")]);
    let seen = run(&joined(&given), HOUR, |_, _, _| forbidden()).await;
    let said = seen.said.lock().unwrap().clone();
    assert!(said.len() == 1 && said[0].contains("403") && !said[0].contains(&token("n")), "{said:?}");
}

/// The relay says at a renewal that the owner stopped the pair, to the node
/// token alone: the renewal ends with it, and says no line of a failure.
#[tokio::test(start_paused = true)]
async fn a_renewal_that_hears_of_a_stop_ends_the_node() {
    let own = joined(&pair("p-1", NOW + HOUR.as_millis() as i64));
    let seen = Arc::new(Seen::default());
    let answers: Answers = Box::new(|_, sent, _| match sent == token("n") {
        true => Err(PairError::Forbidden { detail: ": reverse: pair stopped".into(), once: false }),
        false => forbidden(),
    });
    let world = Fake { started: Instant::now(), seen: seen.clone(), answers, on: true };
    assert_eq!(tokio::time::timeout(HOUR, own.keep(world)).await, Ok(Stopped));
    assert_eq!(seen.asked.lock().unwrap().len(), 2, "each token once");
    assert!(seen.said.lock().unwrap().is_empty() && seen.steps.lock().unwrap().is_empty());
}

/// No request goes before the relay took the node, and a new pair of the node
/// takes the place of the one before.
#[tokio::test(start_paused = true)]
async fn the_renewal_waits_for_the_first_socket_and_follows_a_new_pair() {
    let own = Own::default();
    let pairs = async {
        tokio::time::sleep(HOUR).await;
        own.joined(&pair("p-1", NOW + LIFE_MS));
        tokio::time::sleep(HOUR).await;
        // A socket more of the same pair begins nothing anew.
        own.joined(&pair("p-1", NOW + LIFE_MS));
        tokio::time::sleep(HOUR).await;
        own.joined(&pair("p-2", NOW + 6 * HOUR.as_millis() as i64));
    };
    let (seen, ()) = tokio::join!(run(&own, 4 * HOUR, |_, _, now| renewed(now)), pairs);
    let asked = seen.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert!(asked[0].1 == "p-2" && asked[0].0 >= 3 * HOUR, "{asked:?}");
    let mut other = pair("p-1", NOW + LIFE_MS);
    own.sync(&mut other);
    assert_eq!(other.expires_ms, NOW + LIFE_MS, "the end of another pair");
}

/// The relay answers a pair of a fixed end with that same end: the node says
/// nothing and does not ask more and more often as the end comes near.
#[tokio::test(start_paused = true)]
async fn a_pair_of_a_fixed_end_is_asked_for_once() {
    let end = NOW + 5 * HOUR.as_millis() as i64;
    let own = joined(&pair("p-1", end));
    let seen = run(&own, 5 * HOUR, move |_, _, _| Ok(Renewed::Until(end))).await;
    assert_eq!(seen.asked.lock().unwrap().len(), 1);
    assert!(seen.said.lock().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_node_whose_caller_turned_the_renewal_off_asks_nothing() {
    let own = joined(&pair("p-1", NOW + HOUR.as_millis() as i64));
    let seen = Arc::new(Seen::default());
    let answers: Answers = Box::new(|_, _, now| renewed(now));
    let world = Fake { started: Instant::now(), seen: seen.clone(), answers, on: false };
    assert!(tokio::time::timeout(HOUR, own.keep(world)).await.is_err());
    assert!(seen.asked.lock().unwrap().is_empty());
}

/// The new end goes into the file of the label and into the file that the
/// caller named, with what each one has of the pair; a file of another pair
/// stays.
#[test]
fn the_new_end_goes_into_the_file_of_the_pair() {
    let dir = std::env::temp_dir().join(format!("pod-relay-renew-own-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    crate::cache::private_dir(&dir).unwrap();
    let dirs = [dir.clone()];
    let ctx = Context::new(crate::testing::way(), crate::cache::Cache::in_dirs(dirs.to_vec()));
    let held = pair("p-1", NOW + LIFE_MS);
    let rotated = token("r");
    store_in_first(&dirs, "lab", &held.with_stop(&rotated)).unwrap();
    let named = store_in_first(&dirs, "named", &held).unwrap();
    let trust = Trust::Default;
    let mut renewer = Renewer {
        ctx: &ctx,
        trust: &trust,
        timeout: Duration::from_secs(1),
        #[cfg(feature = "plain-ws")]
        wire: Wire::Tls,
        on: true,
        label: Some("lab".into()),
        file: Some(named.clone()),
        say: None,
        steps: Steps::default(),
        node: Arc::default(),
    };
    let ends_ms = NOW + 2 * LIFE_MS;
    renewer.keep(&held, ends_ms).unwrap();
    // The status of the node has it too.
    renewer.step(Step::Renewed(ends_ms));
    assert_eq!(renewer.node.pair_ends_ms(), Some(ends_ms));
    let kept = load(&ctx.cache, "lab").unwrap().unwrap();
    assert_eq!((kept.expires_ms, kept.stop_token()), (ends_ms, rotated.as_str()), "the rotated stop token stays");
    assert_eq!(read_file(&named).unwrap().expires_ms, ends_ms);
    store_in_first(&dirs, "lab", &pair("p-2", NOW + LIFE_MS)).unwrap();
    renewer.file = None;
    renewer.keep(&held, ends_ms + 1).unwrap();
    assert_eq!(load(&ctx.cache, "lab").unwrap().unwrap().expires_ms, NOW + LIFE_MS, "the file of another pair");
    std::fs::remove_dir_all(&dir).unwrap();
}
