//! The tests of the pairs of a net: whom a leg reaches, the bounds of a key
//! and of a net, the end of what a key made, and the file of a net.

use std::sync::atomic::AtomicU64;

use super::*;

const NOW: u64 = 1_700_000_000_000;
const HOME: [u8; 32] = [0xa0; 32];
const OTHER: [u8; 32] = [0xb0; 32];
const LAPTOP: [u8; 32] = [1; 32];
const LAB: [u8; 32] = [2; 32];

/// Sockets with a node that a test joins.
#[derive(Default)]
struct Node(bool);

impl Sockets for Node {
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

/// Randomness of a test: a count that never comes twice.
fn counted() -> Random {
    let count = AtomicU64::new(0);
    Arc::new(move |out: &mut [u8]| {
        for chunk in out.chunks_mut(32) {
            let drawn = digest(&format!("nets {}", count.fetch_add(1, Ordering::SeqCst)));
            chunk.copy_from_slice(&drawn[..chunk.len()]);
        }
        Ok(())
    })
}

/// The files of the nets of a test, by the owner.
#[derive(Clone, Default)]
struct Files(Arc<Mutex<BTreeMap<[u8; 32], Vec<u8>>>>);

impl Files {
    fn open(&self, now: u64) -> Pairs<Node> {
        let kept: Vec<_> =
            lock(&self.0).iter().map(|(owner, body)| (*owner, String::from_utf8(body.clone()).unwrap())).collect();
        let files = self.0.clone();
        let keep: KeepNet = Arc::new(move |owner: &[u8; 32], body: Option<&[u8]>| {
            match body {
                Some(body) => lock(&files).insert(*owner, body.to_vec()),
                None => lock(&files).remove(owner),
            };
            Ok(())
        });
        let (pairs, bad) = Pairs::new(counted()).with_nets(keep, &kept, now);
        assert!(bad.is_empty(), "{bad:?}");
        pairs
    }
}

/// A pair of `member` in the net of `owner`, with its node joined.
fn joined(pairs: &Pairs<Node>, owner: [u8; 32], member: [u8; 32], now: u64) -> Made {
    let made = pairs.make_in(now, Net { owner, member }).expect("a pair");
    pairs.named(&made.name).unwrap().lock().sockets.0 = true;
    made
}

/// Two owners list the key of the lab: a leg in one net never reaches the
/// pair that the lab made in the other.
#[test]
fn a_leg_reaches_the_node_in_the_net_that_it_joined_alone() {
    let pairs = Files::default().open(NOW);
    let made = joined(&pairs, HOME, LAB, NOW);
    assert_eq!(pairs.draw_in(&OTHER, &LAB, &LAPTOP, NOW), Err(NoLeg::NoPair));
    assert_eq!(pairs.draw_leg(&hex(&LAB), NOW), Err(NoLeg::NoPair), "nor the leg of the one net of a relay");
    let (name, token, ends) = pairs.draw_in(&HOME, &LAB, &LAPTOP, NOW).expect("a leg");
    assert_eq!((name.as_str(), ends), (made.name.as_str(), NOW + DRAWN_MS));
    let (pair, digest, asker) = pairs.find_drawn(&name, Some(&token), NOW).expect("the token");
    assert_eq!(asker, LAPTOP);
    assert!(pairs.find_drawn(&name, Some(&token), ends).is_none(), "past its end");
    assert_eq!(pairs.spend_drawn(&pair, &digest, NOW), Leg::Taken);
    assert_eq!(pairs.spend_drawn(&pair, &digest, NOW), Leg::Refused, "once");
    assert!(made.connect.is_empty() && pairs.find(&name, Role::Connect, Some(""), NOW).is_none(), "no connect token");
}

#[test]
fn a_node_that_is_not_joined_gets_no_leg() {
    let pairs = Files::default().open(NOW);
    pairs.make_in(NOW, Net { owner: HOME, member: LAB }).unwrap();
    assert_eq!(pairs.draw_in(&HOME, &LAB, &LAPTOP, NOW), Err(NoLeg::NoPair));
}

/// Past its bound, the pair of a key with no node makes room; when each has
/// a node, no pair is made and none ends.
#[test]
fn a_key_past_its_pairs_takes_the_place_of_its_own_idle_one() {
    let pairs = Files::default().open(NOW);
    let lab = Net { owner: HOME, member: LAB };
    let idle = pairs.make_in(NOW, lab).unwrap();
    for n in 1..PER_KEY as u64 {
        joined(&pairs, HOME, LAB, NOW + n);
    }
    joined(&pairs, HOME, LAB, NOW + 10);
    assert!(pairs.named(&idle.name).is_none(), "the idle one made room");
    assert_eq!(pairs.make_in(NOW + 11, lab).err(), Some(NoPair::Full));
    assert_eq!(pairs.in_nets(), PER_KEY);
    joined(&pairs, OTHER, LAB, NOW + 12);
    assert_eq!(pairs.in_nets(), PER_KEY + 1, "the same key in another net has places of its own");
}

#[test]
fn a_net_has_a_bound_and_no_place_of_another_net_or_of_the_table() {
    let pairs = Files::default().open(NOW).with_room(1);
    for n in 0..PER_NET {
        let mut member = [0; 32];
        member[..8].copy_from_slice(&(n as u64).to_be_bytes());
        joined(&pairs, HOME, member, NOW);
    }
    assert_eq!(pairs.make_in(NOW, Net { owner: HOME, member: LAPTOP }).err(), Some(NoPair::Full));
    joined(&pairs, OTHER, LAPTOP, NOW);
    assert!(pairs.make(NOW).is_ok(), "the table of the other pairs has its one place");
    assert!(matches!(pairs.make(NOW), Err(NotMade::Full)));
}

/// A key that left: its pairs end and the tokens that it drew are refused;
/// the pairs and tokens of the others stay.
#[test]
fn what_a_key_that_left_made_and_drew_ends() {
    let files = Files::default();
    let pairs = files.open(NOW);
    let (lab, laptop) = (joined(&pairs, HOME, LAB, NOW), joined(&pairs, HOME, LAPTOP, NOW));
    let elsewhere = joined(&pairs, OTHER, LAPTOP, NOW);
    let (_, theirs, _) = pairs.draw_in(&HOME, &LAB, &LAPTOP, NOW).unwrap();
    let (_, own, _) = pairs.draw_in(&HOME, &LAB, &LAB, NOW).unwrap();
    let stay = pairs.part(&HOME, &|key| *key == LAB, 1008, "gone");
    assert_eq!(stay.iter().map(|pair| pair.name.as_str()).collect::<Vec<_>>(), [lab.name.as_str()]);
    assert!(pairs.find(&laptop.name, Role::Node, Some(&laptop.node), NOW).is_none(), "its pair ended");
    assert!(pairs.find_drawn(&lab.name, Some(&theirs), NOW).is_none(), "its token is refused");
    assert!(pairs.find_drawn(&lab.name, Some(&own), NOW).is_some(), "the token of a member stays");
    assert!(pairs.named(&elsewhere.name).is_some(), "the pair in the other net stays");
    assert!(!String::from_utf8_lossy(&lock(&files.0)[&HOME]).contains(&laptop.name), "and the file has it no more");
}

/// A restart: the pairs come back with their nets, their node tokens work,
/// and no token of a leg does. No file has a token.
#[test]
fn the_pairs_of_a_net_come_back_from_their_file() {
    let files = Files::default();
    let pairs = files.open(NOW);
    let made = joined(&pairs, HOME, LAB, NOW);
    let (_, leg, _) = pairs.draw_in(&HOME, &LAB, &LAPTOP, NOW).unwrap();
    let text = String::from_utf8(lock(&files.0)[&HOME].clone()).unwrap();
    assert!(!text.contains(&made.node) && !text.contains(&made.stop) && !text.contains(&leg), "{text}");

    let again = files.open(NOW + 1_000);
    assert_eq!(again.owners(), [HOME]);
    let pair = again.find(&made.name, Role::Node, Some(&made.node), NOW + 1_000).expect("the old pair");
    assert_eq!(pair.net(), Some(&Net { owner: HOME, member: LAB }));
    assert!(again.find_drawn(&made.name, Some(&leg), NOW + 1_000).is_none());
    assert!(again.part(&HOME, &|_| false, 1008, "gone").is_empty());
    assert!(lock(&files.0).is_empty(), "a net with no pair has no file");
}

#[test]
fn a_write_that_fails_makes_no_pair() {
    let keep: KeepNet = Arc::new(|_: &[u8; 32], _: Option<&[u8]>| Err("no space".to_string()));
    let (pairs, _): (Pairs<Node>, _) = Pairs::new(counted()).with_nets(keep, &[], NOW);
    let made = pairs.make_in(NOW, Net { owner: HOME, member: LAB });
    assert_eq!(made.err(), Some(NoPair::Failed("no space".into())));
    assert_eq!(pairs.in_nets(), 0);
}

/// Machines that come and go for a year: each expired pair leaves the table
/// and the file, which stays within its bound, so that the next start reads it.
#[test]
fn expired_pairs_leave_the_table_and_the_file() {
    let files = Files::default();
    let pairs = files.open(NOW);
    let mut now = NOW;
    for round in 0..60 {
        for n in 0..PER_NET as u64 {
            let mut member = [0; 32];
            member[..8].copy_from_slice(&n.to_be_bytes());
            pairs.make_in(now, Net { owner: HOME, member }).expect("a pair");
        }
        assert_eq!(pairs.in_nets(), PER_NET, "round {round}");
        assert!((lock(&files.0)[&HOME].len() as u64) < NET_FILE_MOST);
        now += LIFETIME_MS;
    }
    assert_eq!(files.open(now - 1).in_nets(), PER_NET);
}

/// A save leaves out a pair that expired and that nothing pruned.
#[test]
fn a_write_leaves_out_an_expired_pair() {
    let files = Files::default();
    let pairs = files.open(NOW);
    let old = pairs.make_in(NOW, Net { owner: HOME, member: LAB }).unwrap();
    let new = pairs.make_in(NOW + 1_000, Net { owner: HOME, member: LAPTOP }).unwrap();
    assert!(pairs.renew(&new.name, NOW + LIFETIME_MS).unwrap().is_some());
    let text = String::from_utf8(lock(&files.0)[&HOME].clone()).unwrap();
    assert!(text.contains(&new.name) && !text.contains(&old.name), "{text}");
}

/// The file of one net that cannot be used takes no pair of another with it.
#[test]
fn a_bad_file_of_one_net_leaves_the_pairs_of_the_others() {
    let files = Files::default();
    let made = files.open(NOW).make_in(NOW, Net { owner: HOME, member: LAB }).unwrap();
    let good = String::from_utf8(lock(&files.0)[&HOME].clone()).unwrap();
    let keep: KeepNet = Arc::new(|_: &[u8; 32], _: Option<&[u8]>| Ok(()));
    let kept = [(OTHER, "{".to_string()), (LAPTOP, good.clone()), (HOME, good)];
    let (pairs, bad): (Pairs<Node>, _) = Pairs::new(counted()).with_nets(keep, &kept, NOW);
    assert_eq!(bad.iter().map(|(owner, _)| *owner).collect::<Vec<_>>(), [OTHER, LAPTOP], "{bad:?}");
    assert!(pairs.named(&made.name).is_some());
    assert_eq!(pairs.owners(), [HOME]);
}
