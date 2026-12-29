//! Race ordered destinations. Dropping the search drops all pending attempts.
use futures_util::stream::{FuturesUnordered, StreamExt};
use std::collections::VecDeque;
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;

/// A priority destination starts without the stagger. One may keep running
/// outside the parallel limit after the grace period.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Rank {
    Extended,
    Priority,
    Normal,
}

pub struct Limits {
    pub parallel: usize,
    pub maximum: usize,
    pub stagger: Duration,
    pub grace: Duration,
    pub deadline: Option<Instant>,
}

/// A slow attempt can keep a resource for one more try.
pub struct Miss<E, R> {
    pub reason: E,
    pub retry: Option<R>,
}

pub struct Outcome<S, W, E> {
    pub winner: Option<(S, W)>,
    /// In launch order. None means the winner or deadline cut this attempt.
    pub others: Vec<(S, Option<E>)>,
    pub expired: bool,
}

/// Poll the hint alongside the attempts. Never wait for it alone.
/// Give slow destinations a second pass once all destinations start.
/// The maximum counts distinct destinations, including the hint.
pub async fn search<S, W, E, R, F>(
    order: impl IntoIterator<Item = (S, Rank)>,
    limits: Limits,
    hint: impl Future<Output = Option<S>>,
    mut ask: impl FnMut(S, Rank, Option<R>) -> F,
) -> Outcome<S, W, E>
where
    S: Clone + Eq,
    F: Future<Output = Result<W, Miss<E, R>>>,
{
    let mut queue: VecDeque<_> = order.into_iter().collect();
    let mut running = FuturesUnordered::new();
    let mut retries = VecDeque::new();
    let mut out: Outcome<S, W, E> = Outcome { winner: None, others: Vec::new(), expired: false };
    let mut extended = None;
    let mut launch = Instant::now();
    let mut hinted = false;
    let mut retried = Vec::new();
    tokio::pin!(hint);
    loop {
        if limits.deadline.is_some_and(|end| Instant::now() >= end) {
            out.expired = true;
            break;
        }
        if out.others.len() >= limits.maximum {
            queue.clear();
        }
        if queue.is_empty() && running.is_empty() && retries.is_empty() {
            break;
        }
        // Once all destinations have started, a hung priority attempt
        // must not prevent the other slots from doing a second pass.
        let second = queue.is_empty();
        let spare = extended.is_some_and(|(_, at)| Instant::now() >= at);
        let waiting = if second { !retries.is_empty() } else { !queue.is_empty() };
        let room = running.len() < limits.parallel.max(1) + usize::from(spare);
        let immediate = second || queue.front().is_some_and(|(_, rank)| *rank != Rank::Normal);
        let wake = if room {
            Some(if immediate { Instant::now() } else { launch })
        } else {
            extended.filter(|_| !spare).map(|(_, at)| at)
        };
        tokio::select! {
            biased;
            result = &mut hint, if !hinted && out.others.len() < limits.maximum => {
                hinted = true;
                if let Some(s) = result
                    && !queue.iter().any(|(old,r)| old == &s && *r != Rank::Normal)
                    && !out.others.iter().any(|(old,_)| old == &s)
                {
                    queue.retain(|(old,_)| old != &s);
                    let at = queue.iter().take_while(|(_,r)| *r == Rank::Priority).count();
                    queue.insert(at, (s, Rank::Priority));
                }
            }
            Some((i,result)) = running.next(), if !running.is_empty() => {
                if extended.is_some_and(|(id,_)| id == i) {
                    extended = None;
                }
                match result {
                    Ok(value) => {
                        let (server,_) = out.others.remove(i);
                        out.winner = Some((server,value));
                        break;
                    }
                    Err(Miss{reason,retry}) => {
                        out.others[i].1 = Some(reason);
                        if !retried.contains(&i) && let Some(r) = retry {
                            retries.push_back((i,r));
                        }
                    }
                }
                launch = Instant::now();
            }
            _ = wait(wake), if waiting && wake.is_some() => {
                let (i,server,rank,retry) = if second {
                    let (i,r) = retries.pop_front().unwrap();
                    retried.push(i);
                    out.others[i].1 = None;
                    (i, out.others[i].0.clone(), Rank::Priority, Some(r))
                } else {
                    let (s,rank) = queue.pop_front().unwrap();
                    if out.others.iter().any(|(old,_)| old == &s) {
                        continue;
                    }
                    let i = out.others.len();
                    out.others.push((s.clone(),None));
                    if rank == Rank::Extended {
                        extended = Some((i, Instant::now() + limits.grace));
                    }
                    (i,s,rank,None)
                };
                let work = ask(server,rank,retry);
                running.push(async move { (i,work.await) });
                launch = Instant::now() + limits.stagger;
            }
            _ = wait(limits.deadline) => {
                out.expired = true;
                break;
            }
        }
    }
    out
}

async fn wait(at: Option<Instant>) {
    if let Some(at) = at {
        if at > Instant::now() {
            tokio::time::sleep_until(at).await;
        }
    } else {
        std::future::pending().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test(start_paused = true)]
    async fn a_second_pass_retains_results_and_reuses_the_resource() {
        let limits = Limits { parallel: 2, maximum: 3, stagger: Duration::ZERO, grace: Duration::ZERO, deadline: None };
        let result = search([(1, Rank::Normal), (2, Rank::Normal)], limits, async { None }, |n, _, retry| async move {
            if let Some(r) = retry { Ok(r) } else { Err(Miss { reason: n, retry: (n == 2).then_some(42) }) }
        })
        .await;
        assert_eq!(result.winner, Some((2, 42)));
        assert_eq!(result.others, vec![(1, Some(1))]);
    }
}
