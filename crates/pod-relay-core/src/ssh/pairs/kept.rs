//! The file of the pairs: the digest of each token, never a token. The pairs
//! of no net are in one file, and those of each net in a file of their own,
//! each with the marks of its stopped pairs.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};

use super::nets::Net;
use super::stopped::KeptMark;
use super::{Pair, Pairs, Sockets, lock, parse_digest};

impl<S: Sockets> Pairs<S> {
    /// Write the pairs of the net of `owner`, or the ones of no net.
    pub(super) fn save(&self, owner: Option<&[u8; 32]>) -> Result<(), String> {
        if owner.map_or(self.keep.is_none(), |_| self.keep_net.is_none()) {
            return Ok(());
        }
        let _saving = lock(&self.saving);
        // Each pair as its file keeps it, its stop token as rotated; none that
        // expired, so that the file has the bound of the table.
        let seen = self.seen.load(Ordering::SeqCst);
        let live = |p: &Pair<S>| p.owner() == owner && p.expires_ms() > seen;
        let file = {
            let map = lock(&self.map);
            let pairs = map.values().filter(|p| live(p)).map(|p| p.kept()).collect();
            File { pairs, stopped: lock(&self.stopped).kept(owner, seen) }
        };
        let none = file.pairs.is_empty() && file.stopped.is_empty();
        let body = serde_json::to_vec(&file).map_err(|e| e.to_string())?;
        match (owner, &self.keep, &self.keep_net) {
            (Some(owner), _, Some(keep)) => keep(owner, (!none).then_some(body.as_slice())),
            (None, Some(keep), _) => keep(&body),
            _ => Ok(()),
        }
    }
}

/// The file: each pair with the digests of its tokens.
#[derive(Serialize, Deserialize)]
pub(super) struct File {
    pub(super) pairs: Vec<Kept>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) stopped: Vec<KeptMark>,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Kept {
    pub(super) name: String,
    pub(super) expires: u64,
    pub(super) node: String,
    pub(super) connect: String,
    pub(super) stop: String,
    /// A pair of `once`, and whether its connect token was taken; a file of
    /// before has neither.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(super) once: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub(super) spent: bool,
    /// The digest of the stop token to come, which its node asked for and
    /// whose first use makes it the stop token; a file of before has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) next_stop: Option<String>,
    /// The fingerprint of the key that made it; a file of before, and a pair
    /// of a role for anyone, have none, and count against no key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) maker: Option<String>,
    /// The id of the owner of its net, and the key of its member.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) net: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) member: Option<String>,
}

impl Kept {
    /// The pair of this row, each value checked.
    pub(super) fn pair<S: Sockets>(self, session_bytes: u64) -> Result<Pair<S>, String> {
        let digests = self.digests()?;
        let net = match (&self.net, &self.member) {
            (None, None) => None,
            (owner, member) => {
                let key = |text: &Option<String>| text.as_deref().and_then(parse_digest);
                let (Some(owner), Some(member)) = (key(owner), key(member)) else {
                    return Err(format!("pair {}: its net is not two keys of 64 hex digits", self.name));
                };
                Some(Net { owner, member })
            }
        };
        let mut pair = Pair::new(self.name, self.expires, session_bytes, digests);
        // Its maker's share holds across a restart.
        (pair.once, pair.spent, pair.maker, pair.net) = (self.once, AtomicBool::new(self.spent), self.maker, net);
        // The stop token to come, which its node asked for.
        pair.held.next_stop(self.next_stop.as_deref(), &pair.name)?;
        Ok(pair)
    }

    fn digests(&self) -> Result<[[u8; 32]; 3], String> {
        let one = |text: &str| {
            let bytes = text.is_ascii().then(|| parse_digest(text)).flatten();
            bytes.ok_or_else(|| format!("pair {}: a digest is not 64 hex digits", self.name))
        };
        if !is_pair_name(&self.name) {
            return Err(format!("pair {:?}: not a name of a pair", self.name));
        }
        Ok([one(&self.node)?, one(&self.connect)?, one(&self.stop)?])
    }
}

/// The form of a node name in the path of the reverse road: 1 to 128 bytes
/// of `[a-z0-9._-]`, not first `-` or `.`.
pub(super) fn is_pair_name(name: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_');
    let first_ok = !name.starts_with(['-', '.']);
    !name.is_empty() && name.len() <= 128 && first_ok && name.bytes().all(allowed)
}
