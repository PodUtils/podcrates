//! A leg for a member of the owner's net to a node that it reaches by no
//! other road: `POST /v1/leg/<KEY>`, KEY the node's key, finds the live pair
//! that KEY made here (its `maker`), and draws a token of one leg of it,
//! which the role registers as a node registers its own. The caller proves
//! the key and gives its fingerprint. The node is told which token an
//! upgrade took, as for each token of one leg.

use std::sync::Arc;

use super::LEG_LIFE_MS;
use super::{Pair, Pairs, Sockets, digest, hex, lock, random};

/// The bytes of a drawn token: as many as a node's token of one leg carries.
const TOKEN_BYTES: usize = 32;

/// Why no leg was drawn.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoLeg {
    /// No live pair was made by that key, or its node is not joined.
    NoPair,
    /// The caller gave no randomness.
    Failed(String),
}

impl<S: Sockets> Pairs<S> {
    /// The live pair that the key of the fingerprint `maker` made, with its
    /// node joined: the one that ends last, when the key made more than one.
    pub fn of_maker(&self, maker: &str, now_ms: u64) -> Option<Arc<Pair<S>>> {
        let map = lock(&self.map);
        map.values()
            .filter(|pair| pair.maker.as_deref() == Some(maker))
            .filter(|pair| pair.expires_ms() > now_ms)
            .filter(|pair| {
                let state = pair.lock();
                !state.ended && state.sockets.joined()
            })
            .max_by_key(|pair| pair.expires_ms())
            .cloned()
    }

    /// A token of one leg of the pair that `maker` made, drawn and
    /// registered here: the pair's name, the token, and its end.
    pub fn draw_leg(&self, maker: &str, now_ms: u64) -> Result<(String, String, u64), NoLeg> {
        let pair = self.of_maker(maker, now_ms).ok_or(NoLeg::NoPair)?;
        let token = hex(&random(&self.random, TOKEN_BYTES).map_err(NoLeg::Failed)?);
        // Never past its pair; registered as a node registers its own, so
        // that one upgrade takes it, and only while the node is joined.
        let ends = now_ms.saturating_add(LEG_LIFE_MS).min(pair.expires_ms());
        if !pair.register_leg(&hex(&digest(&token)), ends, now_ms) {
            return Err(NoLeg::Failed("the drawn token's digest was refused".into()));
        }
        Ok((pair.name.clone(), token, ends))
    }
}
