//! The tests of the tokens of one leg (podssh T-615), in a file of their own
//! so that `legs.rs` stays short.

use super::*;

/// Whether a string has the shape of a relay token: 8 to 4096 printable
/// ASCII characters and no whitespace (it goes into an HTTP header). The
/// rule of podssh's `cache::valid_token`, which goes to pod-relay.
fn valid_token(token: &str) -> bool {
    (8..=4096).contains(&token.len()) && token.bytes().all(|b| b.is_ascii_graphic())
}

/// A sink of frames that keeps each one, as JSON.
fn sink() -> (Frames, Arc<Mutex<Vec<serde_json::Value>>>) {
    let kept: Arc<Mutex<Vec<serde_json::Value>>> = Arc::default();
    let into = kept.clone();
    let frames: Frames = Arc::new(move |text: String| into.lock().unwrap().push(serde_json::from_str(&text).unwrap()));
    (frames, kept)
}

/// The digests that `frames` registered (an end ahead) and withdrew (an end
/// of 0), in order.
fn split(frames: &[serde_json::Value]) -> (Vec<String>, Vec<String>) {
    let now = now_ms();
    let (mut registered, mut withdrawn) = (Vec::new(), Vec::new());
    for f in frames {
        assert_eq!(f["type"], "token", "{f}");
        let digest = f["digest"].as_str().unwrap().to_string();
        match f["expires"].as_u64().unwrap() {
            0 => withdrawn.push(digest),
            end => {
                assert!(end > now + LIFE_MS - 60_000, "a registration ends a day ahead: {f}");
                registered.push(digest);
            }
        }
    }
    (registered, withdrawn)
}

fn digests(seed: &[u8; 32], legs: std::ops::RangeInclusive<u64>) -> Vec<String> {
    legs.map(|index| hex(&digest(&token(seed, index)))).collect()
}

#[test]
fn a_token_is_64_hex_digits_of_its_seed_and_its_leg() {
    let (seed, other) = ([7u8; 32], [8u8; 32]);
    let first = token(&seed, 1);
    assert_eq!(first.len(), 64);
    assert!(first.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()), "{}", first.as_str());
    assert_eq!(token(&seed, 1), first, "the same seed and leg, the same token");
    assert_ne!(token(&seed, 2), first, "another leg");
    assert_ne!(token(&other, 1), first, "another seed");
    assert!(valid_token(&first), "the shape that a relay token has");
    assert_eq!(unhex(&hex(&digest(&first))), Some(digest(&first)));
    assert_eq!(unhex("not hex"), None);
}

#[test]
fn a_seed_is_given_only_with_a_socket_that_registers_and_its_window_goes_first() {
    let leases = Arc::new(Leases::default());
    assert!(leases.issue().is_none(), "no socket of a role that registers tokens");
    let (frames, kept) = sink();
    leases.attach(Some(frames));
    let lease = leases.issue().expect("a seed");
    let (registered, withdrawn) = split(&kept.lock().unwrap());
    assert_eq!(registered, digests(lease.seed(), 1..=WINDOW), "the window of its first legs");
    assert!(withdrawn.is_empty());
    assert_eq!(leases.held(), 1);
    leases.attach(None);
    assert!(leases.issue().is_none(), "the socket ended");
}

#[test]
fn a_spent_token_moves_the_window_past_it() {
    let leases = Arc::new(Leases::default());
    let (frames, kept) = sink();
    leases.attach(Some(frames));
    let lease = leases.issue().expect("a seed");
    let seed = *lease.seed();
    kept.lock().unwrap().clear();
    // Leg 1 failed before the role's answer, and leg 2 took its token.
    leases.spent(&hex(&digest(&token(&seed, 2))));
    let (registered, withdrawn) = split(&kept.lock().unwrap());
    assert_eq!(withdrawn, digests(&seed, 1..=1), "leg 1 is one that no leg takes any more");
    assert_eq!(registered, digests(&seed, 3..=2 + WINDOW), "the window after leg 2");
    kept.lock().unwrap().clear();
    leases.spent(&hex(&digest(&token(&seed, 2))));
    leases.spent(&hex(&[0u8; 32]));
    leases.spent("not hex");
    assert!(kept.lock().unwrap().is_empty(), "a token spent before, or never given, moves nothing");
}

#[test]
fn an_ended_session_withdraws_its_window_and_a_new_socket_registers_each_again() {
    let leases = Arc::new(Leases::default());
    let (frames, kept) = sink();
    leases.attach(Some(frames));
    let (first, second) = (leases.issue().unwrap(), leases.issue().unwrap());
    let seed = *second.seed();
    let (again, kept_again) = sink();
    leases.attach(Some(again));
    let (registered, _) = split(&kept_again.lock().unwrap());
    assert_eq!(registered.len(), 2 * WINDOW as usize, "each window, on the new socket");
    kept_again.lock().unwrap().clear();
    drop(second);
    let (registered, withdrawn) = split(&kept_again.lock().unwrap());
    assert_eq!((registered.len(), withdrawn), (0, digests(&seed, 1..=WINDOW)));
    assert_eq!(leases.held(), 1);
    drop(first);
    assert_eq!(leases.held(), 0);
    assert_eq!(kept.lock().unwrap().len(), 2 * WINDOW as usize, "the old socket got nothing after it ended");
}

/// A session that ends while the node has no socket, as one that a handover
/// brought and the door refused: the next socket withdraws its tokens, once.
#[test]
fn a_session_that_ended_with_no_socket_withdraws_its_window_on_the_next_one() {
    let leases = Arc::new(Leases::default());
    let (stays, seed) = ([5u8; 32], [6u8; 32]);
    let _stays = leases.restore(stays, 1);
    drop(leases.restore(seed, 3));
    let (frames, kept) = sink();
    leases.attach(Some(frames));
    let (registered, withdrawn) = split(&kept.lock().unwrap());
    assert_eq!(withdrawn, digests(&seed, 3..=2 + WINDOW));
    assert_eq!(registered, digests(&stays, 1..=WINDOW));
    let (frames, kept) = sink();
    leases.attach(Some(frames));
    assert!(split(&kept.lock().unwrap()).1.is_empty(), "withdrawn on each socket");
}

#[test]
fn a_taker_goes_leg_by_leg_and_after_its_refusals_takes_the_pair_s() {
    let taker = Taker::default();
    assert!(matches!(taker.pick(), Pick::Pair), "no seed: the pair's token");
    let seed = [3u8; 32];
    taker.give(seed);
    taker.give([4u8; 32]);
    assert!(taker.holds());
    let leg = |want: u64| match taker.pick() {
        Pick::Leg(index, token) => {
            assert_eq!(index, want);
            assert_eq!(token, super::token(&seed, want), "the first seed stays");
        }
        Pick::Pair => panic!("the pair's token where leg {want} was due"),
    };
    leg(1);
    taker.upgraded(1);
    leg(2);
    taker.upgraded(1);
    leg(2);
    // Once refused: the role may have restarted; twice: the next one.
    taker.refused(2);
    leg(2);
    taker.refused(2);
    leg(3);
    for _ in 2..2 * WINDOW {
        let Pick::Leg(index, _) = taker.pick() else { panic!("a token while the refusals are fewer") };
        taker.refused(index);
    }
    assert!(matches!(taker.pick(), Pick::Pair), "twice the window refused in a row: the pair's");
    assert_eq!(taker.token_at(5), Some(super::token(&seed, 5)));
}

#[test]
fn only_a_true_of_its_field_is_an_offer() {
    let read = |text: &str| -> serde_json::Map<String, serde_json::Value> { serde_json::from_str(text).unwrap() };
    assert!(offered(&read(r#"{"legTokens":true}"#)));
    for text in
        [r#"{}"#, r#"{"legTokens":false}"#, r#"{"legTokens":"true"}"#, r#"{"legTokens":1}"#, r#"{"legtokens":true}"#]
    {
        assert!(!offered(&read(text)), "{text}");
    }
}

#[tokio::test]
async fn a_session_has_its_taker_inside_during_alone() {
    assert!(current().is_none());
    let inside = during(async {
        let taker = current().expect("a taker inside");
        taker.give([1u8; 32]);
        current().expect("the same taker").holds()
    })
    .await;
    assert!(inside, "the same taker for the whole session");
    assert!(current().is_none());
}

/// The digests of the tokens of `legs` at the role of `scope`.
fn digests_at(seed: &[u8; 32], legs: std::ops::RangeInclusive<u64>, scope: &str) -> Vec<String> {
    legs.map(|index| hex(&digest(&token_at(seed, index, scope)))).collect()
}

#[test]
fn each_relay_registers_its_own_tokens_and_an_upgrade_at_one_moves_them_all() {
    let leases = Arc::new(Leases::default());
    let ((a, at_a), (b, at_b)) = (sink(), sink());
    let (scope_a, scope_b) = (leases.scope("a"), leases.scope("b"));
    assert!(leases.issue().is_none(), "a scope with no socket gives no seed");
    scope_a.attach(Some(a));
    let lease = leases.issue().expect("one relay is enough");
    scope_b.attach(Some(b));
    let seed = *lease.seed();
    assert_eq!(split(&at_a.lock().unwrap()).0, digests_at(&seed, 1..=WINDOW, "a"));
    assert_eq!(split(&at_b.lock().unwrap()).0, digests_at(&seed, 1..=WINDOW, "b"));
    let taker = Taker::default();
    taker.give(seed);
    let key = |scope: &str| match taker.pick_at(scope) {
        Pick::Leg(1, key) => hex(&digest(&key)),
        _ => panic!("no first token"),
    };
    assert!(key("a") != key("b") && key("a") != digests(&seed, 1..=1)[0], "a token of one role alone");
    [&at_a, &at_b].iter().for_each(|kept| kept.lock().unwrap().clear());
    leases.spent(&key("a"));
    for (kept, scope, withdrawn) in [(&at_a, "a", vec![]), (&at_b, "b", vec![key("b")])] {
        let next = digests_at(&seed, 2..=1 + WINDOW, scope);
        assert_eq!(split(&kept.lock().unwrap()), (next, withdrawn), "{scope}");
    }
    leases.spent(&key("b"));
    drop(lease);
    for (kept, scope) in [(&at_a, "a"), (&at_b, "b")] {
        let all = split(&kept.lock().unwrap()).1;
        assert!(all.ends_with(&digests_at(&seed, 2..=1 + WINDOW, scope)), "{scope}: {all:?}");
    }
}

/// Each relay has the withdrawals of its own time with no socket, and hears no
/// other's: of the sessions that ended, and of the legs that went by another.
#[test]
fn each_relay_hears_its_own_withdrawals_when_it_comes_back() {
    let leases = Arc::new(Leases::default());
    let (scope_a, scope_b) = (leases.scope("a"), leases.scope("b"));
    scope_a.attach(Some(sink().0));
    scope_b.attach(Some(sink().0));
    let (ended, moved) = (leases.issue().unwrap(), leases.issue().unwrap());
    let (gone, seed) = (*ended.seed(), *moved.seed());
    scope_b.attach(None);
    let late = leases.issue().unwrap();
    let never = *late.seed();
    leases.spent(&digests_at(&seed, 2..=2, "a")[0]);
    drop((ended, late));
    let (b, at_b) = sink();
    scope_b.attach(Some(b));
    let (registered, withdrawn) = split(&at_b.lock().unwrap());
    let mut want = digests_at(&gone, 1..=WINDOW, "b");
    want.extend(digests_at(&seed, 1..=2, "b"));
    assert_eq!(withdrawn, want);
    assert!(!withdrawn.contains(&digests_at(&never, 1..=1, "b")[0]), "a session that the relay never had");
    assert_eq!(registered, digests_at(&seed, 3..=2 + WINDOW, "b"));
    let (a, at_a) = sink();
    scope_a.attach(Some(a));
    assert!(split(&at_a.lock().unwrap()).1.is_empty(), "the other relay lost nothing");
}

/// A relay that never comes back costs no more than the sessions at its loss,
/// however many come and go over the others; one whose pair is over costs nothing.
#[test]
fn a_relay_that_never_comes_back_keeps_no_growing_list() {
    let leases = Arc::new(Leases::default());
    let (live, dead) = (leases.scope("live"), leases.scope("dead"));
    live.attach(Some(Arc::new(|_| {})));
    dead.attach(Some(Arc::new(|_| {})));
    let _stays = leases.issue().unwrap();
    let ends = leases.issue().unwrap();
    dead.attach(None);
    drop(ends);
    for _ in 0..1_000 {
        let lease = leases.issue().unwrap();
        dead.attach(None);
        drop(lease);
    }
    {
        let inner = lock(&leases.inner);
        let role = &inner.roles["dead"];
        assert_eq!((role.owed.len(), role.held.len()), (WINDOW as usize, 1));
        assert_eq!(inner.by_digest.len(), WINDOW as usize, "the live relay's");
    }
    for n in 0..100 {
        let pair = leases.scope(&format!("pair {n}"));
        pair.attach(Some(Arc::new(|_| {})));
        pair.attach(None);
    }
    drop(dead);
    let inner = lock(&leases.inner);
    assert_eq!((inner.roles.len(), inner.by_digest.len()), (1, WINDOW as usize));
}

/// A scope whose name a newer one took changes nothing, at its end too.
#[test]
fn a_late_scope_leaves_the_newer_one_of_its_name() {
    let leases = Arc::new(Leases::default());
    let old = leases.scope("a");
    old.attach(Some(sink().0));
    let lease = leases.issue().unwrap();
    let new = leases.scope("a");
    let (frames, kept) = sink();
    new.attach(Some(frames));
    old.attach(None);
    drop(old);
    kept.lock().unwrap().clear();
    let seed = *lease.seed();
    drop(lease);
    assert_eq!(split(&kept.lock().unwrap()).1, digests_at(&seed, 1..=WINDOW, "a"));
}

#[test]
fn a_replacement_scope_waits_for_its_own_socket() {
    let leases = Arc::new(Leases::default());
    let old = leases.scope("one");
    old.attach(Some(sink().0));
    let lease = leases.issue().unwrap();
    let seed = *lease.seed();
    let new = leases.scope("one");
    old.attach(None);
    drop(old);
    drop(lease);
    assert!(leases.issue().is_none());
    let (frames, kept) = sink();
    new.attach(Some(frames));
    assert_eq!(split(&kept.lock().unwrap()).1, digests_at(&seed, 1..=WINDOW, "one"));
}
