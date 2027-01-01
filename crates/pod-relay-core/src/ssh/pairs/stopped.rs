//! The pairs that their owner stopped. The table keeps a mark of each one
//! until the end that the pair had: its name, that end and the digest of its
//! node token. So a node that was away at the stop, and that shows the right
//! token, hears that its pair was stopped. The marks are in the file of the
//! pairs, so a restart keeps them; a table with no keep starts with none.

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::kept::is_pair_name;
use super::nets::PER_NET;
use super::{MAX_PAIRS, Pair, Pairs, Role, Sockets, digest, hex, lock, parse_digest, same};
use crate::contract::ssh::reverse::STOPPED;

/// The mark of a stopped pair.
struct Mark {
    /// The end that the pair had, in ms since the epoch: the mark goes then.
    expires: u64,
    /// The digest of its node token.
    node: [u8; 32],
    /// The owner of its net, whose file has the mark.
    owner: Option<[u8; 32]>,
}

/// The marks of a table, by the name of the pair.
#[derive(Default)]
pub(super) struct Marks(BTreeMap<String, Mark>);

/// A mark in the file of the pairs.
#[derive(Serialize, Deserialize)]
pub(super) struct KeptMark {
    name: String,
    expires: u64,
    node: String,
}

impl Marks {
    /// Mark `pair`, which its owner stops at `now_ms`, in a table of `room` pairs.
    pub(super) fn stop<S: Sockets>(&mut self, pair: &Pair<S>, room: usize, now_ms: u64) {
        let mark = Mark { expires: pair.expires_ms(), node: pair.digests[0], owner: pair.owner().copied() };
        self.add(pair.name.clone(), mark, room, now_ms);
    }

    /// Keep `mark` until its end. The pairs of no net have `room` marks, those
    /// of one net [`PER_NET`], and those of all nets [`MAX_PAIRS`].
    fn add(&mut self, name: String, mark: Mark, room: usize, now_ms: u64) {
        self.0.retain(|_, mark| mark.expires > now_ms);
        if mark.expires <= now_ms {
            return;
        }
        let owner = mark.owner;
        self.0.insert(name, mark);
        match owner {
            None => self.bound(room, |mark| mark.owner.is_none()),
            Some(_) => {
                self.bound(PER_NET, |mark| mark.owner == owner);
                self.bound(MAX_PAIRS, |mark| mark.owner.is_some());
            }
        }
    }

    /// Keep `most` marks of those that `of` takes. The mark with the latest end
    /// goes first: who makes and stops pairs to fill the table makes them after
    /// the pairs that are marked, so they end later and push out their own.
    fn bound(&mut self, most: usize, of: impl Fn(&Mark) -> bool) {
        while self.0.values().filter(|mark| of(mark)).count() > most {
            let last = self.0.iter().filter(|(_, mark)| of(mark)).max_by_key(|(_, mark)| mark.expires);
            let Some(name) = last.map(|(name, _)| name.clone()) else { return };
            self.0.remove(&name);
        }
    }

    /// The marks of the file of `owner` that have not ended at `now_ms`.
    pub(super) fn kept(&self, owner: Option<&[u8; 32]>, now_ms: u64) -> Vec<KeptMark> {
        let of = |mark: &Mark| mark.owner.as_ref() == owner && mark.expires > now_ms;
        let marks = self.0.iter().filter(|(_, mark)| of(mark));
        marks
            .map(|(name, mark)| KeptMark { name: name.clone(), expires: mark.expires, node: hex(&mark.node) })
            .collect()
    }

    /// Take the marks `kept` of the file of `owner`.
    pub(super) fn read(
        &mut self,
        kept: Vec<KeptMark>,
        owner: Option<[u8; 32]>,
        room: usize,
        now_ms: u64,
    ) -> Result<(), String> {
        for row in kept {
            let node = parse_digest(&row.node).filter(|_| is_pair_name(&row.name));
            let node = node.ok_or_else(|| format!("the stopped pair {:?}: not a name and a digest", row.name))?;
            self.add(row.name, Mark { expires: row.expires, node, owner }, room, now_ms);
        }
        Ok(())
    }

    /// The owners of the nets that have a mark.
    pub(super) fn owners(&self) -> impl Iterator<Item = [u8; 32]> {
        self.0.values().filter_map(|mark| mark.owner)
    }
}

impl<S: Sockets> Pairs<S> {
    /// End the pair `name` by the word of its owner at `now_ms`, as
    /// [`Pairs::end`], and mark it as stopped until its end. The caller checked
    /// the stop token. An error is a file that took no write: the pair has ended
    /// here, a restart can bring it back, and [`Pairs::stop_again`] writes again.
    pub fn stop(&self, name: &str, now_ms: u64) -> Option<Result<(bool, usize), String>> {
        let pair = {
            // One step for a request that looks for the pair, then for its mark.
            let mut map = lock(&self.map);
            let pair = map.remove(name)?;
            lock(&self.stopped).stop(&pair, self.room(), now_ms);
            pair
        };
        self.seen.store(now_ms, Ordering::SeqCst);
        let saved = self.save(pair.owner());
        let ended = pair.shut(STOPPED.code, STOPPED.reason);
        if saved.is_err() {
            let mut unwritten = lock(&self.unwritten);
            unwritten.retain(|_, pair| pair.expires_ms() > now_ms);
            unwritten.insert(pair.name.clone(), pair);
        }
        Some(saved.map(|()| ended))
    }

    /// Write the stop of the pair `name`, which the file did not take before, for
    /// its stop token `token`; `None` where no such stop waits.
    pub fn stop_again(&self, name: &str, token: Option<&str>, now_ms: u64) -> Option<Result<(), String>> {
        let pair = lock(&self.unwritten).get(name).cloned()?;
        if pair.expires_ms() <= now_ms || !token.is_some_and(|token| pair.takes(Role::Stop, token)) {
            return None;
        }
        let saved = self.save(pair.owner());
        if saved.is_ok() {
            lock(&self.unwritten).remove(name);
        }
        Some(saved)
    }

    /// Whether the owner stopped the pair `name`, before the end that it had,
    /// and `token` is its node token. An answer gives it to that token alone: for
    /// each other one, a stopped pair is a pair that nobody made.
    pub fn was_stopped(&self, name: &str, token: Option<&str>, now_ms: u64) -> bool {
        let Some(shown) = token.map(digest) else { return false };
        let marks = lock(&self.stopped);
        marks.0.get(name).is_some_and(|mark| same(&mark.node, &shown) && mark.expires > now_ms)
    }

    /// Whether `pair`, whose token the caller checked before it ended, was
    /// stopped by its owner.
    pub fn is_stopped(&self, pair: &Pair<S>) -> bool {
        lock(&self.stopped).0.contains_key(&pair.name)
    }
}

#[cfg(test)]
#[path = "stopped_tests.rs"]
mod tests;
