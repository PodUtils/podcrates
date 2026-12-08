//! The tokens of this run of the relay role beside the `ephm1` token of
//! [`crate::token`] (call C1682): the tokens of one session of the cleartext
//! road, `once1.<expiry-ms>.<nonce>.<mac>`, which live minutes and which one
//! upgrade spends, as each hop of that road reads its header; and the
//! challenges of a key, `c1.<end-ms>.<nonce>.<mac>`. Both take this run's
//! secret alone, apart by their first word; the nonce is base64url of 16
//! bytes that the caller draws, the MAC base64url of HMAC-SHA256. The scope
//! that a mint at a name gives is [`scope_of_host`].

use std::collections::BTreeMap;
use std::sync::Mutex;

use base64::Engine as _;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::token::Scope;

type HmacSha256 = Hmac<Sha256>;

/// The life of a token of one session: its upgrade follows its mint at
/// once, so minutes are enough, and a hop that read it has no more.
pub const ONCE_LIFETIME_MS: u64 = 5 * 60 * 1000;

/// The tokens of one session spent and not ended that a relay keeps: past
/// them such a token is refused, never taken twice.
pub const SPENT_MAX: usize = 65_536;

const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;

/// The secret of this run, and the tokens of one session that an upgrade
/// spent, by their nonce, with their end.
pub struct Once {
    secret: Zeroizing<[u8; 32]>,
    spent: Mutex<BTreeMap<String, u64>>,
}

impl core::fmt::Debug for Once {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str("Once(..)")
    }
}

impl Once {
    /// The tokens of a run under `secret`, 32 random bytes of the caller's:
    /// a restart ends each token.
    pub fn new(secret: [u8; 32]) -> Once {
        Once { secret: Zeroizing::new(secret), spent: Mutex::new(BTreeMap::new()) }
    }

    fn keyed(&self, text: &str) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(&self.secret[..]).expect("HMAC takes a key of any length");
        mac.update(text.as_bytes());
        mac
    }

    /// A challenge for a key, which this relay alone makes and takes, until
    /// `life_ms` after `now_ms`, with the caller's `nonce`; with its end.
    pub fn challenge(&self, now_ms: u64, life_ms: u64, nonce: [u8; 16]) -> (String, u64) {
        let ends = now_ms + life_ms;
        let nonce = B64.encode(nonce);
        let tag = B64.encode(self.keyed(&format!("c1.{ends}.{nonce}")).finalize().into_bytes());
        (format!("c1.{ends}.{nonce}.{tag}"), ends)
    }

    /// The end of `challenge` when it is one of this relay's and has not
    /// ended at `now_ms`; the MAC is compared in constant time.
    pub fn check_challenge(&self, challenge: &str, now_ms: u64) -> Option<u64> {
        let mut parts = challenge.split('.');
        let (Some("c1"), Some(ends), Some(nonce), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let ends: u64 = ends.parse().ok().filter(|e| *e > now_ms)?;
        let tag = B64.decode(tag).ok()?;
        self.keyed(&format!("c1.{ends}.{nonce}")).verify_slice(&tag).is_ok().then_some(ends)
    }

    /// A token of one session, which [`Once::take`] takes at one upgrade
    /// alone, until [`ONCE_LIFETIME_MS`] after `now_ms`, with the caller's
    /// `nonce`; with its end.
    pub fn mint(&self, now_ms: u64, nonce: [u8; 16]) -> (String, u64) {
        let nonce = B64.encode(nonce);
        let expiry = now_ms + ONCE_LIFETIME_MS;
        let tag = B64.encode(self.keyed(&format!("once1.{expiry}.{nonce}")).finalize().into_bytes());
        (format!("once1.{expiry}.{nonce}.{tag}"), expiry)
    }

    /// The nonce and the end of `token` when it is a token of one session
    /// of this relay's that has not ended at `now_ms`, spent or not; the MAC
    /// is compared in constant time.
    fn of<'t>(&self, token: &'t str, now_ms: u64) -> Option<(&'t str, u64)> {
        let mut parts = token.split('.');
        let (Some("once1"), Some(expiry), Some(nonce), Some(tag), None) =
            (parts.next(), parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return None;
        };
        let expiry: u64 = expiry.parse().ok().filter(|e| *e > now_ms && *e <= now_ms + ONCE_LIFETIME_MS)?;
        let tag = B64.decode(tag).ok()?;
        self.keyed(&format!("once1.{expiry}.{nonce}")).verify_slice(&tag).is_ok().then_some((nonce, expiry))
    }

    /// Whether `token` is a token of one session of this relay's that no
    /// upgrade took and that has not ended at `now_ms`: the cleartext road
    /// takes no other.
    pub fn is_once(&self, token: &str, now_ms: u64) -> bool {
        let Some((nonce, _)) = self.of(token, now_ms) else { return false };
        !self.spent.lock().unwrap_or_else(|e| e.into_inner()).contains_key(nonce)
    }

    /// Take `token` of one session for one upgrade: the first time alone,
    /// also for two upgrades at once, and never again. With [`SPENT_MAX`]
    /// spent and not ended, one more is refused. The caller takes an `ephm1`
    /// token first, at each upgrade until its end.
    pub fn take(&self, token: &str, now_ms: u64) -> bool {
        let Some((nonce, expiry)) = self.of(token, now_ms) else { return false };
        let mut spent = self.spent.lock().unwrap_or_else(|e| e.into_inner());
        spent.retain(|_, end| *end > now_ms);
        if spent.len() >= SPENT_MAX || spent.contains_key(nonce) {
            return false;
        }
        spent.insert(nonce.to_string(), expiry);
        true
    }
}

/// The scope that `POST /v1/mint` mints for the name `host` of the request
/// (its `Host`, else its TLS's name): `iroh` for a name with the label
/// `iroh` (`mw-lax-1.iroh.relay.example`) where the role mints that scope
/// (`iroh`); else `forward`, as each name of the ssh relay.
pub fn scope_of_host(host: Option<&str>, iroh: bool) -> Scope {
    let name = host.map(|h| match h.rsplit_once(':') {
        Some((name, port)) if !name.contains(':') && port.parse::<u16>().is_ok() => name,
        _ => h,
    });
    let labelled = name.is_some_and(|n| n.split('.').any(|label| label.eq_ignore_ascii_case("iroh")));
    if iroh && labelled { Scope::Iroh } else { Scope::Forward }
}

#[cfg(test)]
#[path = "once_tests.rs"]
mod tests;
