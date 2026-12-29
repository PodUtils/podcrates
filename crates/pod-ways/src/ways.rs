use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo, Events};
use pod_session::{Ended, client, resume::Next};
use tokio::time::{Instant, sleep, timeout};

use crate::health::{Entry, Selected};
use crate::{Facts, Health, Miss, Road};

const STAGGER: Duration = Duration::from_secs(2);
const RESCUE: Duration = Duration::from_secs(5);

type Greeting = client::Greeted<BoxedIo>;

async fn greet(entry: &Entry) -> Result<Greeting, Miss> {
    let health = entry.health();
    if let Some(miss @ Miss::Over(_)) = health.failure {
        return Err(miss);
    }
    let start = Instant::now();
    let attempt = async {
        let link = entry.road.link().await?;
        let greeting = client::greeted(link).await.map_err(|e| Miss::Again(e.to_string()))?;
        if greeting.layer() {
            Ok(greeting)
        } else {
            Err(Miss::Again("The road did not give a session greeting.".into()))
        }
    };
    let timed = timeout(health.bound, attempt).await;
    let expired = timed.is_err();
    let result = timed.unwrap_or_else(|_| Err(Miss::Again("The road timed out before the greeting.".into())));
    entry.observe(result.as_ref().map(|_| start.elapsed()), expired.then_some(health.bound))?;
    result
}

/// Attempts live inside the race. Returning or cancelling it drops every loser.
#[derive(Default)]
struct Attempts<'a> {
    slots: Vec<(usize, BoxFuture<'a, Result<Greeting, Miss>>)>,
}

impl<'a> Attempts<'a> {
    fn start(&mut self, at: usize, entry: &'a Entry) {
        self.slots.push((at, Box::pin(greet(entry))));
    }
    async fn next(&mut self) -> (usize, Result<Greeting, Miss>) {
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

/// A lane starts its next road early if its immediate predecessor failed.
async fn lane(roads: &[Arc<Entry>], start: usize, end: usize) -> Option<Winner> {
    let mut attempts = Attempts::default();
    let mut next = start;
    let mut launch = Instant::now();
    while next < end || !attempts.slots.is_empty() {
        if next < end && launch <= Instant::now() {
            attempts.start(next, &roads[next]);
            next += 1;
            launch = Instant::now() + STAGGER;
        }
        tokio::select! {
            biased;
            (at, result) = attempts.next() => match result {
                Ok(link) => return Some((at, link)),
                Err(_) if at + 1 == next => launch = Instant::now(),
                Err(_) => {}
            },
            () = tokio::time::sleep_until(launch), if next < end => {}
        }
    }
    None
}

/// Client road choice and observations for one connection.
pub struct Ways {
    roads: Vec<Arc<Entry>>,
    rescue: usize,
}

impl Ways {
    /// Named roads come first in each group. Unlisted roads follow by cost.
    pub fn new(mut roads: Vec<Arc<dyn Road>>, order: &[String], events: Arc<dyn Events>) -> Self {
        roads.sort_by_key(|r| {
            let facts = r.facts();
            (facts.rescue_only, order.iter().position(|id| *id == facts.id).unwrap_or(usize::MAX), facts.cost)
        });
        let rescue = roads.partition_point(|r| !r.facts().rescue_only);
        let now = Instant::now();
        let roads = roads.into_iter().map(|r| Arc::new(Entry::new(r, events.clone(), now))).collect();
        Self { roads, rescue }
    }

    pub fn health(&self) -> Vec<(&Facts, Health)> {
        self.roads.iter().map(|entry| (entry.road.facts(), entry.health())).collect()
    }

    /// Reach the greeting on each eligible road, including rescue roads.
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

    /// Select a stream for the first handshake or for a resume.
    pub async fn link(&self) -> Result<BoxedIo, Miss> {
        let ordinary = lane(&self.roads, 0, self.rescue);
        let rescue = lane(&self.roads, self.rescue, self.roads.len());
        tokio::pin!(ordinary, rescue);
        let won = tokio::select! {
            biased;
            result = &mut ordinary => match result { Some(won) => Some(won), None => rescue.await },
            () = sleep(RESCUE) => tokio::select! {
                biased;
                result = &mut ordinary => match result { Some(won) => Some(won), None => rescue.await },
                result = &mut rescue => match result { Some(won) => Some(won), None => ordinary.await },
            }
        };
        let Some((at, greeting)) = won else {
            let health = self.health();
            let retired = health.iter().all(|(_, h)| matches!(h.failure, Some(Miss::Over(_))));
            let reasons: Vec<_> = health
                .iter()
                .filter_map(|(facts, h)| h.failure.as_ref().map(|miss| format!("{}: {miss}", facts.id)))
                .collect();
            let reason = if reasons.is_empty() { "No road gave a greeting.".into() } else { reasons.join(". ") };
            return Err(if retired { Miss::Over(reason) } else { Miss::Again(reason) });
        };
        let entry = self.roads[at].clone();
        entry.emit("way.took", &entry.health());
        Ok(Box::new(Selected { entry, link: greeting.rewound(), lost: false }))
    }

    /// Pass this closure to `pod_session::resume::run`.
    pub fn connect<'a>(&'a self) -> impl FnMut(&Ended) -> BoxFuture<'a, Next<BoxedIo>> {
        move |_| {
            Box::pin(async {
                match self.link().await {
                    Ok(link) => Next::Link(link),
                    Err(Miss::Again(reason)) => Next::Retry(reason),
                    Err(Miss::Over(reason)) => Next::Stop(reason),
                }
            })
        }
    }
}
