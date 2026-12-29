//! Race ordered destinations. Dropping the search drops all pending attempts.
//! A slow attempt holds back no other: the next one starts after a pause, or
//! at once after a miss, so no attempt is cut to make room.
use futures_util::stream::{FuturesUnordered, StreamExt};
use std::collections::VecDeque;
use std::future::Future;
use std::time::Duration;
use tokio::time::Instant;

/// The priority destinations start at once, side by side. The normal ones
/// start one after another, after a head start of the priority ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rank {
    Priority,
    Normal,
}

pub struct Limits {
    /// The most distinct destinations, the hint's among them.
    pub maximum: usize,
    /// The wait before the first normal destination. A miss ends it. With no
    /// priority destination there is none.
    pub head_start: Duration,
    /// The pause between two normal destinations. A miss ends it.
    pub stagger: Duration,
    pub deadline: Option<Instant>,
}

pub struct Outcome<S, W, E> {
    pub winner: Option<(S, W)>,
    /// In launch order. None means the winner or deadline cut this attempt.
    pub others: Vec<(S, Option<E>)>,
    pub expired: bool,
}

/// Ask the destinations of `order`, the priority ones first. The `hint` names
/// one more, which is asked at once. It has a place of its own in the maximum
/// until it speaks. It is never waited for alone: once nothing else runs, its
/// place goes to the next of the order.
pub async fn search<S, W, E, F>(
    order: impl IntoIterator<Item = (S, Rank)>,
    limits: Limits,
    hint: impl Future<Output = Option<S>>,
    mut ask: impl FnMut(S, Rank) -> F,
) -> Outcome<S, W, E>
where
    S: Clone + Eq,
    F: Future<Output = Result<W, E>>,
{
    let mut queue: VecDeque<_> = order.into_iter().collect();
    let mut running = FuturesUnordered::new();
    let mut out: Outcome<S, W, E> = Outcome { winner: None, others: Vec::new(), expired: false };
    let mut next = Instant::now();
    if queue.iter().any(|(_, rank)| *rank == Rank::Priority) {
        next += limits.head_start;
    }
    let mut hinted = false;
    tokio::pin!(hint);
    loop {
        if limits.deadline.is_some_and(|end| Instant::now() >= end) {
            out.expired = true;
            break;
        }
        let kept = !hinted && !running.is_empty() && limits.maximum > 1;
        let open = out.others.len() < limits.maximum - usize::from(kept);
        let start = queue.front().filter(|_| open).map(|(_, rank)| match rank {
            Rank::Priority => Instant::now(),
            Rank::Normal => next,
        });
        if start.is_none() && running.is_empty() {
            break;
        }
        tokio::select! {
            biased;
            found = &mut hint, if !hinted => {
                hinted = true;
                if let Some(s) = found
                    && out.others.len() < limits.maximum
                    && !out.others.iter().any(|(old, _)| *old == s)
                {
                    queue.retain(|(old, _)| *old != s);
                    queue.push_front((s, Rank::Priority));
                }
            }
            Some((i, result)) = running.next(), if !running.is_empty() => match result {
                Ok(value) => {
                    let (server, _) = out.others.remove(i);
                    out.winner = Some((server, value));
                    break;
                }
                Err(why) => {
                    out.others[i].1 = Some(why);
                    next = Instant::now();
                }
            },
            () = wait(start), if start.is_some() => {
                let (s, rank) = queue.pop_front().expect("a start has its destination");
                if out.others.iter().any(|(old, _)| *old == s) {
                    continue;
                }
                let i = out.others.len();
                out.others.push((s.clone(), None));
                let work = ask(s, rank);
                running.push(async move { (i, work.await) });
                if rank == Rank::Normal {
                    next = Instant::now() + limits.stagger;
                }
            }
            () = wait(limits.deadline) => {
                out.expired = true;
                break;
            }
        }
    }
    out
}

async fn wait(at: Option<Instant>) {
    match at {
        Some(at) if at <= Instant::now() => {}
        Some(at) => tokio::time::sleep_until(at).await,
        None => std::future::pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    fn limits(maximum: usize) -> Limits {
        Limits { maximum, head_start: 1500 * MS, stagger: 350 * MS, deadline: None }
    }

    /// The start of each attempt, in ms, of a search whose destinations are
    /// silent for 6 s; `quick` misses at once.
    async fn starts(maximum: usize, hint: Option<Duration>, quick: Option<u32>) -> Vec<(u32, u128)> {
        let begun = Instant::now();
        let mut seen = Vec::new();
        let order = (1..=9).map(|n| (n, if n < 3 { Rank::Priority } else { Rank::Normal }));
        let hint = async {
            match hint {
                Some(after) => {
                    tokio::time::sleep(after).await;
                    Some(77)
                }
                None => std::future::pending().await,
            }
        };
        let out: Outcome<u32, (), ()> = search(order, limits(maximum), hint, |n, _| {
            seen.push((n, begun.elapsed().as_millis()));
            async move {
                if quick != Some(n) {
                    tokio::time::sleep(6000 * MS).await;
                }
                Err(())
            }
        })
        .await;
        assert_eq!(out.others.len(), seen.len());
        seen
    }

    #[tokio::test(start_paused = true)]
    async fn a_normal_one_waits_for_the_head_start_or_for_a_miss() {
        let seen = starts(5, Some(6000 * MS), None).await;
        assert_eq!(seen[..4], [(1, 0), (2, 0), (3, 1500), (4, 1850)]);
        let seen = starts(5, Some(6000 * MS), Some(2)).await;
        assert_eq!(seen[..4], [(1, 0), (2, 0), (3, 0), (4, 350)], "a priority one missed");
    }

    #[tokio::test(start_paused = true)]
    async fn the_hint_has_a_place_of_its_own() {
        let seen = starts(5, Some(4000 * MS), None).await;
        assert_eq!(seen.len(), 5);
        assert_eq!(seen[4], (77, 4000), "the order was at its maximum before");
        let seen = starts(5, None, None).await;
        assert_eq!(seen.iter().map(|(n, _)| *n).collect::<Vec<_>>(), [1, 2, 3, 4, 5], "nothing waits for the hint");
    }
}
