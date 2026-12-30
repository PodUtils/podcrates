//! The way back to a better road while the session runs.
//!
//! The rule is that of the race. A road of a better rank takes the session
//! back when it greets no later than [`STAGGER`] after the current one: that
//! is its head start in the race. So the session ends on the road that a new
//! one would take, and the ranks have one order, so no two roads swing.
//!
//! Between two roads of one rank the speed decides. Both are dialled at the
//! same time and timed up to their greeting: the round trip of the link that
//! carries the session holds the queue of its own bytes, and each idle road
//! looks faster. A new dial over a loaded path waits in that queue too, so
//! the speeds count only while the session carries little.
//!
//! Each move doubles the wait for the next one.

use std::convert::Infallible;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::BoxedIo;
use pod_session::beside::{Offer, faster};
use tokio::sync::mpsc::Sender;
use tokio::time::{Instant, sleep, timeout_at};

use crate::health::lock;
use crate::ways::{Attempts, Greeting, STAGGER};
use crate::{Miss, Ways};

/// The wait between two probes, scaled by a random factor in [0.5, 1.5).
const PROBE_EVERY: u32 = 60;
/// The wait before the second probe, which the move needs.
const AGAIN: Duration = Duration::from_secs(2);
/// The moves double the wait up to 32 minutes; it starts again after so long
/// with no move.
const DOUBLED: u32 = 5;
const CALM: Duration = Duration::from_secs(2 * 3600);
/// The bytes in a second, both ways, over which the session loads its road.
const LOAD: u64 = 64 * 1024;

/// The moves to a better road, and when the last one was.
#[derive(Default)]
struct Moves {
    count: u32,
    last: Option<Instant>,
}

impl Moves {
    fn pause(&mut self) -> Duration {
        if self.last.is_some_and(|at| at.elapsed() >= CALM) {
            self.count = 0;
        }
        pod_core::backoff::backoff(1) * (PROBE_EVERY << self.count.min(DOUBLED))
    }
}

/// The bytes that the links carried up to an instant.
struct Mark(u64, Instant);

impl Mark {
    /// Whether the session loaded its road since the mark, which moves here.
    fn loaded(&mut self, bytes: u64) -> bool {
        let now = Instant::now();
        let (carried, took) = (bytes - self.0, now - self.1);
        *self = Mark(bytes, now);
        carried > LOAD * took.as_secs().max(1)
    }
}

/// How the current road did in a round of probes.
#[derive(Clone, Copy)]
enum Now {
    /// It greeted after this long, or did not yet, after this long.
    Took(Duration),
    /// It is a rescue road, or a new link does not come up on it.
    Any,
}

impl Ways {
    /// Offer a better road each time that one answers, for as long as the
    /// session runs.
    pub(crate) async fn probe(&self, offers: Sender<Offer<BoxedIo>>) -> Infallible {
        let moves = Arc::new(Mutex::new(Moves::default()));
        let bytes = || self.current.bytes.load(Ordering::Relaxed);
        loop {
            let pause = lock(&moves).pause();
            sleep(pause.saturating_sub(AGAIN)).await;
            // The far end has no layer, or the session does not resume.
            if offers.is_closed() {
                return std::future::pending().await;
            }
            let mut mark = Mark(bytes(), Instant::now());
            let mut found = None;
            for _ in 0..2 {
                sleep(AGAIN).await;
                let loaded = mark.loaded(bytes());
                let last = found;
                let Some((at, link)) = self.better(found, loaded).await else {
                    if let Some(at) = last {
                        let _ = offers.send(Offer::missed(at as u64)).await;
                    }
                    break;
                };
                found = Some(at);
                let (current, entry, moves) = (self.current.clone(), self.roads[at].clone(), moves.clone());
                let taken = move || {
                    current.took(at);
                    let mut moves = lock(&moves);
                    *moves = Moves { count: moves.count + 1, last: Some(Instant::now()) };
                    entry.emit("way.took", &entry.health());
                };
                let link = self.selected(at, true, link);
                let _ = offers.send(Offer::preferred(at as u64, link).on_move(taken)).await;
            }
        }
    }

    /// One round: a road better than the current one that greeted now, or
    /// `only` that road again.
    async fn better(&self, only: Option<usize>, loaded: bool) -> Option<(usize, Greeting)> {
        let on = self.current.on().filter(|on| on.carries)?;
        let (rank, now) = (self.ranks[on.at], Instant::now());
        let peer = |at: usize| self.ranks[at] == rank;
        let may = |at: usize| {
            let health = self.roads[at].health();
            at != on.at && self.takes(at) && health.asks(now, false) && health.short(now) == 0
        };
        let ask: Vec<usize> = (0..self.roads.len())
            .filter(|at| self.ranks[*at] < rank || peer(*at) && !loaded)
            .filter(|at| only.is_none_or(|only| only == *at) && may(*at))
            .collect();
        if ask.is_empty() {
            return None;
        }
        let mut attempts = Attempts::default();
        ask.iter().for_each(|at| attempts.start(*at, &self.roads[*at]));
        // A rescue road costs a third party: it is not dialled for its time.
        let mut current = if rank.0 && !ask.iter().any(|at| peer(*at)) {
            Now::Any
        } else {
            attempts.start(on.at, &self.roads[on.at]);
            Now::Took(Duration::ZERO)
        };
        let mut timing = matches!(current, Now::Took(_));
        let mut greeted: Vec<(usize, Duration, Greeting)> = Vec::new();
        // The roads that greet within the head start of the first one.
        let mut until: Option<Instant> = None;
        while !attempts.slots.is_empty() {
            let next = attempts.next();
            let (at, result) = match until {
                None => next.await,
                Some(until) => match timeout_at(until, next).await {
                    Ok(next) => next,
                    Err(_) => break,
                },
            };
            match result {
                Ok(_) if at == on.at => (current, timing) = (Now::Took(now.elapsed()), false),
                Err(Miss::Again(..) | Miss::Over(..)) if at == on.at => (current, timing) = (Now::Any, false),
                Ok(link) => {
                    until.get_or_insert(Instant::now() + STAGGER);
                    greeted.push((at, now.elapsed(), link));
                }
                Err(_) => {}
            }
        }
        if timing {
            current = Now::Took(now.elapsed());
        }
        greeted.sort_by_key(|(at, took, _)| (self.ranks[*at], *took));
        greeted.into_iter().find_map(|(at, took, link)| {
            let better = match current {
                Now::Took(current) if peer(at) => faster(took, current),
                Now::Took(current) => took <= current + STAGGER,
                // The link of the session works: only the rank decides then.
                Now::Any => !peer(at),
            };
            better.then_some((at, link))
        })
    }
}
