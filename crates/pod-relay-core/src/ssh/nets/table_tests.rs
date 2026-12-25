//! The tests of the table of the nets: who reads, what a put changes, the
//! floor of a serial, and the limits against a flood.

use std::sync::atomic::AtomicBool;

use base64::Engine as _;
use ed25519_dalek::{Signer, SigningKey};
use sha2::{Digest, Sha256};

use super::super::index::{Index, Listed};
use super::super::sshsig;
use super::*;

const NOW_S: u64 = 1_793_577_600;
const NOW: u64 = NOW_S * 1000;
const DAY: u64 = 86_400;

fn key(seed: u8) -> Key {
    SigningKey::from_bytes(&[seed; 32]).verifying_key().to_bytes()
}

fn id(seed: u8) -> OwnerId {
    OwnerId::of(&key(seed))
}

/// The put of `index` with the signature of the owner of `seed`.
fn signed(seed: u8, index: &Index, body: Option<&[u8]>) -> Put {
    let text = index.to_text();
    let signature = SigningKey::from_bytes(&[seed; 32]).sign(&sshsig::to_sign(sshsig::NAMESPACE, text.as_bytes()));
    let blob = sshsig::blob(&index.owner, sshsig::NAMESPACE, &signature.to_bytes());
    let signature = base64::engine::general_purpose::STANDARD.encode(blob);
    Put { index: text, signature, body: body.map(<[u8]>::to_vec) }
}

/// A list of the owner of `seed`, signed at `issued` for 90 days.
fn list(seed: u8, serial: u64, issued: u64, members: &[u8]) -> Put {
    let body = b"the body";
    let list = Listed {
        expires: issued + 90 * DAY,
        body: Sha256::digest(body).into(),
        size: body.len() as u64,
        members: members.iter().map(|seed| key(*seed)).collect(),
    };
    signed(seed, &Index { owner: key(seed), serial, issued, list: Some(list) }, Some(body))
}

fn deletion(seed: u8, serial: u64, issued: u64) -> Put {
    signed(seed, &Index { owner: key(seed), serial, issued, list: None }, None)
}

/// The files of a relay, which a test makes fail, and its clock.
#[derive(Clone, Default)]
struct Relay {
    files: Arc<Mutex<BTreeMap<OwnerId, Vec<u8>>>>,
    broken: Arc<AtomicBool>,
    clock: Arc<AtomicU64>,
    /// The file of the time in agreement.
    ran: Arc<Mutex<Option<String>>>,
}

impl Relay {
    /// The nets that a start at [`NOW`] reads from the files.
    fn start(&self, limits: Limits) -> Nets {
        self.start_at(limits, NOW)
    }

    /// The nets that a start reads when the wall clock says `wall`.
    fn start_at(&self, limits: Limits, wall: u64) -> Nets {
        let records = lock(&self.files).values().map(|file| Record::from_file(file).expect("a record")).collect();
        let (files, broken, clock) = (self.files.clone(), self.broken.clone(), self.clock.clone());
        let keep: Keep = Arc::new(move |owner: &OwnerId, body: Option<&[u8]>| {
            if broken.load(Ordering::SeqCst) {
                return Err("no space".into());
            }
            match body {
                Some(body) => lock(&files).insert(*owner, body.to_vec()),
                None => lock(&files).remove(owner),
            };
            Ok(())
        });
        let ran = self.ran.clone();
        let keep_clock: KeepClock = Arc::new(move |body: &[u8]| {
            *lock(&ran) = Some(String::from_utf8_lossy(body).into_owned());
            Ok(())
        });
        let kept = lock(&self.ran).clone();
        Nets::open(records, keep, None, limits, Arc::new(move || clock.load(Ordering::SeqCst)), wall)
            .with_clock(kept.as_deref(), keep_clock)
    }
}

impl Relay {
    /// The hourly work at `now` of a run that began at `began`, its two clocks
    /// in agreement.
    fn tidy(&self, nets: &Nets, began: u64, now: u64) -> Tidied {
        self.clock.store(now - began, Ordering::SeqCst);
        nets.tidy(now)
    }
}

/// An address of its own for each `n`.
fn from(n: u8) -> Who {
    Who::of(Some(std::net::Ipv4Addr::new(192, 0, 2, n).into()))
}

fn code<T: std::fmt::Debug>(got: Result<T, Refusal>) -> Code {
    got.expect_err("a refusal").code
}

const LAPTOP: u8 = 1;
const LAB: u8 = 2;
const OWNER: u8 = 0x5a;

#[test]
fn a_member_and_the_owner_read_the_newest_list_and_nobody_else() {
    let nets = Relay::default().start(Limits::default());
    let put = list(OWNER, 7, NOW_S, &[LAPTOP, LAB]);
    let took = nets.put(&id(OWNER), put.clone(), from(1), NOW).unwrap();
    assert_eq!(took, Took { serial: 7, taken_ms: NOW, changed: true });
    for reader in [LAPTOP, LAB, OWNER] {
        let got = nets.read(&id(OWNER), &key(reader), 0, NOW + 5).unwrap();
        assert_eq!((&got["serial"], &got["taken"], &got["now"]), (&json!(7), &json!(NOW), &json!(NOW + 5)));
        assert_eq!((&got["changed"], &got["index"]), (&json!(true), &json!(put.index)));
        assert_eq!(Put::read(got.to_string().as_bytes()), Ok(put.clone()), "the list as the owner gave it");
    }
    let stranger = nets.read(&id(OWNER), &key(9), 0, NOW).unwrap_err();
    assert_eq!(stranger.code, Code::NotListed);
    // An owner with no list here gives the same answer.
    assert_eq!(nets.read(&id(0x5b), &key(9), 0, NOW).unwrap_err(), stranger);
}

#[test]
fn a_member_with_the_serial_gets_the_time_and_no_list() {
    let nets = Relay::default().start(Limits::default());
    nets.put(&id(OWNER), list(OWNER, 7, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    let got = nets.read(&id(OWNER), &key(LAPTOP), 7, NOW + 60_000).unwrap();
    assert_eq!(got, json!({ "serial": 7, "taken": NOW, "now": NOW + 60_000, "changed": false }));
    let behind = nets.read(&id(OWNER), &key(LAPTOP), 6, NOW).unwrap();
    assert_eq!(behind["changed"], json!(true));
    let ahead = nets.read(&id(OWNER), &key(LAPTOP), 8, NOW).unwrap();
    assert_eq!((&ahead["changed"], &ahead["serial"]), (&json!(true), &json!(7)), "the member sees an older one");
}

#[test]
fn a_list_that_ended_is_read_and_gives_no_leg() {
    let nets = Relay::default().start(Limits::default());
    nets.put(&id(OWNER), list(OWNER, 7, NOW_S, &[LAPTOP, LAB]), from(1), NOW).unwrap();
    let end = NOW + 90 * DAY * 1000;
    assert!(nets.leg(&id(OWNER), &key(LAPTOP), &key(LAB), end - 1000).is_ok());
    assert_eq!(code(nets.leg(&id(OWNER), &key(LAPTOP), &key(LAB), end)), Code::Ended);
    assert_eq!(code(nets.member(&id(OWNER), &key(LAPTOP), end)), Code::Ended);
    assert!(nets.read(&id(OWNER), &key(LAPTOP), 0, end).is_ok());
    assert!(nets.names(&id(OWNER), &key(LAPTOP)), "what it opened stays");
}

#[test]
fn a_leg_needs_both_keys_in_one_list() {
    let nets = Relay::default().start(Limits::default());
    nets.put(&id(OWNER), list(OWNER, 1, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    nets.put(&id(0x5b), list(0x5b, 1, NOW_S, &[LAB]), from(1), NOW).unwrap();
    assert_eq!(code(nets.leg(&id(OWNER), &key(LAPTOP), &key(LAB), NOW)), Code::NotInNet);
    assert_eq!(code(nets.leg(&id(0x5b), &key(LAPTOP), &key(LAB), NOW)), Code::NotListed);
}

/// The serial of a deleted list survives a restart: the old list with the
/// machine that was thrown out does not come back.
#[test]
fn an_old_list_does_not_come_back_after_a_deletion_and_a_restart() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    let old = list(OWNER, 7, NOW_S, &[LAPTOP]);
    nets.put(&id(OWNER), old.clone(), from(1), NOW).unwrap();
    nets.put(&id(OWNER), deletion(OWNER, 8, NOW_S + 1), from(1), NOW + 1000).unwrap();
    assert_eq!(code(nets.read(&id(OWNER), &key(LAPTOP), 7, NOW + 2000)), Code::NotListed);
    let file = String::from_utf8(lock(&relay.files)[&id(OWNER)].clone()).unwrap();
    assert!(!file.contains(&pairs::hex(&key(LAPTOP))) && !file.contains("index"), "the floor alone: {file}");

    let nets = relay.start(Limits::default());
    let refused = nets.put(&id(OWNER), old, from(1), NOW + 3000).unwrap_err();
    assert_eq!((refused.code, refused.known), (Code::OldSerial, Some((8, true))));
    let owner = nets.read(&id(OWNER), &key(OWNER), 0, NOW + 3000).unwrap();
    assert_eq!((&owner["serial"], &owner["held"], &owner["deleted"]), (&json!(8), &json!(false), &json!(true)));
    assert!(nets.put(&id(OWNER), list(OWNER, 9, NOW_S + 2, &[LAB]), from(1), NOW + 3000).unwrap().changed);
}

/// The floor stays until each older index has ended, and then goes.
#[test]
fn the_floor_goes_when_each_older_index_has_ended() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    nets.put(&id(OWNER), deletion(OWNER, 8, NOW_S), from(1), NOW).unwrap();
    let last = NOW + (LIFE_S + AHEAD_S) * 1000 + LATE_MS;
    assert!(relay.tidy(&nets, NOW, last).dropped.is_empty());
    assert_eq!(nets.counts(), (0, 1));
    relay.tidy(&nets, NOW, last + 1000);
    assert_eq!((nets.counts(), lock(&relay.files).len()), ((0, 0), 0));
    let old = list(OWNER, 7, NOW_S, &[LAPTOP]);
    assert_eq!(code(nets.put(&id(OWNER), old, from(1), last + 1000)), Code::PutEnded);
    // Nor does the old deletion, which would hold a place for another time.
    let gone = deletion(OWNER, 8, NOW_S);
    assert_eq!(code(nets.put(&id(OWNER), gone, from(1), last + 1000)), Code::PutEnded);
}

/// A relay that starts with a clock that is years ahead forgets nothing and
/// drops nothing: not at the start, not after the clock is set, and not until
/// a day passed with the two clocks in agreement.
#[test]
fn a_wrong_clock_at_the_start_forgets_nothing() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    nets.put(&id(OWNER), deletion(OWNER, 8, NOW_S), from(1), NOW).unwrap();
    nets.put(&id(10), list(10, 1, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    let years = NOW + 3 * LIFE_S * 1000;
    let nets = relay.start_at(Limits::default(), years);
    nets.tidy(years);
    assert_eq!(nets.counts(), (1, 1), "at the start");
    relay.tidy(&nets, years, years + STEADY_MS - 1);
    assert_eq!(nets.counts(), (1, 1), "before a day");
    // The clock is set back, 25 h after the start: the day begins again.
    relay.clock.store(STEADY_MS + 3_600_000, Ordering::SeqCst);
    nets.tidy(NOW + STEADY_MS + 3_600_000);
    assert_eq!(nets.counts(), (1, 1), "a clock that was set");
    // A clock that jumps ahead during the run, too.
    relay.clock.store(2 * STEADY_MS + 7_200_000, Ordering::SeqCst);
    nets.tidy(years);
    assert_eq!(nets.counts(), (1, 1), "a jump");
    let old = list(OWNER, 7, NOW_S, &[LAPTOP]);
    assert_eq!(code(nets.put(&id(OWNER), old, from(1), NOW)), Code::OldSerial);
    // A day in agreement: the time counts.
    relay.clock.store(3 * STEADY_MS + 7_200_000, Ordering::SeqCst);
    nets.tidy(years + STEADY_MS);
    assert_eq!(nets.counts(), (0, 1), "the floor went, and the list left its own");
}

/// A relay that starts again each ten hours: its time in agreement goes on, so
/// that its floors go. After a week off, and with a clock before the last
/// time, the time begins again.
#[test]
fn a_relay_that_starts_each_day_forgets_too() {
    const HOUR: u64 = 3_600_000;
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    for seed in [OWNER, 10] {
        nets.put(&id(seed), deletion(seed, 8, NOW_S), from(1), NOW).unwrap();
    }
    let mut now = NOW + (LIFE_S + AHEAD_S) * 1000 + LATE_MS + 1000;
    let run = |began: u64, hours: u64| {
        relay.clock.store(0, Ordering::SeqCst);
        let nets = relay.start_at(Limits::default(), began);
        for hour in 0..=hours {
            relay.tidy(&nets, began, began + hour * HOUR);
        }
        nets.counts()
    };
    assert_eq!(run(now, 10), (0, 2), "10 h");
    now += 10 * HOUR + LATE_MS;
    assert_eq!(run(now, 10), (0, 2), "20 h, after a start that is late by the bound");
    // A week off, and then a clock that is set back.
    assert_eq!(run(now + 7 * 24 * HOUR, 10), (0, 2), "10 h after a week");
    assert_eq!(run(now, 10), (0, 2), "10 h after a clock before the last time");
    now += 10 * HOUR + HOUR;
    assert_eq!(run(now, 10), (0, 2), "20 h");
    now += 10 * HOUR + HOUR;
    assert_eq!(run(now, 3), (0, 2), "23 h");
    assert_eq!(run(now + 4 * HOUR, 1), (0, 0), "24 h");
    // The file says a day: a start with a clock that is years ahead begins anew.
    let nets = relay.start_at(Limits::default(), now);
    nets.put(&id(OWNER), deletion(OWNER, 9, now / 1000), from(1), now).unwrap();
    assert_eq!(run(now + 3 * LIFE_S * 1000, 10), (0, 1), "years ahead");
}

#[test]
fn an_unused_list_goes_and_its_floor_stays() {
    let days = |n: u64| NOW + n * DAY * 1000;
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    let put = list(OWNER, 7, NOW_S, &[LAPTOP]);
    nets.put(&id(OWNER), put.clone(), from(1), NOW).unwrap();
    // A read 20 days later is a use, which the file learns of.
    nets.read(&id(OWNER), &key(LAPTOP), 7, days(20)).unwrap();
    assert!(relay.tidy(&nets, NOW, days(20)).dropped.is_empty());
    relay.clock.store(0, Ordering::SeqCst);
    let nets = relay.start_at(Limits::default(), days(30));
    assert!(relay.tidy(&nets, days(30), days(40)).dropped.is_empty(), "used 20 days ago, also after a restart");
    assert_eq!(relay.tidy(&nets, days(30), days(50)).dropped, [id(OWNER)]);
    assert_eq!(nets.counts(), (0, 1));
    let old = list(OWNER, 6, NOW_S, &[LAB]);
    assert_eq!(code(nets.put(&id(OWNER), old, from(1), days(50))), Code::OldSerial);
    // A member that holds the list gives it back.
    assert!(nets.put(&id(OWNER), put, from(1), days(50)).unwrap().changed);
    assert!(nets.member(&id(OWNER), &key(LAPTOP), days(50)).is_ok());
}

/// A full relay takes the list of an owner that it knows back, for the time
/// of its place; the places bound the lists, so an owner that is away longer
/// waits for one, as a new one does. Its floor stays.
#[test]
fn an_owner_whose_list_went_keeps_its_place_for_a_time() {
    let nets = Relay::default().start(Limits { lists: 2, ..Limits::default() });
    for seed in [OWNER, 10] {
        nets.put(&id(seed), list(seed, 1, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    }
    nets.put(&id(OWNER), deletion(OWNER, 2, NOW_S), from(1), NOW).unwrap();
    assert_eq!(code(nets.put(&id(11), list(11, 1, NOW_S, &[]), from(2), NOW)), Code::Full, "the place is kept");
    let back = NOW + UNUSED_MS - 1;
    assert!(nets.put(&id(OWNER), list(OWNER, 3, NOW_S, &[LAB]), from(1), back).unwrap().changed);
    nets.put(&id(OWNER), deletion(OWNER, 4, NOW_S), from(1), back).unwrap();
    let late = back + UNUSED_MS;
    nets.put(&id(11), list(11, 1, NOW_S, &[]), from(2), late).unwrap();
    assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 5, NOW_S, &[LAB]), from(1), late)), Code::Full);
    assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 3, NOW_S, &[LAB]), from(1), late)), Code::OldSerial);
}

/// A full relay dropped the list of an owner that was away. The owner deletes
/// it: the deletion needs no place, and gives none, and the member that the
/// owner throws out cannot give the old list back once a place is free.
#[test]
fn a_known_owner_deletes_at_a_full_relay() {
    let relay = Relay::default();
    let nets = relay.start(Limits { lists: 1, ..Limits::default() });
    let old = list(OWNER, 7, NOW_S, &[LAPTOP]);
    nets.put(&id(OWNER), old.clone(), from(1), NOW).unwrap();
    let away = NOW + UNUSED_MS;
    assert_eq!(relay.tidy(&nets, NOW, away).dropped, [id(OWNER)]);
    let later = away + UNUSED_MS;
    let other = |serial| list(10, serial, later / 1000, &[]);
    nets.put(&id(10), other(1), from(2), later).unwrap();
    assert!(nets.put(&id(OWNER), deletion(OWNER, 8, NOW_S), from(1), later).unwrap().changed);
    assert_eq!(code(nets.put(&id(OWNER), old, from(1), later)), Code::OldSerial);
    assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 9, NOW_S, &[LAB]), from(1), later)), Code::Full);
    assert!(nets.put(&id(10), other(2), from(2), later).unwrap().changed);
    assert_eq!(code(nets.put(&id(11), deletion(11, 1, NOW_S), from(3), later)), Code::Full, "an owner not known");
}

/// The record of a net that cannot be read: no index that was issued before
/// its file was written comes back, and a new one does.
#[test]
fn an_unknown_floor_takes_no_index_from_before() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    nets.put(&id(OWNER), deletion(OWNER, 8, NOW_S), from(1), NOW).unwrap();
    let floor = Record::unknown(NOW);
    lock(&relay.files).insert(id(OWNER), floor.to_file(&id(OWNER)));
    let nets = relay.start(Limits::default());
    let later = NOW + 2 * AHEAD_S * 1000;
    let told = nets.read(&id(OWNER), &key(OWNER), 0, later).unwrap();
    assert_eq!(told, json!({ "unknown": true, "now": later, "changed": false, "held": false }), "and no serial");
    // The most that a list can have been ahead when the file was written.
    for issued in [NOW_S - DAY, NOW_S, NOW_S + AHEAD_S] {
        assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 900, issued, &[LAPTOP]), from(1), later)), Code::Clock);
    }
    assert!(nets.put(&id(OWNER), list(OWNER, 9, NOW_S + AHEAD_S + 1, &[LAB]), from(1), later).unwrap().changed);
}

#[test]
fn a_write_that_fails_changes_nothing() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    nets.put(&id(OWNER), list(OWNER, 7, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    relay.broken.store(true, Ordering::SeqCst);
    let failed = nets.put(&id(OWNER), list(OWNER, 8, NOW_S, &[]), from(1), NOW).unwrap_err();
    assert_eq!((failed.code, failed.wait_s), (Code::Store, Some(30)));
    assert!(!failed.words.contains("no space"), "the fault of the host is not the client's to read");
    assert!(nets.names(&id(OWNER), &key(LAPTOP)));
    relay.broken.store(false, Ordering::SeqCst);
    assert!(nets.put(&id(OWNER), list(OWNER, 8, NOW_S, &[]), from(1), NOW).unwrap().changed, "the same put again");
}

/// A flood fills the table: a new owner is refused, and the owner that was
/// there still changes, deletes and brings back its list.
#[test]
fn a_full_table_refuses_a_new_owner_and_never_one_that_is_there() {
    let nets = Relay::default().start(Limits { lists: 3, new_by_address: 100, ..Limits::default() });
    nets.put(&id(OWNER), list(OWNER, 1, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    for seed in [10, 11] {
        nets.put(&id(seed), list(seed, 1, NOW_S, &[]), from(2), NOW).unwrap();
    }
    assert_eq!(code(nets.put(&id(12), list(12, 1, NOW_S, &[]), from(3), NOW)), Code::Full);
    assert!(nets.put(&id(OWNER), list(OWNER, 2, NOW_S, &[LAPTOP, LAB]), from(1), NOW).unwrap().changed);
    assert!(nets.names(&id(OWNER), &key(LAPTOP)));
    assert_eq!(nets.counts(), (3, 0));
}

#[test]
fn a_table_full_of_floors_keeps_each_one() {
    let nets = Relay::default().start(Limits { records: 2, ..Limits::default() });
    for seed in [10, 11] {
        nets.put(&id(seed), deletion(seed, 5, NOW_S), from(1), NOW).unwrap();
    }
    assert_eq!(code(nets.put(&id(12), list(12, 1, NOW_S, &[]), from(1), NOW)), Code::Full);
    for seed in [10, 11] {
        assert_eq!(code(nets.put(&id(seed), list(seed, 4, NOW_S, &[]), from(1), NOW)), Code::OldSerial);
    }
}

#[test]
fn new_owners_have_a_rate_for_an_address_and_for_all() {
    let relay = Relay::default();
    let nets = relay.start(Limits { new_by_address: 2, new_in_all: 3, ..Limits::default() });
    for seed in [10, 11] {
        nets.put(&id(seed), list(seed, 1, NOW_S, &[]), from(1), NOW).unwrap();
    }
    let braked = nets.put(&id(12), list(12, 1, NOW_S, &[]), from(1), NOW).unwrap_err();
    assert_eq!((braked.code, braked.wait_s), (Code::SlowDown, Some(DAY)));
    nets.put(&id(12), list(12, 1, NOW_S, &[]), from(2), NOW).unwrap();
    assert_eq!(code(nets.put(&id(13), list(13, 1, NOW_S, &[]), from(3), NOW)), Code::SlowDown);
    assert!(nets.put(&id(10), list(10, 2, NOW_S, &[]), from(1), NOW).unwrap().changed, "an owner that is there");
    relay.clock.store(DAY * 1000, Ordering::SeqCst);
    assert!(nets.put(&id(13), list(13, 1, NOW_S, &[]), from(3), NOW).is_ok(), "a day later");
}

/// With the default limits, the floors of a flood that never ends fit.
#[test]
fn the_new_owners_of_the_life_of_a_floor_fit_the_records() {
    let limits = Limits::default();
    assert!(limits.new_in_all as u64 * LIFE_S / DAY <= limits.records as u64);
}

#[test]
fn an_owner_has_a_rate_of_changes_and_an_address_one_of_requests() {
    let nets = Relay::default().start(Limits { changes: 2, requests: 2, ..Limits::default() });
    for serial in [1, 2] {
        nets.put(&id(OWNER), list(OWNER, serial, NOW_S, &[]), from(1), NOW).unwrap();
    }
    assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 3, NOW_S, &[]), from(2), NOW)), Code::SlowDown);
    assert!(!nets.put(&id(OWNER), list(OWNER, 2, NOW_S, &[]), from(1), NOW).unwrap().changed, "no change, no rate");
    assert!(nets.put(&id(10), list(10, 1, NOW_S, &[]), from(1), NOW).is_ok(), "another owner");
    assert!(nets.count(from(1)).is_ok() && nets.count(from(1)).is_ok());
    assert_eq!(code(nets.count(from(1))), Code::SlowDown);
    assert!(nets.count(from(2)).is_ok(), "another address");
}

/// The operator names the owners after a flood: the lists of the others go,
/// their floors stay and take no place, and names that cannot be read now
/// change nothing.
#[test]
fn the_operator_names_the_owners() {
    let relay = Relay::default();
    let nets = relay.start(Limits { lists: 3, ..Limits::default() });
    for seed in [OWNER, 10, 11] {
        nets.put(&id(seed), list(seed, 2, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    }
    let mut nets = relay.start(Limits { lists: 3, ..Limits::default() });
    nets.admits = Some(Arc::new(|_: &Key| Err("the file is not there".to_string())));
    let done = nets.tidy(NOW);
    assert!(done.dropped.is_empty() && !done.failed.is_empty(), "{done:?}");
    assert_eq!(code(nets.put(&id(OWNER), list(OWNER, 3, NOW_S, &[]), from(1), NOW)), Code::Store);

    nets.admits = Some(Arc::new(|owner: &Key| Ok([key(OWNER), key(12), key(13)].contains(owner))));
    let mut dropped = nets.tidy(NOW).dropped;
    dropped.sort();
    let mut others = [id(10), id(11)];
    others.sort();
    assert_eq!((dropped.as_slice(), nets.counts()), (&others[..], (1, 2)));
    for seed in [12, 13] {
        assert!(nets.put(&id(seed), list(seed, 1, NOW_S, &[]), from(1), NOW).is_ok(), "the places are free");
    }
    assert_eq!(code(nets.put(&id(10), list(10, 3, NOW_S, &[]), from(1), NOW)), Code::OwnerRefused);
    assert_eq!(nets.offer()["owners"], "listed");
    nets.admits = None;
    assert_eq!(code(nets.put(&id(10), list(10, 1, NOW_S, &[]), from(1), NOW)), Code::OldSerial, "the floor stayed");
}

/// A file that a hand changed is no record: the relay does not start on it.
#[test]
fn a_record_that_does_not_verify_is_refused() {
    let relay = Relay::default();
    let nets = relay.start(Limits::default());
    nets.put(&id(OWNER), list(OWNER, 7, NOW_S, &[LAPTOP]), from(1), NOW).unwrap();
    let text = String::from_utf8(lock(&relay.files)[&id(OWNER)].clone()).unwrap();
    assert!(Record::from_file(text.as_bytes()).is_ok());
    for (from, to) in [("\"serial\":7", "\"serial\":6"), ("serial 7", "serial 8"), ("\"version\":1", "\"version\":2")] {
        let changed = text.replacen(from, to, 1);
        assert_ne!(changed, text, "{from}");
        assert!(Record::from_file(changed.as_bytes()).is_err(), "{to}");
    }
    assert!(Record::from_file(&text.as_bytes()[..text.len() / 2]).is_err(), "a half file");
}
