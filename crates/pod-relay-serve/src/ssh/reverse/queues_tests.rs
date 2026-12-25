//! The bounds of the queues to the operators: one operator's own, the bound
//! that falls as the sum rises, and the sum.

use super::*;

const MIB: usize = 1 << 20;
const FRAME: usize = 64 * 1024;

/// An operator that reads nothing: the rooms of its frames.
#[derive(Default)]
struct Slow(Vec<Room>);

impl Slow {
    fn waiting(&self) -> usize {
        self.0.iter().map(|room| room.cost).sum()
    }

    /// One frame more, unless a bound refuses it.
    fn frame(&mut self, queues: &Arc<Queues>) -> bool {
        let room = queues.take(self.waiting(), FRAME);
        let taken = room.is_some();
        self.0.extend(room);
        taken
    }

    /// Frames until a bound refuses one: the bytes that wait then.
    fn fill(&mut self, queues: &Arc<Queues>) -> usize {
        while self.frame(queues) {}
        self.waiting()
    }
}

fn queues(one: usize, memory: usize) -> Arc<Queues> {
    Arc::new(Queues::new(one, Some(memory as u64)))
}

#[test]
fn one_slow_operator_holds_its_own_bound_and_gives_it_back() {
    let queues = Arc::new(Queues::default());
    assert_eq!(queues.one(), QUEUE);
    let mut slow = Slow::default();
    assert_eq!(slow.fill(&queues), QUEUE);
    assert_eq!(queues.held(), QUEUE);
    drop(slow);
    assert_eq!(queues.held(), 0, "each byte went back");
}

/// However many operators read nothing, the sum stays under the second mark
/// and one frame of each; the bytes of those that hold 1 MiB are never taken
/// by those that hold more.
#[test]
fn the_sum_stays_under_the_ceiling_with_a_thousand_slow_operators() {
    let queues = Arc::new(Queues::default());
    let memory = MEMORY as usize;
    let mut slow: Vec<Slow> = Vec::new();
    for _ in 0..1000 {
        let mut one = Slow::default();
        one.fill(&queues);
        slow.push(one);
    }
    // Each one again, as the bound moved since.
    slow.iter_mut().for_each(|one| {
        one.fill(&queues);
    });
    assert!(queues.held() <= memory / 4 * 3 + slow.len() * FRAME, "{} bytes wait", queues.held());
    assert!(queues.held() < memory, "{} bytes wait", queues.held());
    assert!(slow.iter().all(|one| one.waiting() >= FRAME), "each operator takes a frame");
}

/// The bound falls as the sum rises, so the operator with the most bytes meets
/// it first, and one with 1 MiB or less goes on.
#[test]
fn the_slowest_operator_meets_the_bound_first() {
    // The first mark is 16 MiB, the second one 24 MiB.
    let queues = queues(8 * MIB, 32 * MIB);
    let (mut slowest, mut reader) = (Slow::default(), Slow::default());
    assert_eq!(slowest.fill(&queues), 8 * MIB, "alone, it has the whole of its bound");
    let mut others: Vec<Slow> = (0..4).map(|_| Slow::default()).collect();
    for other in &mut others {
        while other.waiting() < 2 * MIB && other.frame(&queues) {}
    }
    assert!(!slowest.frame(&queues), "8 MiB wait for it, and the bound fell");
    for _ in 0..MIB / FRAME {
        assert!(reader.frame(&queues), "an operator with 1 MiB or less goes on");
    }
    // The slowest one's session ended: its room is of the others.
    drop(slowest);
    assert!(reader.frame(&queues), "there is room for more than 1 MiB again");
}

#[test]
fn a_bound_of_one_operator_is_from_1_mib_to_the_first_mark() {
    assert_eq!(queues(1, 640 * MIB).one(), BOUND);
    assert_eq!(queues(8 * MIB, 640 * MIB).one(), 8 * MIB);
    assert_eq!(queues(8 * MIB, 8 * MIB).one(), 4 * MIB, "half of a small ceiling");
    assert_eq!(queues(8 * MIB, MIB).one(), BOUND, "never under what each relay holds");
    assert_eq!(Queues::new(64 * MIB, None).one(), 64 * MIB, "no ceiling, no bound of the sum");
}
