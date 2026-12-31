//! The tests of the role's pairs: their shapes, their tokens, the kept
//! file, the renewal, the rotation of the stop token, the tokens of one leg
//! and a key's share of the table.

use std::sync::atomic::AtomicU64;

use super::kept::is_pair_name;
use super::*;

/// A time of the tests, in ms since the epoch.
const NOW: u64 = 1_700_000_000_000;

/// The count of the draws of each test, so that two tables never draw the
/// same name, as a restart's table does not.
static DRAWS: AtomicU64 = AtomicU64::new(0);

/// Randomness of the tests: SHA-256 of a count, never the same twice.
fn draws() -> Random {
    Arc::new(|out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let n = DRAWS.fetch_add(1, Ordering::SeqCst);
            chunk.copy_from_slice(&digest(&n.to_string())[..chunk.len()]);
        }
        Ok(())
    })
}

/// A table in memory alone.
fn memory() -> Pairs {
    Pairs::new(draws())
}

/// A file of the tests: the text that the last write left.
#[derive(Clone, Default)]
struct Disk(Arc<Mutex<Option<Vec<u8>>>>);

impl Disk {
    fn text(&self) -> String {
        String::from_utf8(lock(&self.0).clone().unwrap_or_default()).unwrap()
    }

    /// The table that a start at `now` reads from this file.
    fn open(&self, now: u64) -> Pairs {
        let text = lock(&self.0).clone().map(|b| String::from_utf8(b).unwrap());
        let disk = self.0.clone();
        let keep: Keep = Arc::new(move |body: &[u8]| {
            *lock(&disk) = Some(body.to_vec());
            Ok(())
        });
        Pairs::open(draws(), text.as_deref(), keep, "pairs.json", now).unwrap()
    }
}

/// The sockets of a test: a node joined, or none.
#[derive(Default)]
struct Joined(bool);

impl Sockets for Joined {
    type Taken = bool;
    fn joined(&self) -> bool {
        self.0
    }
    fn room(&self) -> bool {
        self.0
    }
    fn take(&mut self) -> bool {
        core::mem::take(&mut self.0)
    }
    fn close(node: bool, _: u16, _: &str) -> (bool, usize) {
        (node, 0)
    }
}

#[test]
fn a_pair_has_the_shapes_of_the_default_relays_and_takes_its_own_tokens_alone() {
    let pairs = memory();
    let made = pairs.make(1_000).unwrap();
    assert_eq!(made.name.len(), 34);
    assert!(is_pair_name(&made.name));
    for token in [&made.node, &made.connect, &made.stop] {
        assert_eq!(token.len(), 64);
        assert!(token.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_lowercase()), "{token:?}");
    }
    assert_eq!(made.expires_ms, 1_000 + LIFETIME_MS);
    assert!(pairs.find(&made.name, Role::Node, Some(&made.node), 2_000).is_some());
    assert!(pairs.find(&made.name, Role::Connect, Some(&made.node), 2_000).is_none(), "the node's token");
    assert!(pairs.find(&made.name, Role::Stop, None, 2_000).is_none(), "no token");
    assert!(pairs.find("p-other", Role::Node, Some(&made.node), 2_000).is_none());
    assert!(pairs.find(&made.name, Role::Node, Some(&made.node), made.expires_ms).is_none(), "expired");
    assert!(pairs.is_empty(), "an expired pair is forgotten");
}

#[test]
fn a_carriers_pair_never_expires_has_no_cap_and_takes_no_token() {
    let pair: Pair = Pair::carried("carrier");
    assert_eq!((pair.expires_ms(), pair.session_bytes), (u64::MAX, u64::MAX));
    for role in [Role::Node, Role::Connect, Role::Stop] {
        assert!(!pair.takes(role, ""), "{role:?}");
    }
    let pairs = memory();
    let made = pairs.make(1_000).unwrap();
    let found = pairs.find(&made.name, Role::Connect, Some(&made.connect), 2_000).unwrap();
    let of_the_contract = LIMITS.max_reverse_session_bytes;
    assert_eq!((found.session_bytes, pairs.session_bytes()), (of_the_contract, of_the_contract));
}

/// The cap that the owner sets holds for a pair of the kept file, and for a
/// pair made after it.
#[test]
fn the_cap_of_a_session_holds_for_each_pair_of_the_table() {
    let disk = Disk::default();
    let before = disk.open(NOW).make(NOW).unwrap();
    let pairs = disk.open(NOW).with_session_bytes(8 << 20);
    let after = pairs.make(NOW).unwrap();
    assert_eq!(pairs.session_bytes(), 8 << 20);
    for made in [&before, &after] {
        let found = pairs.find(&made.name, Role::Connect, Some(&made.connect), NOW).expect("the pair");
        assert_eq!(found.session_bytes, 8 << 20);
    }
}

/// A pair that ends closes its sockets, and gives its place to the next one.
#[test]
fn a_pair_that_ends_closes_its_sockets() {
    let pairs: Pairs<Joined> = Pairs::new(draws()).with_room(1);
    let made = pairs.make(NOW).unwrap();
    let pair = pairs.named(&made.name).unwrap();
    pair.lock().sockets = Joined(true);
    assert_eq!(pairs.make(made.expires_ms - 1).err(), Some(NotMade::Full));
    assert!(pair.lock().sockets.joined());
    pairs.make(made.expires_ms).unwrap();
    let state = pair.lock();
    assert!(state.ended && !state.sockets.joined() && pairs.named(&made.name).is_none());
}

/// A renewal moves the expiry to 72 h after it, never back, and
/// keeps each token: the connect token works past the old expiry.
#[test]
fn a_renewal_moves_the_expiry_and_keeps_the_tokens() {
    let pairs = memory();
    let made = pairs.make(1_000).unwrap();
    let later = made.expires_ms - 60_000;
    assert_eq!(pairs.renew(&made.name, later), Ok(Some(later + LIFETIME_MS)));
    let past = made.expires_ms + 1;
    let found = pairs.find(&made.name, Role::Connect, Some(&made.connect), past);
    assert_eq!(found.map(|p| p.expires_ms()), Some(later + LIFETIME_MS), "the same connect token, past the old end");
    // Never less than it was: a renewal that a clock behind sends.
    assert_eq!(pairs.renew(&made.name, 2_000), Ok(Some(later + LIFETIME_MS)));
    assert_eq!(pairs.renew("p-other", 2_000), Ok(None), "no such pair");
    pairs.end(&made.name, 1001, "operator stopped reverse relay");
    assert_eq!(pairs.renew(&made.name, 2_000), Ok(None), "a stopped pair stays stopped");
}

/// A pair of `once`: its connect token takes one upgrade, then
/// neither an upgrade nor the status; its node's and its stop token stay;
/// a pair of before takes each upgrade.
#[test]
fn a_connect_token_of_once_takes_one_upgrade_alone() {
    let pairs = memory();
    let made = pairs.make_with(1_000, true).unwrap();
    assert!(made.once);
    let pair = pairs.find(&made.name, Role::Connect, Some(&made.connect), 2_000).unwrap();
    assert!(pairs.spend_connect(&pair), "the first upgrade");
    assert!(!pairs.spend_connect(&pair), "a second upgrade that found the pair before the first took it");
    assert!(pairs.find(&made.name, Role::Connect, Some(&made.connect), 2_000).is_none(), "the token after its use");
    assert!(pairs.find(&made.name, Role::Node, Some(&made.node), 2_000).is_some(), "the node's token stays");
    assert!(pairs.find(&made.name, Role::Stop, Some(&made.stop), 2_000).is_some(), "the stop token stays");
    let plain = pairs.make(1_000).unwrap();
    let pair = pairs.find(&plain.name, Role::Connect, Some(&plain.connect), 2_000).unwrap();
    assert!(!plain.once && pairs.spend_connect(&pair) && pairs.spend_connect(&pair), "a pair of before");
}

/// The use of a token of `once` is kept in the file: a restart does not
/// give it a second.
#[test]
fn a_spent_connect_token_stays_spent_after_a_restart() {
    let disk = Disk::default();
    let now = NOW;
    let pairs = disk.open(NOW);
    let made = pairs.make_with(now, true).unwrap();
    let pair = pairs.find(&made.name, Role::Connect, Some(&made.connect), now).unwrap();
    assert!(pairs.spend_connect(&pair));
    let text = disk.text();
    assert!(text.contains("\"spent\":true") && !text.contains(&made.connect), "{text}");
    let again = disk.open(NOW);
    assert!(again.find(&made.name, Role::Connect, Some(&made.connect), now).is_none(), "after a restart");
    assert!(again.find(&made.name, Role::Node, Some(&made.node), now).is_some());
}

#[test]
fn the_file_keeps_digests_and_no_token() {
    let disk = Disk::default();
    let made = disk.open(NOW).make(NOW).unwrap();
    let text = disk.text();
    assert!(text.contains(&made.name) && !text.contains(&made.node) && !text.contains(&made.stop), "{text}");
    let again = disk.open(NOW);
    let now = NOW;
    assert!(again.find(&made.name, Role::Connect, Some(&made.connect), now).is_some(), "after a restart");
    // A renewal is kept in the file, for the next restart.
    let renewed = again.renew(&made.name, now + 1_000).unwrap().unwrap();
    let kept = disk.open(NOW);
    let found = kept.find(&made.name, Role::Connect, Some(&made.connect), now).map(|p| p.expires_ms());
    assert_eq!(found, Some(renewed), "the renewed expiry, after a restart");
    again.end(&made.name, 1001, "operator stopped reverse relay");
    assert!(disk.open(NOW).is_empty(), "a stopped pair leaves the file");
}

/// A rotation is kept in the file, so that after a restart the stop
/// token before it and the one to come both take, until the first use of
/// the new one ends the old; the file holds their digests alone.
#[test]
fn a_rotation_is_kept_and_the_first_use_of_the_new_stop_token_ends_the_old() {
    let disk = Disk::default();
    let now = NOW;
    let pairs = disk.open(NOW);
    let made = pairs.make(now).unwrap();
    let next = "e".repeat(64);
    assert_eq!(pairs.rotate(&made.name, digest(&next), now), Ok(Some(())));
    let text = disk.text();
    assert!(text.contains(&hex(&digest(&next))) && !text.contains(&next) && !text.contains(&made.stop), "{text}");
    let again = disk.open(NOW);
    let stop = |pairs: &Pairs, token: &str| pairs.find(&made.name, Role::Stop, Some(token), now).is_some();
    assert!(stop(&again, made.stop.as_str()), "the one before, after a restart");
    assert!(stop(&again, next.as_str()), "the new one's first use");
    assert!(!stop(&again, made.stop.as_str()), "the one before, after it");
    assert_eq!(again.rotate(&made.name, digest(&next), now), Ok(Some(())), "a rotation to itself keeps the use");
    let kept = disk.open(NOW);
    assert!(!stop(&kept, made.stop.as_str()) && stop(&kept, next.as_str()), "after a second restart");
    assert_eq!(kept.rotate("p-other", digest(&next), now), Ok(None), "no such pair");
}

/// A pair keeps [`MAX_LEGS`] tokens of one leg, the ones that end
/// first going; one is taken only with a node joined, once, and a spent one
/// is never registered again.
#[test]
fn the_tokens_of_one_leg_are_bounded_and_a_spent_one_stays_spent() {
    let pairs: Pairs<Joined> = Pairs::new(draws());
    let made = pairs.make(1_000).unwrap();
    let pair = pairs.find(&made.name, Role::Node, Some(&made.node), 2_000).unwrap();
    let token = |n: u64| format!("{n:064}");
    for n in 0..MAX_LEGS as u64 + 10 {
        assert!(pair.register_leg(&hex(&digest(&token(n))), 10_000 + n, 2_000));
    }
    assert!(!pair.register_leg("not 64 hex digits", 10_000, 2_000));
    assert_eq!(pair.legs(), MAX_LEGS);
    assert!(pairs.find_leg(&made.name, Some(token(0).as_str()), 2_000).is_none(), "the first to end went");
    let last = token(MAX_LEGS as u64 + 9);
    let (found, leg) = pairs.find_leg(&made.name, Some(last.as_str()), 2_000).expect("the last one registered");
    assert_eq!(pairs.spend_leg(&found, &leg, 2_000), Leg::NoNode, "no node is joined: nothing is taken");
    pair.lock().sockets = Joined(true);
    assert_eq!(pairs.spend_leg(&found, &leg, 2_000), Leg::Taken);
    assert_eq!(pairs.spend_leg(&found, &leg, 2_000), Leg::Refused, "once");
    assert!(pair.register_leg(&hex(&leg), 20_000, 3_000));
    assert!(pairs.find_leg(&made.name, Some(last.as_str()), 3_000).is_none(), "a spent token, registered again");
    assert!(pair.register_leg(&hex(&digest(&token(20))), 0, 3_000), "a withdrawal");
    assert!(pairs.find_leg(&made.name, Some(token(20).as_str()), 3_000).is_none(), "a withdrawn token");
    assert!(pairs.find_leg(&made.name, Some(token(21).as_str()), 30_000).is_none(), "past its end");
}

/// The key of `seed`, among `keys` keys that the role mints for.
fn asker(seed: u8, keys: usize) -> Asker {
    Asker { key: format!("SHA256:the-key-of-seed-{seed}"), keys }
}

/// The pairs that `asker` makes at `now` until one is refused: their names,
/// and why the next was not made. The table's own bound ends it.
fn until_refused(pairs: &Pairs, asker: Option<&Asker>, now: u64) -> (Vec<String>, NotMade) {
    let mut names = Vec::new();
    loop {
        match pairs.make_for(now, false, asker) {
            Ok(made) => names.push(made.name),
            Err(why) => return (names, why),
        }
    }
}

#[test]
fn the_reserve_is_half_the_table_in_equal_parts_and_the_whole_for_a_key_alone() {
    assert_eq!((reserve(16, 4), reserve(4096, 3), reserve(8, 100)), (2, 682, 1));
    assert_eq!((reserve(16, 1), reserve(16, 0)), (16, 16), "a key alone, and a role that cannot count its keys");
    assert_eq!(memory().room(), MAX_PAIRS);
}

/// Three keys of four that pair in turns, as fast as they can: each meets
/// its share, and the fourth still finds its reserve, then the full table.
#[test]
fn greedy_keys_leave_each_other_key_its_reserve() {
    let pairs = memory().with_room(16);
    let greedy: Vec<Asker> = (1..=3).map(|seed| asker(seed, 4)).collect();
    let mut refused: Vec<Option<NotMade>> = vec![None; greedy.len()];
    while refused.iter().any(Option::is_none) {
        for (n, key) in greedy.iter().enumerate() {
            if refused[n].is_none() {
                refused[n] = pairs.make_for(1_000, false, Some(key)).err();
            }
        }
    }
    for why in &refused {
        assert!(matches!(why, Some(NotMade::Share { share: 2, .. })), "{refused:?}");
    }
    assert_eq!(pairs.len(), 14, "the last key's reserve stays free");
    let (last, why) = until_refused(&pairs, Some(&asker(4, 4)), 1_000);
    assert_eq!((last.len(), why), (2, NotMade::Full), "the last key's reserve, then the table's own bound");
}

/// A busy key among idle ones borrows past its reserve, up to the places
/// that the others' reserves hold; each other key then finds its own. A key
/// alone takes the whole table. The refusal holds its own count and share.
#[test]
fn a_busy_key_borrows_past_its_reserve_and_a_key_alone_takes_the_whole_table() {
    let pairs = memory().with_room(16);
    let (busy, why) = until_refused(&pairs, Some(&asker(1, 4)), 1_000);
    assert_eq!((busy.len(), why), (10, NotMade::Share { holds: 10, share: 2 }), "past its reserve of 2");
    for seed in 2..=4 {
        let (own, _) = until_refused(&pairs, Some(&asker(seed, 4)), 1_000);
        assert_eq!(own.len(), 2, "the key of seed {seed} finds its reserve");
    }
    assert_eq!(pairs.len(), 16);
    let alone = memory().with_room(16);
    let (each, why) = until_refused(&alone, Some(&asker(1, 1)), 1_000);
    assert_eq!((each.len(), why), (16, NotMade::Full), "a key alone takes each place");
}

/// A pair that ends, or expires, gives its place back to its key; a renewal
/// keeps its maker.
#[test]
fn an_ended_or_expired_pair_returns_its_place_to_its_key() {
    let pairs = memory().with_room(8);
    let key = asker(1, 2);
    let (held, why) = until_refused(&pairs, Some(&key), 1_000);
    assert_eq!((held.len(), why), (6, NotMade::Share { holds: 6, share: 2 }));
    assert_eq!(pairs.renew(&held[0], 2_000), Ok(Some(2_000 + LIFETIME_MS)));
    let refused = pairs.make_for(2_000, false, Some(&key)).err();
    assert_eq!(refused, Some(NotMade::Share { holds: 6, share: 2 }), "a renewal keeps its maker");
    pairs.end(&held[1], 1001, "operator stopped reverse relay");
    let (again, _) = until_refused(&pairs, Some(&key), 2_000);
    assert_eq!(again.len(), 1, "the place of the stopped pair");
    // Each pair made at 1 000 has expired; the renewed one holds on.
    let later = 1_000 + LIFETIME_MS + 1;
    let (after, why) = until_refused(&pairs, Some(&key), later);
    assert_eq!((after.len(), why), (4, NotMade::Share { holds: 6, share: 2 }), "the places of the expired pairs");
}

/// A role for anyone counts no key, and its pairs count against none: a key
/// that comes later meets its share by its own count alone.
#[test]
fn a_pair_of_no_key_counts_against_none() {
    let pairs = memory().with_room(16);
    for _ in 0..6 {
        pairs.make(1_000).unwrap();
    }
    let (own, why) = until_refused(&pairs, Some(&asker(1, 4)), 1_000);
    assert_eq!((own.len(), why), (4, NotMade::Share { holds: 4, share: 2 }), "its own 4, not the table's 10");
    let anyone = memory().with_room(16);
    let (each, why) = until_refused(&anyone, None, 1_000);
    assert_eq!((each.len(), why), (16, NotMade::Full), "a role for anyone");
}

/// A file of before, with no maker, reads, and its pair counts against no
/// key; a pair's maker is kept, and comes back from a restart.
#[test]
fn a_file_of_before_reads_and_a_maker_comes_back_after_a_restart() {
    let disk = Disk::default();
    let now = NOW;
    let before = serde_json::json!({ "pairs": [{
        "name": format!("p-{}", "a".repeat(32)), "expires": now + LIFETIME_MS,
        "node": hex(&digest("n")), "connect": hex(&digest("c")), "stop": hex(&digest("s")),
    }]});
    *lock(&disk.0) = Some(before.to_string().into_bytes());
    let pairs = disk.open(NOW).with_room(4);
    assert_eq!(pairs.len(), 1, "the pair of before");
    let key = asker(1, 2);
    let (made, why) = until_refused(&pairs, Some(&key), now);
    assert_eq!((made.len(), why), (2, NotMade::Share { holds: 2, share: 1 }), "the pair of before is no key's");
    let text = disk.text();
    assert_eq!(text.matches(&format!("\"maker\":\"{}\"", key.key)).count(), 2, "{text}");
    let again = disk.open(NOW).with_room(4);
    let past = Some(NotMade::Share { holds: 2, share: 1 });
    assert_eq!(again.make_for(now, false, Some(&key)).err(), past, "its count, after a restart");
    // A renewal keeps the maker in the file too.
    assert!(again.renew(&made[0], now + 1_000).unwrap().is_some());
    let renewed = disk.open(NOW).with_room(4);
    assert_eq!(renewed.make_for(now, false, Some(&key)).err(), past, "its count, after a renewal and a restart");
    assert!(renewed.make_for(now, false, Some(&asker(2, 2))).is_ok(), "the other key's reserve");
}

/// A file of more pairs than a file of the cache holds (64 KiB, some 200
/// pairs) is read again after a restart, each pair in it.
#[test]
fn a_file_larger_than_a_file_of_the_cache_is_read_again() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let made: Vec<_> = (0..400).map(|_| pairs.make(NOW).unwrap()).collect();
    let size = disk.text().len();
    assert!(size > 64 * 1024 && size as u64 <= FILE_MOST, "the file holds {size} bytes");
    let again = disk.open(NOW);
    for pair in [&made[0], &made[399]] {
        assert!(again.find(&pair.name, Role::Connect, Some(&pair.connect), NOW).is_some(), "{}", pair.name);
    }
}

/// A pair that its file did not take is no pair; a file that does not
/// read stops the start.
#[test]
fn a_pair_that_its_file_did_not_take_is_no_pair() {
    let keep: Keep = Arc::new(|_: &[u8]| Err("pairs.json: no space".to_string()));
    let pairs: Pairs = Pairs::open(draws(), None, keep, "pairs.json", NOW).unwrap();
    assert_eq!(pairs.make(NOW).err(), Some(NotMade::Failed("pairs.json: no space".into())));
    assert!(pairs.is_empty());
    let keep: Keep = Arc::new(|_: &[u8]| Ok(()));
    let cut = Pairs::<()>::open(draws(), Some("{\"pairs\":["), keep.clone(), "pairs.json", NOW);
    assert!(cut.err().is_some_and(|why| why.starts_with("pairs.json: not a file of pairs")));
    let bad =
        serde_json::json!({ "pairs": [{ "name": "-x", "expires": NOW + 1, "node": "", "connect": "", "stop": "" }] });
    assert!(Pairs::<()>::open(draws(), Some(&bad.to_string()), keep, "pairs.json", NOW).is_err());
}

/// The end of a pair ends its sockets, and a planned stop holds the joins
/// for as long as its guard lives.
#[test]
fn an_end_takes_the_sockets_and_a_stop_holds_the_joins() {
    let pairs: Pairs<Joined> = Pairs::new(draws());
    let made = pairs.make(NOW).unwrap();
    let pair = pairs.find(&made.name, Role::Node, Some(&made.node), NOW).unwrap();
    pair.lock().sockets = Joined(true);
    assert_eq!(pairs.end(&made.name, 1001, "operator stopped reverse relay"), Some((true, 0)));
    assert!(pair.lock().ended && !pair.lock().sockets.0);
    assert_eq!(pairs.end(&made.name, 1001, "again"), None);
    let held = pairs.hold_joins();
    assert!(pairs.stopping());
    drop(held);
    assert!(!pairs.stopping());
}

#[test]
fn a_key_with_no_pair_or_no_node_gets_no_leg() {
    let pairs: Pairs<Joined> = Pairs::new(draws());
    let key = "SHA256:the-key-of-seed-7";
    assert_eq!(pairs.draw_leg(key, 1_000), Err(NoLeg::NoPair));
    let made = pairs.make_for(1_000, false, Some(&Asker { key: key.into(), keys: 1 })).expect("a pair");
    // Its node never joined: a token would wait for nobody.
    assert_eq!(pairs.draw_leg(key, 1_000), Err(NoLeg::NoPair));
    let pair = pairs.named(&made.name).unwrap();
    pair.lock().sockets = Joined(true);
    let (name, token, ends) = pairs.draw_leg(key, 1_000).expect("a leg");
    assert_eq!((name, token.len(), ends), (made.name.clone(), 64, 1_000 + LEG_LIFE_MS));
    let (found, leg) = pairs.find_leg(&made.name, Some(&token), 2_000).expect("registered");
    assert_eq!(pairs.spend_leg(&found, &leg, 2_000), Leg::Taken);
}
