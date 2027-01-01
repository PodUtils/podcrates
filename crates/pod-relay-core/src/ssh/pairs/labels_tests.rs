//! The tests of the labels: whose they are, their bounds, their end, an end
//! that no renewal moves, the file, and the tokens that an owner ended.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64};

use super::super::{FILE_MOST, Keep, LIFETIME_MS, Made, NotMade, Random, Role, digest};
use super::*;

const NOW: u64 = 1_700_000_000_000;
const ONE: Owner = Owner([1; 16]);
const TWO: Owner = Owner([2; 16]);

/// Randomness of a test: a count that never comes twice.
fn counted() -> Random {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    Arc::new(|out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let drawn = digest(&format!("labels {}", DRAWN.fetch_add(1, Ordering::SeqCst)));
            chunk.copy_from_slice(&drawn[..chunk.len()]);
        }
        Ok(())
    })
}

fn secrets() -> Vec<Secret> {
    vec![Secret::new(b"test-labels-secret-0123456789abcdef").unwrap()]
}

/// The file of a test, which can refuse a write.
#[derive(Clone, Default)]
struct Disk {
    text: Arc<Mutex<Option<String>>>,
    full: Arc<AtomicBool>,
}

impl Disk {
    fn open(&self, now: u64) -> Pairs {
        let (text, full) = (self.text.clone(), self.full.clone());
        let keep: Keep = Arc::new(move |body: &[u8]| {
            if full.load(Ordering::SeqCst) {
                return Err("no space".into());
            }
            *lock(&text) = Some(String::from_utf8(body.to_vec()).unwrap());
            Ok(())
        });
        let kept = lock(&self.text).clone();
        Pairs::open(counted(), kept.as_deref(), keep, "pairs.json", now).unwrap()
    }

    fn fill(&self, full: bool) {
        self.full.store(full, Ordering::SeqCst);
    }
}

fn wish(owner: Owner, label: &str) -> Wish {
    Wish { label: Some(Label::new(owner, label).unwrap()), ..Wish::default() }
}

fn made(pairs: &Pairs, owner: Owner, label: &str) -> Made {
    pairs.make_as(NOW, &wish(owner, label), None).unwrap()
}

fn names(pairs: &Pairs, owner: Owner, label: Option<&str>) -> Vec<String> {
    pairs.labelled(&owner, label, NOW).iter().map(|pair| pair.name.clone()).collect()
}

fn live(pairs: &Pairs, made: &Made, now: u64) -> bool {
    pairs.find(&made.name, Role::Node, Some(&made.node), now).is_some()
}

/// One label of two owners is two labels: neither lists nor ends the other's.
#[test]
fn a_label_is_its_owners_alone() {
    let pairs = Pairs::new(counted());
    let [a, b] = [(); 2].map(|()| made(&pairs, ONE, "lease-1"));
    let other = made(&pairs, ONE, "lease-2");
    let theirs = made(&pairs, TWO, "lease-1");
    let plain = pairs.make(NOW).unwrap();
    let mut both = vec![a.name.clone(), b.name.clone()];
    both.sort();
    assert_eq!(names(&pairs, ONE, Some("lease-1")), both);
    assert_eq!((names(&pairs, ONE, None).len(), names(&pairs, TWO, None).len()), (3, 1));
    let revoked = pairs.revoke(&ONE, "lease-1", NOW).unwrap();
    assert_eq!(revoked, Revoked { pairs: 2, nodes: 0, sessions: 0 });
    for (pair, lives) in [(&a, false), (&b, false), (&other, true), (&theirs, true), (&plain, true)] {
        assert_eq!(live(&pairs, pair, NOW), lives);
        assert_eq!(pairs.was_stopped(&pair.name, Some(&pair.node), NOW), !lives, "the mark of a stop");
    }
    assert_eq!(pairs.revoke(&ONE, "lease-1", NOW), Ok(Revoked::default()), "again");
}

#[test]
fn a_label_is_a_name_of_64_bytes_at_most() {
    for good in ["a", "env-0a", "0.x_y", &"a".repeat(64)] {
        assert!(Label::new(ONE, good).is_some(), "{good}");
    }
    for bad in ["", "-a", ".a", "A", "a/b", "a b", "a?b", "é", &"a".repeat(65)] {
        assert!(Label::new(ONE, bad).is_none(), "{bad}");
    }
}

/// At the bound of the label, then of the owner, one more pair is refused;
/// another label and another owner go on. A revoke and an end make room.
#[test]
fn a_label_and_an_owner_have_a_bound() {
    let pairs = Pairs::new(counted());
    for _ in 0..PER_LABEL {
        made(&pairs, ONE, "l-0");
    }
    let refused = |owner, label: &str| pairs.make_as(NOW, &wish(owner, label), None).err();
    assert_eq!(refused(ONE, "l-0"), Some(NotMade::Labelled { of: "label", most: PER_LABEL }));
    assert_eq!(refused(TWO, "l-0"), None);
    for n in PER_LABEL..PER_OWNER {
        made(&pairs, ONE, &format!("l-{}", n / PER_LABEL));
    }
    assert_eq!(refused(ONE, "l-new"), Some(NotMade::Labelled { of: "owner", most: PER_OWNER }));
    assert_eq!(refused(TWO, "l-new"), None);
    assert!(pairs.make(NOW).is_ok(), "a pair with no label");
    assert_eq!(pairs.revoke(&ONE, "l-0", NOW).unwrap().pairs, PER_LABEL);
    assert_eq!(refused(ONE, "l-0"), None, "the places of the revoked pairs");
    let later = NOW + LIFETIME_MS;
    assert!(pairs.make_as(later, &wish(ONE, "l-1"), None).is_ok(), "the places of the expired pairs");
}

/// No renewal moves an end that the maker asked for, with a label and with
/// none, also after a restart; it is no error, as each node renews its pair.
#[test]
fn a_renewal_does_not_move_a_fixed_end() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let life = Some(3_600_000);
    let fixed = pairs.make_as(NOW, &Wish { life_ms: life, ..Wish::default() }, None).unwrap();
    let labelled = pairs.make_as(NOW, &Wish { life_ms: life, ..wish(ONE, "l") }, None).unwrap();
    let plain = made(&pairs, ONE, "l");
    let end = NOW + 3_600_000;
    assert!(fixed.fixed && fixed.expires_ms == end && !plain.fixed);
    for pairs in [pairs, disk.open(NOW)] {
        for pair in [&fixed, &labelled] {
            assert_eq!(pairs.renew(&pair.name, end - 1), Ok(Some(end)));
            assert!(live(&pairs, pair, end - 1));
        }
        assert_eq!(pairs.renew(&plain.name, end - 1), Ok(Some(end - 1 + LIFETIME_MS)));
    }
    let pairs = disk.open(NOW);
    assert!(!live(&pairs, &fixed, end) && live(&pairs, &plain, end));
    let long = pairs.make_as(NOW, &Wish { life_ms: Some(u64::MAX), ..Wish::default() }, None).unwrap();
    assert_eq!(long.expires_ms, NOW + LIFETIME_MS, "never past the contract's life");
}

/// A restart keeps the label, its owner and the end; the file has no token.
#[test]
fn a_restart_keeps_the_labels() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let (a, b) = (made(&pairs, ONE, "lease-1"), made(&pairs, TWO, "lease-1"));
    let again = disk.open(NOW + 1);
    assert_eq!(names(&again, ONE, Some("lease-1")), std::slice::from_ref(&a.name));
    assert_eq!(again.labelled(&TWO, None, NOW)[0].label(), Label::new(TWO, "lease-1").as_ref());
    assert_eq!(again.revoke(&ONE, "lease-1", NOW + 1).unwrap().pairs, 1);
    let last = disk.open(NOW + 2);
    assert!(!live(&last, &a, NOW + 2) && live(&last, &b, NOW + 2));
    let text = lock(&disk.text).clone().unwrap();
    assert!(!text.contains(&b.node) && !text.contains(&b.stop), "{text}");
}

/// A file that takes no write: the pairs end here and the caller hears of it;
/// the next call writes, also with no pair left, and a restart has none.
#[test]
fn a_revoke_that_is_not_written_is_said_and_written_at_the_next_call() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let pair = made(&pairs, ONE, "l");
    disk.fill(true);
    assert_eq!(pairs.revoke(&ONE, "l", NOW), Err("no space".into()));
    assert!(!live(&pairs, &pair, NOW), "ended here");
    assert!(live(&disk.open(NOW), &pair, NOW), "the file has it still");
    disk.fill(false);
    assert_eq!(pairs.revoke(&ONE, "l", NOW), Ok(Revoked::default()));
    let again = disk.open(NOW);
    assert!(!live(&again, &pair, NOW) && again.was_stopped(&pair.name, Some(&pair.node), NOW));
}

/// A label with no owner, or that is no label, stops the start.
#[test]
fn a_row_of_another_form_stops_the_start() {
    let digest = "a".repeat(64);
    for (owner, label) in [
        (serde_json::json!(ONE.hex()), serde_json::Value::Null),
        (serde_json::Value::Null, serde_json::json!("l")),
        (serde_json::json!("x"), serde_json::json!("l")),
        (serde_json::json!(ONE.hex()), serde_json::json!("L")),
    ] {
        let row = serde_json::json!({ "name": "p-1", "expires": NOW + 1, "node": digest, "connect": digest,
            "stop": digest, "owner": owner, "label": label });
        let body = serde_json::json!({ "pairs": [row] }).to_string();
        let keep: Keep = Arc::new(|_: &[u8]| Ok(()));
        assert!(Pairs::<()>::open(counted(), Some(&body), keep, "pairs.json", NOW).is_err(), "{body}");
    }
}

fn token(pairs: &Pairs, owner: Owner, now: u64) -> String {
    owner::mint(&secrets()[0], &owner, pairs.issue_at(&owner, now), owner::LIFE_MOST_MS).unwrap().0
}

/// An owner that ends its tokens ends each one of before, of the same moment
/// too, and none of another owner. The next one opens, also after a restart.
#[test]
fn an_owner_ends_its_tokens_of_before() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let [old, same] = [NOW - 5_000, NOW].map(|at| token(&pairs, ONE, at));
    let theirs = token(&pairs, TWO, NOW);
    assert!(pairs.owned(&secrets(), &old, NOW).is_ok() && pairs.owned(&secrets(), &same, NOW).is_ok());
    let at = pairs.end_tokens(&ONE, NOW).unwrap().unwrap();
    assert_eq!(at, NOW + 1);
    let next = token(&pairs, ONE, NOW);
    for pairs in [&pairs, &disk.open(NOW + 1)] {
        assert_eq!(pairs.owned(&secrets(), &old, NOW + 1), Err(Refused::Ended));
        assert_eq!(pairs.owned(&secrets(), &same, NOW + 1), Err(Refused::Ended));
        assert_eq!(pairs.owned(&secrets(), &next, NOW + 1).map(|owned| owned.owner), Ok(ONE));
        assert!(pairs.owned(&secrets(), &theirs, NOW + 1).is_ok());
    }
    // A second one in the same moment ends the token of the first.
    pairs.end_tokens(&ONE, NOW).unwrap();
    assert_eq!(pairs.owned(&secrets(), &next, NOW + 1), Err(Refused::Ended));
}

/// A file that takes no write leaves the tokens as they were, so that no
/// restart takes again what the owner believes to be ended.
#[test]
fn tokens_are_not_ended_when_the_file_takes_no_write() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let old = token(&pairs, ONE, NOW);
    disk.fill(true);
    assert_eq!(pairs.end_tokens(&ONE, NOW), Err("no space".into()));
    assert!(pairs.owned(&secrets(), &old, NOW).is_ok());
    disk.fill(false);
    pairs.end_tokens(&ONE, NOW).unwrap();
    disk.fill(true);
    let next = token(&pairs, ONE, NOW + 5);
    assert!(pairs.end_tokens(&ONE, NOW + 9).is_err());
    assert!(pairs.owned(&secrets(), &next, NOW + 9).is_ok());
    assert_eq!(pairs.owned(&secrets(), &old, NOW + 9), Err(Refused::Ended), "the floor of before stays");
}

/// An owner that ended its tokens while the clock was a year ahead gets one that
/// opens once the clock is right, for the life that it asks for; each one of
/// before stays ended.
#[test]
fn a_clock_that_was_ahead_locks_no_owner_out() {
    let (pairs, year) = (Pairs::new(counted()), 365 * 86_400_000);
    let old = token(&pairs, ONE, NOW);
    let ahead = token(&pairs, ONE, NOW + year - 1);
    pairs.end_tokens(&ONE, NOW + year).unwrap().unwrap();
    let next = || {
        let issued = pairs.issue_at(&ONE, NOW);
        owner::mint_at(&secrets()[0], &ONE, issued, NOW, owner::LIFE_MS).unwrap()
    };
    let (first, expires) = next();
    assert_eq!(expires, NOW + owner::LIFE_MS);
    assert!(pairs.owned(&secrets(), &first, NOW).is_ok());
    assert_eq!(pairs.owned(&secrets(), &first, expires), Err(Refused::Expired));
    for token in [&old, &ahead] {
        assert_eq!(pairs.owned(&secrets(), token, NOW), Err(Refused::Ended));
    }
    pairs.end_tokens(&ONE, NOW).unwrap().unwrap();
    assert_eq!(pairs.owned(&secrets(), &first, NOW), Err(Refused::Ended));
    assert!(pairs.owned(&secrets(), &next().0, NOW).is_ok());
}

/// A floor goes once each token of before it has ended by itself, from the
/// file too.
#[test]
fn a_floor_goes_after_the_longest_life_of_a_token() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    pairs.end_tokens(&ONE, NOW).unwrap();
    let after = NOW + 1 + LIFE_MOST_MS;
    assert_eq!(lock(&disk.open(after - 1).floors).0.len(), 1);
    assert_eq!(lock(&disk.open(after).floors).0.len(), 0);
    pairs.end_tokens(&TWO, after).unwrap();
    assert_eq!(lock(&pairs.floors).0.keys().copied().collect::<Vec<_>>(), [TWO]);
    assert!(!lock(&disk.text).clone().unwrap().contains(&ONE.hex()));
}

/// Who fills the table with owners pushes out its own floors: one of before
/// stays, and so does that of an owner with a pair.
#[test]
fn at_the_bound_the_newest_floor_with_no_pair_goes() {
    let pairs: Pairs = Pairs::new(counted());
    let many = |n: u64| Owner((u128::from(n) << 64).to_be_bytes());
    pairs.end_tokens(&ONE, NOW).unwrap();
    for n in 0..FLOORS as u64 - 1 {
        pairs.end_tokens(&many(n), NOW + 10).unwrap();
    }
    made(&pairs, TWO, "l");
    for n in 0..20 {
        assert!(pairs.end_tokens(&many(1 << 40 | n), NOW + 100 + n).unwrap().is_some());
    }
    assert!(pairs.end_tokens(&TWO, NOW + 200).unwrap().is_some());
    for n in 0..20 {
        assert!(pairs.end_tokens(&many(1 << 50 | n), NOW + 300 + n).unwrap().is_some());
    }
    let floors = lock(&pairs.floors);
    assert_eq!(floors.0.len(), FLOORS);
    assert!(floors.0.contains_key(&ONE) && floors.0.contains_key(&TWO));
}

/// A floor that went for one that the file did not take is back.
#[test]
fn a_floor_that_is_not_written_costs_no_other_owner_its_own() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let row = |n: u64| (Owner((u128::from(n) << 64).to_be_bytes()), NOW + n);
    lock(&pairs.floors).0.extend((0..FLOORS as u64).map(row));
    let all = lock(&pairs.floors).0.clone();
    disk.fill(true);
    assert!(pairs.end_tokens(&ONE, NOW).is_err());
    assert!(lock(&pairs.floors).0 == all, "the newest floor went");
}

/// The file of a full table, each row with each field, with the most marks of
/// stopped pairs and each owner with a floor, is one that the next start reads.
#[test]
fn a_full_file_is_within_its_bound() {
    let disk = Disk::default();
    let pairs = disk.open(NOW);
    let label = Label::new(ONE, &"l".repeat(LABEL_MOST)).unwrap();
    let wish = Wish { once: true, life_ms: Some(LIFETIME_MS), label: Some(label) };
    let asker = super::super::Asker { key: format!("SHA256:{}", "k".repeat(43)), keys: 1 };
    let one = pairs.make_as(NOW, &wish, Some(&asker)).unwrap();
    pairs.rotate(&one.name, [0xff; 32], NOW).unwrap();
    let stopped = pairs.make(NOW).unwrap();
    pairs.stop(&stopped.name, NOW).unwrap().unwrap();
    pairs.end_tokens(&ONE, NOW).unwrap();
    let text = lock(&disk.text).clone().unwrap();
    let at = |list: &str| text.find(&format!("],\"{list}\"")).expect(list) as u64;
    let (row, marks) = (at("stopped"), at("owners"));
    let (mark, floor) = (marks - row, text.len() as u64 - marks);
    let full = (row + mark) * super::super::MAX_PAIRS as u64 + floor * FLOORS as u64;
    assert!(full < FILE_MOST, "{row} bytes for a pair, {mark} for a mark, {floor} for a floor")
}
