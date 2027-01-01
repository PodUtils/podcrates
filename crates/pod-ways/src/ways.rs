//! The roads of a client and the race between them.

use std::collections::VecDeque;
use std::future::poll_fn;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::Poll;
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Events};
use pod_session::{Settings, client};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};
use tokio::time::{Instant, sleep, sleep_until, timeout};

use crate::health::{Current, Entry, Selected};
use crate::{Cause, Facts, Health, Miss, Road};

pub(crate) const STAGGER: Duration = Duration::from_secs(2);
const RESCUE: Duration = Duration::from_secs(5);
/// The wait before a road that failed is dialled again in the same race.
const REDIAL: Duration = Duration::from_secs(5);

pub(crate) type Greeting = client::Greeted<BoxedIo>;

pub(crate) async fn greet(entry: &Entry) -> Result<Greeting, Miss> {
    let available = || {
        if entry.spent() { Err(Miss::Over(Cause::Config, crate::limit::REACHED.into())) } else { Ok(()) }
    };
    available()?;
    if let Some(miss) = entry.busy() {
        return Err(miss);
    }
    let adaptive = entry.health().bound;
    let bound = entry.road.facts().greeting_limit.map_or(adaptive, |limit| limit.min(adaptive));
    let start = Instant::now();
    // A road that gave a link reaches its server: the node is what is silent.
    let opened = AtomicBool::new(false);
    let attempt = async {
        let link = entry.road.link().await?;
        opened.store(true, Ordering::Relaxed);
        let greeting = client::greeted(link).await.map_err(|e| Miss::Again(Cause::Offline, e.to_string()))?;
        if greeting.layer() {
            Ok(greeting)
        } else {
            Err(Miss::Again(Cause::Away, "The road did not give a session greeting.".into()))
        }
    };
    let timed = timeout(bound, attempt).await;
    let expired = timed.is_err();
    let cause = if opened.into_inner() { Cause::Offline } else { Cause::Away };
    let result = timed.unwrap_or_else(|_| Err(Miss::Again(cause, "The road timed out before the greeting.".into())));
    available()?;
    entry.observe(result.as_ref().map(|_| start.elapsed()), expired.then_some(bound));
    result
}

/// Attempts live inside the race. Returning or cancelling it drops every loser.
#[derive(Default)]
pub(crate) struct Attempts<'a> {
    pub slots: Vec<(usize, BoxFuture<'a, Result<Greeting, Miss>>)>,
}

impl<'a> Attempts<'a> {
    pub fn start(&mut self, at: usize, entry: &'a Entry) {
        self.slots.push((at, Box::pin(greet(entry))));
    }
    pub async fn next(&mut self) -> (usize, Result<Greeting, Miss>) {
        poll_fn(|cx| {
            for (slot, (_, attempt)) in self.slots.iter_mut().enumerate() {
                if let Poll::Ready(result) = attempt.as_mut().poll(cx) {
                    let (at, _) = self.slots.swap_remove(slot);
                    return Poll::Ready((at, result));
                }
            }
            Poll::Pending
        })
        .await
    }
}

type Winner = (usize, Greeting);

/// Whether a road that failed is dialled again in the same race.
fn dials_again(miss: &Miss) -> bool {
    match miss {
        Miss::Again(..) => true,
        Miss::Busy(..) => miss.wait() <= REDIAL,
        Miss::Over(..) => false,
    }
}

/// A lane starts its next road early if its immediate predecessor failed.
async fn lane(roads: &[Arc<Entry>], order: &[usize], failed: &UnboundedSender<usize>) -> Option<Winner> {
    let mut attempts = Attempts::default();
    let mut next = 0;
    let mut launch = Instant::now();
    while next < order.len() || !attempts.slots.is_empty() {
        if next < order.len() && launch <= Instant::now() {
            let entry = &roads[order[next]];
            attempts.start(order[next], entry);
            next += 1;
            launch = Instant::now() + if entry.health().doubt { Duration::ZERO } else { STAGGER };
        }
        tokio::select! {
            biased;
            (at, result) = attempts.next() => match result {
                Ok(link) => return Some((at, link)),
                Err(miss) => {
                    if dials_again(&miss) {
                        let _ = failed.send(at);
                    }
                    if at == order[next - 1] {
                        launch = Instant::now();
                    }
                }
            },
            () = sleep_until(launch), if next < order.len() => {}
        }
    }
    None
}

/// Dial the roads that `failed` in a race again, for as long as it goes on. A
/// road that hangs up to its bound of 24 s must not keep the session from one
/// that came back.
async fn again(roads: &[Arc<Entry>], mut failed: UnboundedReceiver<usize>) -> Winner {
    let mut attempts = Attempts::default();
    let mut due: VecDeque<(Instant, usize)> = VecDeque::new();
    loop {
        let next = due.front().copied();
        tokio::select! {
            biased;
            (at, result) = attempts.next() => match result {
                Ok(link) => return (at, link),
                Err(miss) if dials_again(&miss) => due.push_back((Instant::now() + REDIAL, at)),
                Err(_) => {}
            },
            Some(at) = failed.recv() => due.push_back((Instant::now() + REDIAL, at)),
            Some((_, at)) = async { sleep_until(next?.0).await; next } => {
                due.pop_front();
                attempts.start(at, &roads[at]);
            }
            else => return std::future::pending().await,
        }
    }
}

/// The rank of a road: the rescue group last, then the place in the caller's
/// order, then the cost.
pub(crate) type Rank = (bool, usize, u32);

impl Facts {
    pub(crate) fn rank(&self, order: &[String]) -> Rank {
        (self.rescue_only, order.iter().position(|id| *id == self.id).unwrap_or(usize::MAX), self.cost)
    }
}

/// Client road choice and observations for one connection.
pub struct Ways {
    pub(crate) roads: Vec<Arc<Entry>>,
    pub(crate) ranks: Vec<Rank>,
    pub(crate) current: Arc<Current>,
    pub(crate) skipped: Vec<(Facts, crate::measure::Permission)>,
    pub(crate) sealed: bool,
}

impl Ways {
    /// Named roads come first in each group. Unlisted roads follow by cost.
    pub fn new(mut roads: Vec<Arc<dyn Road>>, order: &[String], events: Arc<dyn Events>) -> Self {
        let rank = |road: &Arc<dyn Road>| road.facts().rank(order);
        roads.sort_by_key(rank);
        let ranks = roads.iter().map(rank).collect();
        let now = Instant::now();
        let roads = roads.into_iter().map(|r| Arc::new(Entry::new(r, events.clone(), now))).collect();
        Self { roads, ranks, current: Arc::default(), skipped: Vec::new(), sealed: false }
    }

    /// The session of this connection is sealed end to end above the layer,
    /// from its first byte to its last. Without it, no road with
    /// [`Facts::sealed_only`] is dialled for the session: not at its start,
    /// not at a resume and not for a move. The seal is part of the bytes
    /// that the layer carries, so a move does not change it.
    pub fn sealed(mut self) -> Self {
        self.sealed = true;
        self
    }

    /// Whether the session may go over road `at`.
    pub(crate) fn takes(&self, at: usize) -> bool {
        !self.roads[at].spent() && (self.sealed || !self.roads[at].road.facts().sealed_only)
    }

    /// `given` for `pod_session::client::start`: the buffer of the session
    /// holds the largest window of its roads. The features are agreed on the
    /// first link and stay for each later one; the window and the bytes at
    /// which a link moves are those of the road of each link.
    pub fn settings(&self, given: Settings) -> Settings {
        let windows =
            (0..self.roads.len()).filter(|at| self.takes(*at)).filter_map(|at| self.roads[at].road.limits().window);
        Settings { replay_capacity: windows.fold(given.replay_capacity, usize::max), ..given }
    }

    /// A snapshot of all roads in rank order, including ineligible roads.
    pub fn health(&self) -> Vec<(&Facts, Health)> {
        self.roads.iter().map(|entry| (entry.road.facts(), entry.health())).collect()
    }

    /// The road that carries the session, or the last one that did.
    pub fn current(&self) -> Option<&Facts> {
        self.current.on().map(|on| self.roads[on.at].road.facts())
    }

    /// The road `id` has a new pair, key or ticket: a refusal of the old one
    /// no longer holds it back.
    pub fn renew(&self, id: &str) {
        self.roads.iter().filter(|entry| entry.road.facts().id == id).for_each(|entry| entry.renew());
    }

    /// The caller saw the road `id` away a moment ago, as in another process:
    /// a race starts the road behind it at the same time, and not 2 s later.
    /// The order stays. A greeting of the road ends this.
    pub fn doubt(&self, id: &str) {
        self.roads.iter().filter(|entry| entry.road.facts().id == id).for_each(|entry| entry.doubt());
    }

    /// Reach the greeting on each road, including roads that need a seal.
    /// This updates health. A spent road fails without a dial.
    pub async fn test(&self) -> Vec<(&Facts, Result<(), Miss>)> {
        let mut attempts = Attempts::default();
        for (at, entry) in self.roads.iter().enumerate() {
            attempts.start(at, entry);
        }
        let mut results = Vec::new();
        while !attempts.slots.is_empty() {
            let (at, result) = attempts.next().await;
            results.push((at, result.map(drop)));
        }
        results.sort_by_key(|(at, _)| *at);
        results.into_iter().map(|(at, result)| (self.roads[at].road.facts(), result)).collect()
    }

    /// The ordinary lane and the rescue lane of a race now. A road whose last
    /// link did not live goes behind its group, and after two such links
    /// behind the rescue roads: it greets, and carries nothing.
    fn lanes(&self) -> [Vec<usize>; 2] {
        let now = Instant::now();
        let health: Vec<_> = self.roads.iter().map(|entry| entry.health()).collect();
        let mut order: Vec<usize> = (0..self.roads.len()).filter(|at| self.takes(*at)).collect();
        let last = !order.iter().any(|at| health[*at].asks(now, false));
        order.retain(|at| health[*at].asks(now, last));
        order.sort_by_key(|at| health[*at].short(now).min(2));
        let rescue = |at: &usize| self.ranks[*at].0 || health[*at].short(now) >= 2;
        let (rescue, ordinary) = order.into_iter().partition(rescue);
        [ordinary, rescue]
    }

    /// Select a stream for the first handshake. [`Ways::carry`] then runs the
    /// session. An empty list gives [`Miss::Over`] with [`Cause::Away`].
    /// A list that needs a seal gives [`Cause::Config`]. If each eligible road
    /// spent its bytes, the cause is [`Cause::ByteLimit`].
    /// Otherwise a failed race gives [`Miss::Over`] only if each eligible
    /// road has a lasting refusal. The highest [`Cause`] wins. See [`Ways::health`].
    pub async fn link(&self) -> Result<BoxedIo, Miss> {
        self.choose().await.map(|(_, link)| link)
    }

    pub(crate) async fn choose(&self) -> Result<(usize, BoxedIo), Miss> {
        let [ordinary, rescue] = self.lanes();
        let (failed, again_failed) = mpsc::unbounded_channel();
        let ordinary = lane(&self.roads, &ordinary, &failed);
        let rescue = lane(&self.roads, &rescue, &failed);
        let first = async {
            tokio::pin!(ordinary, rescue);
            tokio::select! {
                biased;
                result = &mut ordinary => match result { Some(won) => Some(won), None => rescue.await },
                () = sleep(RESCUE) => tokio::select! {
                    biased;
                    result = &mut ordinary => match result { Some(won) => Some(won), None => rescue.await },
                    result = &mut rescue => match result { Some(won) => Some(won), None => ordinary.await },
                }
            }
        };
        let won = tokio::select! {
            biased;
            won = first => won,
            won = again(&self.roads, again_failed) => Some(won),
        };
        let Some((at, greeting)) = won else {
            let health: Vec<_> =
                self.health().into_iter().enumerate().filter(|(at, _)| self.takes(*at)).map(|(_, road)| road).collect();
            if health.is_empty() && self.roads.iter().any(|e| e.spent() && (self.sealed || !e.road.facts().sealed_only))
            {
                return Err(Miss::Over(Cause::ByteLimit, "Each eligible road reached its session byte limit.".into()));
            }
            if health.is_empty() && !self.roads.is_empty() {
                return Err(Miss::Over(Cause::Config, "Each road needs a session that is sealed end to end.".into()));
            }
            let refused = health.iter().all(|(_, h)| matches!(h.failure, Some(Miss::Over(..))));
            let reasons: Vec<_> = health
                .iter()
                .filter_map(|(facts, h)| h.failure.as_ref().map(|miss| format!("{}: {miss}", facts.id)))
                .collect();
            let reason = if reasons.is_empty() { "No road gave a greeting.".into() } else { reasons.join(". ") };
            let causes = health.iter().filter_map(|(_, h)| h.failure.as_ref().map(Miss::cause));
            let cause = causes.max().unwrap_or(Cause::Away);
            let waits = health.iter().filter_map(|(_, h)| h.failure.as_ref()?.retry_after());
            return Err(match cause {
                _ if refused => Miss::Over(cause, reason),
                Cause::Busy => Miss::Busy(waits.min(), reason),
                _ => Miss::Again(cause, reason),
            });
        };
        let entry = &self.roads[at];
        entry.emit("way.took", &entry.health());
        Ok((at, self.selected(at, false, greeting)))
    }

    pub(crate) fn selected(&self, index: usize, probe: bool, greeting: Greeting) -> BoxedIo {
        let at = (!probe).then_some(index);
        let link = Box::new(Selected { link: greeting.rewound(), current: self.current.clone(), at });
        let capped =
            self.roads.iter().filter(|e| self.sealed || !e.road.facts().sealed_only).all(|e| e.budget.is_some());
        crate::limit::wrap(link, self.roads[index].clone(), capped)
    }
}
