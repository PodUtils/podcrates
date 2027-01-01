//! The table of the pairs in the hands of many threads: the order of its locks,
//! and a revoke beside renewals, a stop, a new pair and the end of the tokens.

use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Barrier, Mutex, mpsc};
use std::time::{Duration, Instant};

use pod_relay_core::ssh::owner::Owner;
use pod_relay_core::ssh::pairs::{FLOORS, Keep, Label, Made, Pairs, Random, Role, Wish, digest};

const NOW: u64 = 1_700_000_000_000;

type Text = Arc<Mutex<Option<String>>>;

/// Randomness of a test: a count that never comes twice.
fn counted() -> Random {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    Arc::new(|out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let drawn = digest(&format!("together {}", DRAWN.fetch_add(1, SeqCst)));
            chunk.copy_from_slice(&drawn[..chunk.len()]);
        }
        Ok(())
    })
}

fn open(text: &Text) -> Pairs {
    let into = text.clone();
    let keep: Keep = Arc::new(move |body: &[u8]| {
        *into.lock().unwrap() = Some(String::from_utf8(body.to_vec()).unwrap());
        Ok(())
    });
    let kept = text.lock().unwrap().clone();
    Pairs::open(counted(), kept.as_deref(), keep, "pairs.json", NOW).unwrap()
}

fn owner(n: u32) -> Owner {
    Owner((u128::from(n) << 64).to_be_bytes())
}

fn wish(owner: Owner) -> Wish {
    Wish { label: Some(Label::new(owner, "l").unwrap()), ..Wish::default() }
}

fn lives(pairs: &Pairs, made: &Made) -> bool {
    pairs.find(&made.name, Role::Node, Some(&made.node), NOW).is_some()
}

/// The table of the floors is full, so each new floor asks for the owners of the
/// pairs: the lock of the map under the one of the floors. No other call takes
/// the two the other way round, or this test does not end.
#[test]
fn no_two_calls_wait_for_each_other() {
    let row = |n: u32| format!(r#"{{"owner":"{}","not_before":{NOW}}}"#, owner(1000 + n).hex());
    let rows: Vec<String> = (0..FLOORS as u32).map(row).collect();
    let text: Text = Arc::new(Mutex::new(Some(format!(r#"{{"pairs":[],"owners":[{}]}}"#, rows.join(",")))));
    let (pairs, until) = (Arc::new(open(&text)), Instant::now() + Duration::from_secs(2));
    let (done, ends) = mpsc::channel();
    for thread in 0..8u32 {
        let (pairs, done) = (pairs.clone(), done.clone());
        std::thread::spawn(move || {
            let mut n = thread;
            while Instant::now() < until {
                n += 1;
                let (who, held) = (owner(n % 3), pairs.labelled(&owner(n % 3), None, NOW));
                match n % 6 {
                    0 => drop(pairs.end_tokens(&owner(100_000 + n * 8 + thread), NOW + 1)),
                    1 => drop(pairs.make_as(NOW, &wish(who), None)),
                    2 => drop(pairs.revoke(&who, "l", NOW)),
                    3 => drop(held.first().map(|pair| pairs.renew(&pair.name, NOW))),
                    4 => drop(held.last().map(|pair| pairs.stop(&pair.name, NOW))),
                    _ => drop(pairs.end_tokens(&who, pairs.issue_at(&who, NOW))),
                }
            }
            let _ = done.send(());
        });
    }
    for _ in 0..8 {
        ends.recv_timeout(Duration::from_secs(60)).expect("two calls wait for each other");
    }
}

/// Each pair of before a revoke has ended, here and in the file. One that is made
/// at the same moment lives in both, or it was ended and its node hears so.
#[test]
fn a_revoke_beside_each_other_call_leaves_one_answer() {
    for round in 0..300 {
        let text = Text::default();
        let (pairs, one, other) = (Arc::new(open(&text)), owner(1), owner(2));
        let held: Vec<Made> = (0..3).map(|_| pairs.make_as(NOW, &wish(one), None).unwrap()).collect();
        let theirs = pairs.make_as(NOW, &wish(other), None).unwrap();
        let (gate, made) = (Barrier::new(5), Mutex::new(None));
        let at_once = |call: &dyn Fn()| {
            gate.wait();
            call();
        };
        std::thread::scope(|threads| {
            threads.spawn(|| at_once(&|| assert!(pairs.revoke(&one, "l", NOW).is_ok())));
            threads.spawn(|| at_once(&|| drop(pairs.renew(&held[0].name, NOW))));
            threads.spawn(|| at_once(&|| drop(pairs.stop(&held[1].name, NOW))));
            threads.spawn(|| at_once(&|| drop(pairs.end_tokens(&one, NOW))));
            threads.spawn(|| at_once(&|| *made.lock().unwrap() = pairs.make_as(NOW, &wish(one), None).ok()));
        });
        let made = made.into_inner().unwrap().expect("a pair");
        let again = open(&text);
        for table in [&*pairs, &again] {
            for before in &held {
                assert!(!lives(table, before), "round {round}");
                assert!(table.was_stopped(&before.name, Some(&before.node), NOW), "round {round}");
            }
            assert!(lives(table, &theirs), "round {round}");
            assert!(lives(table, &made) != table.was_stopped(&made.name, Some(&made.node), NOW), "round {round}");
        }
        assert_eq!(lives(&pairs, &made), lives(&again, &made), "round {round}");
    }
}
