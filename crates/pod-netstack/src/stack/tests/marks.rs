//! The mark of a full way to an app (T-4577): the reactor sets it and looks
//! again while the app makes room and looks for it, on two threads. One of them
//! sees the other, else the bytes wait for the next tick.

use std::sync::atomic::AtomicU32;

use super::*;

/// Miri runs each thread with weak memory, as ARM has it, so it needs few rounds.
const ROUNDS: u32 = if cfg!(miri) { 60 } else { 1_000_000 };

/// Memory that no cache holds whole (64 MiB). A store to it keeps each later
/// store of the processor back, so the mark goes out late, and a look that does
/// not wait for the mark comes first. With no such store some processors lose no
/// mark in 3,000,000 rounds, also with no fence.
const COLD: usize = if cfg!(miri) { 16 } else { 1 << 24 };

/// Wait until `turn` has `round`. The other side can have no processor while
/// this one spins, so a long wait gives its own away.
fn meet(turn: &AtomicU32, round: u32) {
    let mut spins = 0u32;
    while turn.load(Ordering::Acquire) != round {
        spins += 1;
        if cfg!(miri) || spins > 200 { std::thread::yield_now() } else { std::hint::spin_loop() }
    }
}

/// The marks that both sides miss, with a channel that has one place.
fn missed(set: impl Fn(&Mark, &dyn Fn() -> bool) -> bool, take: fn(&Mark) -> bool) -> u32 {
    let (tx, mut rx) = mpsc::channel::<u8>(1);
    let (mark, turn, done) = (Mark::default(), AtomicU32::new(0), AtomicU32::new(0));
    let kicks = AtomicBool::new(false);
    let cold: Vec<AtomicU32> = (0..COLD).map(|_| AtomicU32::new(0)).collect();
    let mut at = 1u64;
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for round in 1..=ROUNDS {
                meet(&turn, round);
                rx.try_recv().unwrap();
                kicks.store(take(&mark), Ordering::Relaxed);
                done.store(round, Ordering::Release);
            }
        });
        let mut missed = 0;
        for round in 1..=ROUNDS {
            tx.try_send(1).unwrap();
            turn.store(round, Ordering::Release);
            // The two sides meet at another place in each round.
            (0..round % 40).for_each(|_| std::hint::spin_loop());
            for _ in 0..round % 4 {
                at = at.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                cold[(at >> 33) as usize % COLD].store(round, Ordering::Relaxed);
            }
            let room = set(&mark, &|| tx.capacity() > 0);
            meet(&done, round);
            missed += u32::from(!room && !kicks.load(Ordering::Relaxed));
            mark.take();
        }
        missed
    })
}

#[test]
fn a_mark_and_the_room_do_not_miss_each_other() {
    assert_eq!(missed(|mark, look| mark.set_and(look), Mark::take), 0, "marks of {ROUNDS} are lost");
}

/// The other wait with no tick behind it: a write leaves its waker, then looks
/// for room again, while the reactor makes room and wakes. `AtomicWaker` keeps
/// the order of the two by itself.
#[test]
fn a_waker_and_the_room_do_not_miss_each_other() {
    struct Woken(AtomicBool);
    impl std::task::Wake for Woken {
        fn wake(self: Arc<Self>) {
            self.0.store(true, Ordering::Release);
        }
    }
    let rounds = ROUNDS.min(1_000_000);
    let (tx, mut rx) = mpsc::channel::<u8>(1);
    let (waker, turn, done) = (AtomicWaker::new(), AtomicU32::new(0), AtomicU32::new(0));
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for round in 1..=rounds {
                meet(&turn, round);
                rx.try_recv().unwrap();
                waker.wake();
                done.store(round, Ordering::Release);
            }
        });
        let woken = Arc::new(Woken(AtomicBool::new(false)));
        let own = std::task::Waker::from(woken.clone());
        for round in 1..=rounds {
            tx.try_send(1).unwrap();
            turn.store(round, Ordering::Release);
            (0..round % 40).for_each(|_| std::hint::spin_loop());
            waker.register(&own);
            let room = tx.capacity() > 0;
            meet(&done, round);
            assert!(room || woken.0.load(Ordering::Acquire), "round {round}: the write waits for ever");
            waker.take();
            woken.0.store(false, Ordering::Release);
        }
    });
}
