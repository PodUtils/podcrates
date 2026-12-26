//! A runtime of tokio whose threads give free memory back when the work
//! pauses.
//!
//! A free block stays with the thread that took it, and a thread that sleeps
//! gives nothing back. So one task waits for a free, then for a pause, and
//! then lets each worker thread give back its own memory. With no free there
//! is no timer: an idle program does not wake.

extern crate std;

use std::cell::Cell;
use std::io;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::sync::Notify;

use crate::FREES;

/// The work pauses when no thread freed a block for this time.
const PAUSE: Duration = Duration::from_secs(1);
/// With no pause, memory goes back after this time.
const BUSY: Duration = Duration::from_secs(10);
/// The least time from one round to the next, for a load with short pauses.
const GAP: Duration = Duration::from_secs(5);
/// How long a worker waits for the other ones, so that each takes one task.
const MEET: Duration = Duration::from_millis(2);
const TRIES: usize = 3;

/// The last round of any runtime: a thread can serve one after the other.
static ROUNDS: AtomicUsize = AtomicUsize::new(0);

std::thread_local! {
    /// The round in which this thread gave its memory back last.
    static ROUND: Cell<usize> = const { Cell::new(0) };
}

#[derive(Default)]
struct Keeper {
    /// The task waits for `wake`.
    waits: AtomicBool,
    wake: Notify,
    /// The time of the last look at the clock of the frees.
    look: AtomicUsize,
    round: AtomicUsize,
    /// The workers of this round that gave their memory back.
    done: AtomicUsize,
}

/// Build the runtime of `builder`. Its workers give free memory back one
/// second after the work pauses, and each ten seconds under a load.
///
/// It takes the `on_thread_park` of the builder, and turns the timer on. It
/// works with each flavour, and with more than one runtime. A runtime of the
/// current thread gives memory back while its `block_on` runs. With the
/// allocator of the system it builds the runtime and does no more.
pub fn runtime(builder: &mut Builder) -> io::Result<Runtime> {
    if crate::NAME == "system" {
        return builder.build();
    }
    let keeper = Arc::new(Keeper::default());
    let parked = keeper.clone();
    let runtime = builder.enable_time().on_thread_park(move || parked.parked()).build()?;
    runtime.spawn(keep(keeper));
    Ok(runtime)
}

impl Keeper {
    /// Look at the clock from here.
    fn look(&self) {
        self.look.store(FREES.now.fetch_add(1, Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
    }

    /// Whether a thread freed a block since the last look.
    fn freed(&self) -> bool {
        FREES.last.load(Ordering::Relaxed).wrapping_sub(self.look.load(Ordering::Relaxed)) <= usize::MAX / 2
    }

    /// A worker goes to sleep: wake the task when there was a free.
    fn parked(&self) {
        if self.waits.load(Ordering::Relaxed) && self.freed() && self.waits.swap(false, Ordering::AcqRel) {
            self.wake.notify_one();
        }
    }

    /// Give back the memory of this thread, one time in each round.
    fn give(&self) {
        let round = self.round.load(Ordering::Acquire);
        if ROUND.replace(round) != round {
            crate::idle();
            self.done.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// Let each worker give its memory back.
    async fn round(self: &Arc<Self>, workers: usize) {
        self.done.store(0, Ordering::Release);
        self.round.store(ROUNDS.fetch_add(1, Ordering::Relaxed).wrapping_add(1), Ordering::Release);
        for _ in 0..TRIES {
            let mut tasks = std::vec::Vec::with_capacity(workers);
            for _ in self.done.load(Ordering::Acquire)..workers {
                let keeper = self.clone();
                tasks.push(tokio::spawn(async move {
                    keeper.give();
                    let until = Instant::now() + MEET;
                    while keeper.done.load(Ordering::Acquire) < workers && Instant::now() < until {
                        std::thread::sleep(MEET / 20);
                    }
                }));
            }
            for task in tasks {
                let _ = task.await;
            }
            if self.done.load(Ordering::Acquire) >= workers {
                break;
            }
        }
    }
}

/// The task of one runtime. It ends with the runtime, and holds nothing that
/// keeps the runtime alive.
async fn keep(keeper: Arc<Keeper>) {
    let workers = Handle::current().metrics().num_workers();
    let mut last: Option<Instant> = None;
    keeper.look();
    loop {
        keeper.waits.store(true, Ordering::Release);
        keeper.wake.notified().await;
        let since = Instant::now();
        loop {
            keeper.look();
            tokio::time::sleep(PAUSE).await;
            let late = last.is_none_or(|last| last.elapsed() >= GAP);
            if late && (!keeper.freed() || since.elapsed() >= BUSY) {
                break;
            }
        }
        keeper.round(workers).await;
        last = Some(Instant::now());
        keeper.look();
    }
}
