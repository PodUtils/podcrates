//! The relay role's state of one pair for a sliding renewal: its end, and
//! the digest of its node token with the digest of the one to come. The
//! relay keeps no token, only its SHA-256.
//!
//! The rotation: a renewal draws a new node token and keeps its digest as
//! the one to come; the old one stays good. The first use of the new one (a
//! node's upgrade or a renewal) makes it the pair's, and the old one is
//! refused from then. A renewal with the old one while the new one is unused
//! draws another and drops the unused one: the node lost that answer.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use pod_identity::Identity;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use super::{Answer, Ask, LIFE_MS, leg_target};
use crate::lease;

/// Why the relay refused a node's upgrade or a renewal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The token is not a node token of the pair: `403 reverse: forbidden`.
    Forbidden,
    /// The pair ended: `403 reverse: forbidden`, and no renewal.
    Ended,
    /// The relay's own host name is not the audience of a lease, so it
    /// signs no leg lease: a fault of the relay, `500`.
    Host,
}

impl Refusal {
    /// The class's stable name, for a log, a vector and a test.
    pub fn name(self) -> &'static str {
        match self {
            Refusal::Forbidden => "forbidden",
            Refusal::Ended => "ended",
            Refusal::Host => "host",
        }
    }

    /// The HTTP status of the refusal: the contract's `403` for a token
    /// and for an ended pair, so a client cannot tell the two apart.
    pub fn status(self) -> u16 {
        match self {
            Refusal::Forbidden | Refusal::Ended => 403,
            Refusal::Host => 500,
        }
    }
}

/// One pair's term. Its `Debug` shows no digest.
#[derive(Clone)]
pub struct Term {
    name: String,
    node: [u8; 32],
    next: Option<[u8; 32]>,
    expires_ms: u64,
}

impl fmt::Debug for Term {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Term")
            .field("name", &self.name)
            .field("expires_ms", &self.expires_ms)
            .field("rotating", &self.next.is_some())
            .finish()
    }
}

fn digest(token: &str) -> [u8; 32] {
    Sha256::digest(token.as_bytes()).into()
}

impl Term {
    /// The term of a pair that was made with `node_token`, ending at
    /// `expires_ms`.
    pub fn new(name: &str, node_token: &str, expires_ms: u64) -> Term {
        Term { name: name.to_string(), node: digest(node_token), next: None, expires_ms }
    }

    /// The pair's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The pair's end, in milliseconds since the epoch.
    pub fn expires_ms(&self) -> u64 {
        self.expires_ms
    }

    /// Whether the pair ended at `now_ms`.
    pub fn ended(&self, now_ms: u64) -> bool {
        now_ms >= self.expires_ms
    }

    /// Check the node token of an upgrade of `/v1/node/<name>` at `now_ms`.
    /// The token to come becomes the pair's at its first use.
    pub fn node(&mut self, token: &str, now_ms: u64) -> Result<(), Refusal> {
        if self.ended(now_ms) {
            return Err(Refusal::Ended);
        }
        self.take(token)
    }

    /// Take `token` as the node's: the current token, or the one to come,
    /// which then replaces it.
    fn take(&mut self, token: &str) -> Result<(), Refusal> {
        let given = digest(token);
        if self.next == Some(given) {
            self.node = given;
            self.next = None;
            return Ok(());
        }
        if self.node == given {
            return Ok(());
        }
        Err(Refusal::Forbidden)
    }

    /// A renewal with the node token `token`, at `now_ms`: the end slides to
    /// the later of the pair's end and 72 h from now, a new node token is
    /// drawn, and `ask.legs` leg leases are signed by `signer` for the relay
    /// host `host`, each of [`lease::LIFE`] seconds from now. `fill` gives
    /// the entropy of the token and of each nonce.
    pub fn renew(
        &mut self,
        token: &str,
        ask: &Ask,
        now_ms: u64,
        signer: &Identity,
        host: &str,
        fill: &mut dyn FnMut(&mut [u8]),
    ) -> Result<Answer, Refusal> {
        if self.ended(now_ms) {
            return Err(Refusal::Ended);
        }
        self.take(token)?;
        let mut drawn = Zeroizing::new([0u8; 32]);
        fill(&mut drawn[..]);
        let fresh = Zeroizing::new(URL_SAFE_NO_PAD.encode(&drawn[..]));
        let now_s = now_ms / 1000;
        let target = leg_target(&self.name);
        let mut legs = Vec::with_capacity(usize::from(ask.legs));
        for _ in 0..ask.legs {
            let mut nonce = [0u8; 16];
            fill(&mut nonce);
            // The name and the life are in bounds, so a refusal here is a
            // host name that is not a lease's audience.
            let leg = lease::mint(signer, host, &target, now_s, lease::LIFE, nonce).map_err(|_| Refusal::Host)?;
            legs.push(leg);
        }
        self.next = Some(digest(&fresh));
        self.expires_ms = self.expires_ms.max(now_ms.saturating_add(LIFE_MS));
        Ok(Answer::new(&self.name, fresh, self.expires_ms, legs))
    }
}
