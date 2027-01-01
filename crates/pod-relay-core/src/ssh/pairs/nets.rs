//! The pairs of a net (`super::super::nets`, `docs/relay-nets.md`): a member
//! makes the pair of its node in the net of one owner, and each leg to that
//! node is drawn for the key of a member. So the role knows the key behind
//! each pair and each leg, and ends the right ones when a key leaves.
//!
//! A pair of a net has no connect token: nobody holds one. Its places are
//! its net's own, apart from the table of the other pairs, so that no owner
//! uses the places of another. Each net has a file of its own, so that a
//! change writes the pairs of one net alone.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use super::kept::File;
use super::{LIFETIME_MS, Leg, MAX_LEGS, Made, NoLeg, Pair, Pairs, Sockets, base36, digest, hex, lock, random};

/// The pairs of one key in one net, and of one net.
pub const PER_KEY: usize = 4;
pub const PER_NET: usize = 128;
/// The life of a token of one leg that a member draws: its upgrade follows
/// at once.
pub const DRAWN_MS: u64 = 300_000;
/// The largest file of the pairs of one net.
pub const NET_FILE_MOST: u64 = 256 << 10;

/// The net of a pair: the id of its owner, and the key of the member that
/// made it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Net {
    pub owner: [u8; 32],
    pub member: [u8; 32],
}

/// Where the pairs of a net are kept: the caller writes the body whole for
/// the owner's id, or removes the file for none.
pub type KeepNet = Arc<dyn Fn(&[u8; 32], Option<&[u8]>) -> Result<(), String> + Send + Sync>;

/// A pair whose token of one leg a member drew, the digest of that token, and
/// the key of the member.
pub type Found<S> = (Arc<Pair<S>>, [u8; 32], [u8; 32]);

/// Why no pair of a net was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoPair {
    /// The key, or the net, has its pairs, each with a node.
    Full,
    /// No randomness, or a keep that took no write.
    Failed(String),
}

/// A token of one leg that a member drew: by its digest in the pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Drawn {
    ends: u64,
    asker: [u8; 32],
}

pub(super) type DrawnLegs = BTreeMap<[u8; 32], Drawn>;

impl<S: Sockets> Pair<S> {
    /// The net of the pair; none for each other pair.
    pub fn net(&self) -> Option<&Net> {
        self.net.as_ref()
    }

    fn in_net(&self, owner: &[u8; 32]) -> bool {
        self.net.is_some_and(|net| net.owner == *owner)
    }
}

impl<S: Sockets> Pairs<S> {
    /// The same table with the pairs of the nets kept by `keep`, and the
    /// pairs of `kept` (the owner's id and the text of its file) that have not
    /// expired at `now_ms`. The caller then ends the ones whose key is in no
    /// list ([`Pairs::part`]). A file that cannot be used takes no pair of
    /// another net with it: its owner's id and why, for the caller to say.
    pub fn with_nets(
        mut self,
        keep: KeepNet,
        kept: &[([u8; 32], String)],
        now_ms: u64,
    ) -> (Pairs<S>, Vec<([u8; 32], String)>) {
        self.keep_net = Some(keep);
        self.seen.store(now_ms, Ordering::SeqCst);
        let mut bad = Vec::new();
        for (owner, text) in kept {
            match self.of_file(owner, text, now_ms) {
                Ok(pairs) => lock(&self.map).extend(pairs.into_iter().map(|pair| (pair.name.clone(), Arc::new(pair)))),
                Err(why) => bad.push((*owner, why)),
            }
        }
        (self, bad)
    }

    /// The pairs of the file `text` of the net of `owner` that live.
    fn of_file(&self, owner: &[u8; 32], text: &str, now_ms: u64) -> Result<Vec<Pair<S>>, String> {
        let file: File = serde_json::from_str(text).map_err(|e| format!("not a file of pairs: {e}"))?;
        let mut pairs = Vec::new();
        for row in file.pairs.into_iter().filter(|p| p.expires > now_ms) {
            let pair = row.pair::<S>(self.session_bytes)?;
            if !pair.in_net(owner) {
                return Err("a pair of another net".into());
            }
            pairs.push(pair);
        }
        lock(&self.stopped).read(file.stopped, Some(*owner), self.room(), now_ms)?;
        Ok(pairs)
    }

    /// A pair of `net`, made at `now_ms`. Past the bound of its key or of its
    /// net, the pair with no node that ends first makes room.
    pub fn make_in(&self, now_ms: u64, net: Net) -> Result<Made, NoPair> {
        let from = &self.random;
        let made = Made {
            name: format!("p-{}", hex(&random(from, 16).map_err(NoPair::Failed)?)),
            node: base36(from, 64).map_err(NoPair::Failed)?,
            // Nobody holds it: a leg to a node of a net is drawn by a key.
            connect: String::new(),
            stop: base36(from, 64).map_err(NoPair::Failed)?,
            expires_ms: now_ms.saturating_add(LIFETIME_MS),
            once: false,
            fixed: false,
        };
        self.seen.store(now_ms, Ordering::SeqCst);
        // An expired pair has no place, in the table and in the file.
        for name in self.expired(&net.owner, now_ms) {
            self.end(&name, 1001, "pair expired");
        }
        let nobody = digest(&hex(&random(from, 32).map_err(NoPair::Failed)?));
        loop {
            let first = {
                let mut map = lock(&self.map);
                let first = over(map.values(), &net, now_ms)?;
                if first.is_none() {
                    let digests = [digest(&made.node), nobody, digest(&made.stop)];
                    let mut pair = Pair::new(made.name.clone(), made.expires_ms, self.session_bytes, digests);
                    pair.net = Some(net);
                    map.insert(made.name.clone(), Arc::new(pair));
                }
                first
            };
            let Some(first) = first else { break };
            self.end(&first, 1001, "a newer pair took its place");
        }
        if let Err(why) = self.save(Some(&net.owner)) {
            lock(&self.map).remove(&made.name);
            return Err(NoPair::Failed(why));
        }
        Ok(made)
    }

    /// The names of the pairs of the net of `owner` that expired at `now_ms`.
    fn expired(&self, owner: &[u8; 32], now_ms: u64) -> Vec<String> {
        let map = lock(&self.map);
        map.values().filter(|p| p.in_net(owner) && p.expires_ms() <= now_ms).map(|p| p.name.clone()).collect()
    }

    /// A token of one leg to the node of the key `node` in the net of
    /// `owner`, for the key `asker`: the pair's name, the token, and its end.
    /// The caller checked that the list names both.
    pub fn draw_in(
        &self,
        owner: &[u8; 32],
        node: &[u8; 32],
        asker: &[u8; 32],
        now_ms: u64,
    ) -> Result<(String, String, u64), NoLeg> {
        let of = Net { owner: *owner, member: *node };
        let pair = {
            let map = lock(&self.map);
            map.values()
                .filter(|pair| pair.net == Some(of) && pair.expires_ms() > now_ms && pair.joined())
                .max_by_key(|pair| pair.expires_ms())
                .cloned()
        };
        let pair = pair.ok_or(NoLeg::NoPair)?;
        let token = hex(&random(&self.random, 32).map_err(NoLeg::Failed)?);
        let ends = now_ms.saturating_add(DRAWN_MS).min(pair.expires_ms());
        let mut drawn = lock(&pair.held.drawn);
        drawn.retain(|_, leg| leg.ends > now_ms);
        while drawn.len() >= MAX_LEGS {
            let Some(first) = drawn.iter().min_by_key(|(_, leg)| leg.ends).map(|(digest, _)| *digest) else { break };
            drawn.remove(&first);
        }
        drawn.insert(digest(&token), Drawn { ends, asker: *asker });
        drop(drawn);
        Ok((pair.name.clone(), token, ends))
    }

    /// The pair `name` whose token of one leg `token` a member drew, live at
    /// `now_ms`; the digest of the token, and the member's key.
    pub fn find_drawn(&self, name: &str, token: Option<&str>, now_ms: u64) -> Option<Found<S>> {
        let digest = digest(token?);
        let pair = lock(&self.map).get(name).cloned()?;
        if pair.expires_ms() <= now_ms || pair.lock().ended {
            return None;
        }
        let asker = lock(&pair.held.drawn).get(&digest).filter(|leg| leg.ends > now_ms).map(|leg| leg.asker)?;
        Some((pair, digest, asker))
    }

    /// Take the drawn token `digest` of `pair` for one upgrade, while its
    /// node is joined with room; once, also for two upgrades at once.
    pub fn spend_drawn(&self, pair: &Pair<S>, digest: &[u8; 32], now_ms: u64) -> Leg {
        let state = pair.lock();
        if state.ended || !state.sockets.room() {
            return Leg::NoNode;
        }
        match lock(&pair.held.drawn).remove(digest) {
            Some(leg) if leg.ends > now_ms => Leg::Taken,
            _ => Leg::Refused,
        }
    }

    /// End each pair of the net of `owner` whose member does not stay, with
    /// `code` and `why`, and refuse each token that such a key drew. The
    /// pairs that stay, whose sessions the caller looks at.
    pub fn part(&self, owner: &[u8; 32], stays: &dyn Fn(&[u8; 32]) -> bool, code: u16, why: &str) -> Vec<Arc<Pair<S>>> {
        let pairs: Vec<_> = lock(&self.map).values().filter(|pair| pair.in_net(owner)).cloned().collect();
        let (stay, gone): (Vec<_>, Vec<_>) =
            pairs.into_iter().partition(|pair| pair.net.is_some_and(|net| stays(&net.member)));
        for pair in gone {
            self.end(&pair.name, code, why);
        }
        for pair in &stay {
            lock(&pair.held.drawn).retain(|_, leg| stays(&leg.asker));
        }
        stay
    }

    /// The owners of the nets that have a pair here, or the mark of a stopped
    /// one: each has a file.
    pub fn owners(&self) -> Vec<[u8; 32]> {
        let mut owners: Vec<_> = lock(&self.map).values().filter_map(|pair| Some(pair.net?.owner)).collect();
        owners.extend(lock(&self.stopped).owners());
        owners.sort_unstable();
        owners.dedup();
        owners
    }

    /// How many pairs are of a net.
    pub fn in_nets(&self) -> usize {
        lock(&self.map).values().filter(|pair| pair.net.is_some()).count()
    }
}

impl<S: Sockets> Pair<S> {
    /// Whether the pair lives and its node is on its socket.
    fn joined(&self) -> bool {
        let state = self.lock();
        !state.ended && state.sockets.joined()
    }
}

/// The name of the pair that makes room for one more of `net`: none while
/// its key and its net are under their bounds.
fn over<'a, S: Sockets + 'a>(
    pairs: impl Iterator<Item = &'a Arc<Pair<S>>>,
    net: &Net,
    now_ms: u64,
) -> Result<Option<String>, NoPair> {
    let live: Vec<_> = pairs.filter(|pair| pair.in_net(&net.owner) && pair.expires_ms() > now_ms).collect();
    let own: Vec<_> = live.iter().copied().filter(|pair| pair.net.as_ref() == Some(net)).collect();
    let of = match (own.len() >= PER_KEY, live.len() >= PER_NET) {
        (true, _) => own,
        (false, true) => live,
        (false, false) => return Ok(None),
    };
    let first = of.into_iter().filter(|pair| !pair.joined()).min_by_key(|pair| pair.expires_ms());
    first.map(|pair| Some(pair.name.clone())).ok_or(NoPair::Full)
}
