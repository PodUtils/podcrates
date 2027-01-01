//! The tests of the marks of stopped pairs: who hears of a stop, until when,
//! after a restart, and at the bounds of the table and of its files.

use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::{Arc, Mutex};

use super::super::nets::{KeepNet, NET_FILE_MOST, Net};
use super::super::{FILE_MOST, Keep, LIFETIME_MS, Made, Random};
use super::*;

const NOW: u64 = 1_700_000_000_000;
const HOME: [u8; 32] = [0xa0; 32];
const LAB: [u8; 32] = [2; 32];

/// Randomness of a test: a count that never comes twice.
fn counted() -> Random {
    static DRAWN: AtomicU64 = AtomicU64::new(0);
    Arc::new(|out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let drawn = digest(&format!("stopped {}", DRAWN.fetch_add(1, Ordering::SeqCst)));
            chunk.copy_from_slice(&drawn[..chunk.len()]);
        }
        Ok(())
    })
}

/// The files of a test: the one of the pairs of no net, and the one of the
/// net [`HOME`].
#[derive(Clone, Default)]
struct Files {
    plain: Arc<Mutex<Option<String>>>,
    home: Arc<Mutex<Option<String>>>,
}

fn text(body: &[u8]) -> Option<String> {
    Some(String::from_utf8(body.to_vec()).unwrap())
}

impl Files {
    fn open(&self, now: u64) -> Pairs {
        let (plain, home) = (self.plain.clone(), self.home.clone());
        let keep: Keep = Arc::new(move |body: &[u8]| {
            *lock(&plain) = text(body);
            Ok(())
        });
        let keep_net: KeepNet = Arc::new(move |_: &[u8; 32], body: Option<&[u8]>| {
            *lock(&home) = body.and_then(text);
            Ok(())
        });
        let kept = lock(&self.plain).clone();
        let pairs = Pairs::open(counted(), kept.as_deref(), keep, "pairs.json", now).unwrap();
        let kept: Vec<_> = lock(&self.home).clone().map(|text| (HOME, text)).into_iter().collect();
        let (pairs, bad) = pairs.with_nets(keep_net, &kept, now);
        assert!(bad.is_empty(), "{bad:?}");
        pairs
    }
}

fn hears(pairs: &Pairs, made: &Made, now: u64) -> bool {
    pairs.was_stopped(&made.name, Some(&made.node), now)
}

/// The right node token of a stopped pair hears of the stop until the end that
/// the pair had, a renewed one too. No other token hears it, and no pair that
/// lives, that ended in another way or that nobody made.
#[test]
fn the_node_token_of_a_stopped_pair_alone_hears_of_the_stop() {
    let pairs: Pairs = Pairs::new(counted());
    let [made, lives, ended] = [(); 3].map(|()| pairs.make(NOW).unwrap());
    assert!(!hears(&pairs, &made, NOW), "it lives");
    let end = pairs.renew(&made.name, NOW + 1_000).unwrap().unwrap();
    assert_eq!(pairs.stop(&made.name, NOW + 2_000), Some(Ok((false, 0))));
    assert_eq!(pairs.stop(&made.name, NOW + 2_000), None, "a second stop");
    pairs.end(&ended.name, 1001, "pair expired");
    assert!(pairs.find(&made.name, Role::Node, Some(&made.node), NOW + 2_000).is_none());
    assert_eq!(pairs.renew(&made.name, NOW + 2_000), Ok(None));
    assert!(hears(&pairs, &made, NOW + 2_000) && hears(&pairs, &made, end - 1));
    assert!(!hears(&pairs, &made, end), "past the end of the pair");
    for token in [None, Some(""), Some(made.connect.as_str()), Some(made.stop.as_str()), Some(lives.node.as_str())] {
        assert!(!pairs.was_stopped(&made.name, token, NOW + 2_000));
    }
    assert!(!hears(&pairs, &lives, NOW + 2_000) && !hears(&pairs, &ended, NOW + 2_000));
    assert!(!pairs.was_stopped("p-other", Some(&made.node), NOW + 2_000), "a pair that nobody made");
}

/// A stop that the file did not take says so. The pair has ended, and its stop
/// token alone writes it again, until a write takes it.
#[test]
fn a_stop_that_is_not_written_is_said_and_written_when_it_is_asked_again() {
    let (text, full) = (Arc::new(Mutex::new(None::<String>)), Arc::new(AtomicBool::new(false)));
    let open = || {
        let (into, full) = (text.clone(), full.clone());
        let keep: Keep = Arc::new(move |body: &[u8]| {
            if full.load(Ordering::SeqCst) {
                return Err("no space".into());
            }
            *lock(&into) = Some(String::from_utf8(body.to_vec()).unwrap());
            Ok(())
        });
        let kept = lock(&text).clone();
        Pairs::<()>::open(counted(), kept.as_deref(), keep, "pairs.json", NOW).unwrap()
    };
    let pairs = open();
    let made = pairs.make(NOW).unwrap();
    full.store(true, Ordering::SeqCst);
    assert_eq!(pairs.stop(&made.name, NOW), Some(Err("no space".into())));
    assert!(pairs.is_empty() && hears(&pairs, &made, NOW) && open().len() == 1, "a restart would bring it back");
    for token in [None, Some(made.node.as_str()), Some(made.connect.as_str())] {
        assert_eq!(pairs.stop_again(&made.name, token, NOW), None);
    }
    let again = |now| pairs.stop_again(&made.name, Some(&made.stop), now);
    assert_eq!(again(NOW), Some(Err("no space".into())));
    full.store(false, Ordering::SeqCst);
    assert_eq!(again(made.expires_ms), None, "past its end");
    assert_eq!((again(NOW), again(NOW)), (Some(Ok(())), None));
    assert!(open().is_empty() && hears(&open(), &made, NOW));
}

/// A pair whose end passed before its stop leaves no mark.
#[test]
fn a_stop_after_the_end_leaves_no_mark() {
    let pairs: Pairs = Pairs::new(counted());
    let made = pairs.make(NOW).unwrap();
    assert!(pairs.stop(&made.name, made.expires_ms).is_some());
    assert!(!hears(&pairs, &made, NOW) && pairs.is_empty());
}

/// A restart keeps the marks, of a net too, with no token in a file, and each
/// mark leaves its file after its end. A table with no file starts with none.
#[test]
fn a_restart_keeps_the_marks_until_their_end() {
    let files = Files::default();
    let pairs = files.open(NOW);
    let made = pairs.make(NOW).unwrap();
    let of_net = pairs.make_in(NOW, Net { owner: HOME, member: LAB }).unwrap();
    for made in [&made, &of_net] {
        assert!(pairs.stop(&made.name, NOW).is_some());
    }
    for file in [&files.plain, &files.home] {
        let text = lock(file).clone().expect("the file has the mark");
        assert!(!text.contains(&made.node) && !text.contains(&of_net.node), "{text}");
    }
    let again = files.open(NOW + 1_000);
    assert!(again.is_empty(), "no stopped pair comes back");
    assert!(hears(&again, &made, NOW + 1_000) && hears(&again, &of_net, NOW + 1_000));
    assert_eq!(again.owners(), [HOME], "the net has a file");
    let later = files.open(made.expires_ms);
    assert!(!hears(&later, &made, NOW) && later.owners().is_empty(), "past the end");
    let next = later.make(made.expires_ms).unwrap();
    let text = lock(&files.plain).clone().unwrap();
    assert!(text.contains(&next.name) && !text.contains(&made.name), "{text}");
    let empty: Pairs = Pairs::new(counted());
    assert!(!hears(&empty, &made, NOW), "a relay with no file");
}

/// A file with a mark that is not a name and a digest is no file of pairs.
#[test]
fn a_mark_of_another_form_stops_the_start() {
    for (name, node) in [("-x", "a".repeat(64)), ("p-1", "a".repeat(63))] {
        let row = serde_json::json!({ "name": name, "expires": NOW + 1, "node": node });
        let body = serde_json::json!({ "pairs": [], "stopped": [row] }).to_string();
        let keep: Keep = Arc::new(|_: &[u8]| Ok(()));
        assert!(Pairs::<()>::open(counted(), Some(&body), keep, "pairs.json", NOW).is_err(), "{body}");
    }
}

/// Who fills the table with pairs that end later pushes out no mark of before.
#[test]
fn at_the_bound_the_marks_with_the_latest_end_go() {
    let pairs = Pairs::<()>::new(counted()).with_room(4);
    let first = pairs.make(NOW).unwrap();
    assert!(pairs.stop(&first.name, NOW).is_some());
    let old = pairs.make(NOW + 1).unwrap();
    let flood = |from: u64| {
        for n in 0..20 {
            let made = pairs.make(NOW + from + n).unwrap();
            assert!(pairs.stop(&made.name, NOW + from + n).is_some());
        }
    };
    flood(100);
    assert!(pairs.stop(&old.name, NOW + 200).is_some());
    flood(300);
    assert!(hears(&pairs, &first, NOW + 400) && hears(&pairs, &old, NOW + 400));
    assert_eq!(lock(&pairs.stopped).0.len(), 4);
}

/// Each file with all its pairs and all its marks is one that the next start
/// reads, and the marks of a net take no place of the others'.
#[test]
fn full_tables_stay_within_the_bounds_of_their_files() {
    let mut marks = Marks::default();
    let mark = |n: u64, owner| Mark { expires: NOW + LIFETIME_MS + n, node: digest(&n.to_string()), owner };
    for n in 0..(MAX_PAIRS + 8) as u64 {
        marks.add(format!("p-{n:032}"), mark(n, None), MAX_PAIRS, NOW);
    }
    for n in 0..(PER_NET + 8) as u64 {
        marks.add(format!("n-{n:032}"), mark(n, Some(HOME)), MAX_PAIRS, NOW);
    }
    let of = |owner: Option<&[u8; 32]>| serde_json::to_string(&marks.kept(owner, NOW)).unwrap();
    assert_eq!((marks.kept(None, NOW).len(), marks.kept(Some(&HOME), NOW).len()), (MAX_PAIRS, PER_NET));
    let (plain, home) = (of(None).len() as u64, of(Some(&HOME)).len() as u64);
    // A row of a pair with each of its fields has less than 700 bytes.
    assert!(plain + 700 * MAX_PAIRS as u64 <= FILE_MOST, "{plain} bytes of marks");
    assert!(home + 700 * PER_NET as u64 <= NET_FILE_MOST, "{home} bytes of marks");
}
