//! The pairs of one label: what a maker asks of a pair beside its tokens
//! ([`Wish`]), the list of a label and its end in one step. A label belongs to
//! an owner (`super::super::owner`), whose token alone the caller takes for
//! the requests of this module. Two owners can use one label, and neither sees
//! the other.
//!
//! An owner ends its tokens of before ([`Pairs::end_tokens`]): the table then
//! keeps the time of that for the owner, its floor, until each older token has
//! ended by itself. The floors are in the file of the pairs.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde::{Deserialize, Serialize};

use super::{Pair, Pairs, Sockets, lock};
use crate::contract::ssh::reverse::STOPPED;
use crate::ssh::owner::{self, LIFE_MOST_MS, Owned, Owner, Refused};
use crate::token::Secret;

/// The most bytes of a label.
pub const LABEL_MOST: usize = 64;
/// The most pairs of one label, and of one owner.
pub const PER_LABEL: usize = 64;
pub const PER_OWNER: usize = 512;
/// The shortest life that a maker can ask for.
pub const LIFE_LEAST_MS: u64 = 60_000;
/// The most owners whose tokens of before the table keeps out.
pub const FLOORS: usize = 4096;

/// The label of a pair, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Label {
    pub owner: Owner,
    name: String,
}

impl Label {
    /// `name` as a label of `owner`: 1 to [`LABEL_MOST`] bytes of the form of
    /// a pair's name.
    pub fn new(owner: Owner, name: &str) -> Option<Label> {
        is_label(name).then(|| Label { owner, name: name.to_string() })
    }

    pub fn name(&self) -> &str {
        &self.name
    }
}

/// Whether `name` can be a label: it is one part of a path.
pub fn is_label(name: &str) -> bool {
    name.len() <= LABEL_MOST && super::kept::is_pair_name(name)
}

/// What the maker of a pair asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wish {
    /// A connect token that takes one upgrade alone.
    pub once: bool,
    /// The life of the pair, which no renewal makes longer; none for the
    /// contract's life, which a renewal does.
    pub life_ms: Option<u64>,
    pub label: Option<Label>,
}

/// What the end of a label ended.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Revoked {
    pub pairs: usize,
    /// The pairs whose node was joined, and the sessions of all of them.
    pub nodes: usize,
    pub sessions: usize,
}

/// Which bound of [`PER_LABEL`] and [`PER_OWNER`] one more pair of `label`
/// would pass.
pub(super) fn past<S: Sockets>(map: &BTreeMap<String, Arc<Pair<S>>>, label: &Label) -> Option<&'static str> {
    let of_owner = map.values().filter_map(|pair| pair.label.as_ref()).filter(|held| held.owner == label.owner);
    let (all, same) = of_owner.fold((0, 0), |(all, same), held| (all + 1, same + usize::from(held.name == label.name)));
    match (same >= PER_LABEL, all >= PER_OWNER) {
        (true, _) => Some("label"),
        (false, true) => Some("owner"),
        (false, false) => None,
    }
}

impl<S: Sockets> Pair<S> {
    /// The label that its maker gave it.
    pub fn label(&self) -> Option<&Label> {
        self.label.as_ref()
    }

    /// Whether no renewal moves its end.
    pub fn fixed(&self) -> bool {
        self.fixed
    }

    fn owned(&self, owner: &Owner, label: Option<&str>) -> bool {
        let held = self.label.as_ref().filter(|held| held.owner == *owner);
        held.is_some_and(|held| label.is_none_or(|label| held.name == label))
    }
}

impl<S: Sockets> Pairs<S> {
    /// The live pairs of `owner` at `now_ms`, of `label` alone when it is
    /// given, by the name of the pair.
    pub fn labelled(&self, owner: &Owner, label: Option<&str>, now_ms: u64) -> Vec<Arc<Pair<S>>> {
        let map = lock(&self.map);
        map.values().filter(|pair| pair.owned(owner, label) && pair.expires_ms() > now_ms).cloned().collect()
    }

    /// End each pair of `label` of `owner`, as [`Pairs::stop`] ends one: each
    /// has its mark, so a node that was away hears it too. They leave the table in one step: a pair made meanwhile is
    /// ended too, or it came after. An error is a file that took no write: the
    /// pairs have ended here, and the next call writes again, also with no
    /// pair left, so that a restart does not bring them back in silence.
    pub fn revoke(&self, owner: &Owner, label: &str, now_ms: u64) -> Result<Revoked, String> {
        let gone: Vec<Arc<Pair<S>>> = {
            let mut map = lock(&self.map);
            let names: Vec<String> =
                map.values().filter(|pair| pair.owned(owner, Some(label))).map(|pair| pair.name.clone()).collect();
            let gone: Vec<_> = names.iter().filter_map(|name| map.remove(name)).collect();
            let mut marks = lock(&self.stopped);
            gone.iter().for_each(|pair| marks.stop(pair, self.room(), now_ms));
            gone
        };
        self.seen.store(now_ms, Ordering::SeqCst);
        let saved = self.save(None);
        let mut revoked = Revoked { pairs: gone.len(), ..Revoked::default() };
        for pair in &gone {
            let (node, sessions) = pair.shut(STOPPED.code, STOPPED.reason);
            revoked.nodes += usize::from(node);
            revoked.sessions += sessions;
        }
        saved.map(|()| revoked)
    }

    /// Whose `token` is at `now_ms`, by `secrets`, unless its owner ended it.
    pub fn owned(&self, secrets: &[Secret], token: &str, now_ms: u64) -> Result<Owned, Refused> {
        owner::verify_after(secrets, token, now_ms, |owner| self.floor(owner))
    }

    /// When the next token of `owner` is issued at `now_ms`: never before its
    /// floor, which would end it at once.
    pub fn issue_at(&self, owner: &Owner, now_ms: u64) -> u64 {
        now_ms.max(self.floor(owner))
    }

    /// The owners with a pair here.
    fn owners_of_labels(&self) -> BTreeSet<Owner> {
        lock(&self.map).values().filter_map(|pair| pair.label.as_ref()).map(|label| label.owner).collect()
    }

    fn floor(&self, owner: &Owner) -> u64 {
        lock(&self.floors).0.get(owner).copied().unwrap_or(0)
    }

    /// End each token of `owner` that was issued until now, and give the time
    /// at which the next one is issued. `Ok(None)` when [`FLOORS`] owners have
    /// one and none can go. A file that takes no write leaves the tokens as
    /// they were, and says why: a restart would else take them again.
    pub fn end_tokens(&self, owner: &Owner, now_ms: u64) -> Result<Option<u64>, String> {
        let (at, before, pushed) = {
            let mut floors = lock(&self.floors);
            floors.tidy(now_ms);
            let Ok(pushed) = floors.room_for(owner, || self.owners_of_labels()) else { return Ok(None) };
            let at = now_ms.max(floors.0.get(owner).copied().unwrap_or(0)).saturating_add(1);
            (at, floors.0.insert(*owner, at), pushed)
        };
        self.seen.store(now_ms, Ordering::SeqCst);
        if let Err(why) = self.save(None) {
            let mut floors = lock(&self.floors);
            // Another call can have moved it meanwhile: that one stays.
            if floors.0.get(owner) == Some(&at) {
                match before {
                    Some(before) => floors.0.insert(*owner, before),
                    None => floors.0.remove(owner),
                };
            }
            // The floor that went for this one is in the file still.
            if let Some((other, at)) = pushed.filter(|_| floors.0.len() < FLOORS) {
                floors.0.entry(other).or_insert(at);
            }
            return Err(why);
        }
        Ok(Some(at))
    }
}

/// For each owner that ended its tokens, the time before which none is taken.
#[derive(Default)]
pub(super) struct Floors(BTreeMap<Owner, u64>);

/// Each floor is of an owner that has pairs.
struct NoRoom;

/// A floor in the file of the pairs.
#[derive(Serialize, Deserialize)]
pub(super) struct KeptFloor {
    owner: String,
    not_before: u64,
}

impl Floors {
    /// Drop each floor that is older than the longest life of a token: each
    /// token of before it has ended.
    fn tidy(&mut self, now_ms: u64) {
        self.0.retain(|_, at| at.saturating_add(LIFE_MOST_MS) > now_ms);
    }

    /// Make room for a floor of `owner`; `Err` when there is none. At [`FLOORS`],
    /// the newest one of an owner with no pair here goes, which is given back:
    /// who fills the table with owners pushes out its own, and no owner that has
    /// pairs loses its floor.
    fn room_for(
        &mut self,
        owner: &Owner,
        with_pairs: impl Fn() -> BTreeSet<Owner>,
    ) -> Result<Option<(Owner, u64)>, NoRoom> {
        if self.0.len() < FLOORS || self.0.contains_key(owner) {
            return Ok(None);
        }
        let with_pairs = with_pairs();
        let newest = self.0.iter().filter(|(held, _)| !with_pairs.contains(held)).max_by_key(|(_, at)| **at);
        let (newest, at) = newest.map(|(held, at)| (*held, *at)).ok_or(NoRoom)?;
        self.0.remove(&newest);
        Ok(Some((newest, at)))
    }

    /// The floors that hold at `now_ms`, for the file.
    pub(super) fn kept(&self, now_ms: u64) -> Vec<KeptFloor> {
        let holds = self.0.iter().filter(|(_, at)| at.saturating_add(LIFE_MOST_MS) > now_ms);
        holds.map(|(owner, at)| KeptFloor { owner: owner.hex(), not_before: *at }).collect()
    }

    /// The floors of the file, [`FLOORS`] at most.
    pub(super) fn read(kept: Vec<KeptFloor>, now_ms: u64) -> Result<Floors, String> {
        let mut floors = Floors::default();
        for row in kept.into_iter().take(FLOORS) {
            let owner = Owner::parse(&row.owner).ok_or("an owner that is not 32 hex digits")?;
            floors.0.insert(owner, row.not_before);
        }
        floors.tidy(now_ms);
        Ok(floors)
    }
}

#[cfg(test)]
#[path = "labels_tests.rs"]
mod tests;
