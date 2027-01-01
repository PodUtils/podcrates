//! The token of an owner of labelled pairs (`super::pairs::Label`). It opens
//! the list and the end of the pairs that its owner made, and no pair's own
//! token does: a leased machine that holds those cannot see its siblings.
//!
//! A token is `own1.OWNER.ISSUED.EXPIRY.MAC`:
//!
//! * OWNER: 16 bytes in lowercase hex. The relay draws it, or it comes from
//!   the key that proved itself, where the relay mints for keys.
//! * ISSUED, EXPIRY: decimal milliseconds since the epoch, with no leading
//!   zero. ISSUED lets an owner end each token of before
//!   (`super::pairs::Pairs::end_tokens`).
//! * MAC: the lowercase hex of HMAC-SHA256 under a secret of the scope
//!   `forward`, over `pod-owner-v1`, OWNER, ISSUED and EXPIRY, each on its
//!   line.
//!
//! The relay keeps no token. A new secret, with the old one behind it, keeps
//! each token until its end.

use core::fmt;

use hmac::Mac;
use sha2::{Digest, Sha256};

use super::pairs::{Random, hex, parse_digest, random};
use crate::token::{EXPIRY_MAX, Error, SKEW_MS, Secret};

/// The first part of each token.
pub const PREFIX: &str = "own1";
/// The first line of the message of the MAC.
const DOMAIN: &str = "pod-owner-v1";
/// The first line of what gives the OWNER of a key.
const KEY_DOMAIN: &str = "pod-owner-key-v1";
/// The life of a token that states none, and the bounds of a life.
pub const LIFE_MS: u64 = 7 * 86_400_000;
pub const LIFE_LEAST_MS: u64 = 60_000;
pub const LIFE_MOST_MS: u64 = 30 * 86_400_000;
/// The longest text that is read: a real token has 130 bytes.
const TEXT_MAX: usize = 160;

/// Who owns labelled pairs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Owner(pub [u8; 16]);

impl Owner {
    /// A new owner of `from`.
    pub fn draw(from: &Random) -> Result<Owner, String> {
        let bytes = random(from, 16)?;
        bytes.try_into().map(Owner).map_err(|_| "no randomness for an owner".to_string())
    }

    /// The owner of the key with this `fingerprint`: the same one each time,
    /// so that a key whose token is lost asks for the next one.
    pub fn of_key(fingerprint: &str) -> Owner {
        let digest = Sha256::digest(format!("{KEY_DOMAIN}\n{fingerprint}").as_bytes());
        let mut id = [0u8; 16];
        id.copy_from_slice(&digest[..16]);
        Owner(id)
    }

    /// 32 lowercase hex digits, and no other form.
    pub fn parse(text: &str) -> Option<Owner> {
        let lower = text.len() == 32 && text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        // The reader of a digest takes 64 digits: these ones twice.
        let bytes = lower.then(|| parse_digest(&format!("{text}{text}"))).flatten()?;
        bytes[..16].try_into().ok().map(Owner)
    }

    pub fn hex(&self) -> String {
        hex(&self.0)
    }
}

impl fmt::Debug for Owner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.hex())
    }
}

/// A token that [`verify`] took.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owned {
    pub owner: Owner,
    pub issued_ms: u64,
    pub expires_ms: u64,
}

/// Why a token opens nothing. The relay says the last two to a token whose
/// MAC is right alone, so that nobody else learns anything.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// No token of this relay: another form, or a MAC of no secret.
    Forbidden,
    /// Its time passed.
    Expired,
    /// Its owner ended each token of before.
    Ended,
}

impl Refused {
    /// The body of the `403`.
    pub fn words(self) -> &'static str {
        match self {
            Refused::Forbidden => "reverse: forbidden",
            Refused::Expired => "reverse: owner token expired",
            Refused::Ended => "reverse: owner token ended by its owner",
        }
    }
}

fn message(owner: &Owner, issued_ms: u64, expires_ms: u64) -> String {
    format!("{DOMAIN}\n{}\n{issued_ms}\n{expires_ms}", owner.hex())
}

/// A token of `owner`, issued at `issued_ms`, that lives `life_ms`.
pub fn mint(secret: &Secret, owner: &Owner, issued_ms: u64, life_ms: u64) -> Result<(String, u64), Error> {
    mint_at(secret, owner, issued_ms, issued_ms, life_ms)
}

/// [`mint`] at `now_ms`, with another ISSUED: that of an owner that ended its
/// tokens while the clock was ahead. The life begins now.
pub fn mint_at(
    secret: &Secret,
    owner: &Owner,
    issued_ms: u64,
    now_ms: u64,
    life_ms: u64,
) -> Result<(String, u64), Error> {
    if life_ms == 0 || life_ms > LIFE_MOST_MS {
        return Err(Error::Life);
    }
    let expires_ms = now_ms.checked_add(life_ms).filter(|end| *end <= EXPIRY_MAX).ok_or(Error::Time)?;
    let mac = hex(&secret.over(&message(owner, issued_ms, expires_ms)).finalize().into_bytes());
    Ok((format!("{PREFIX}.{}.{issued_ms}.{expires_ms}.{mac}", owner.hex()), expires_ms))
}

/// Take `token` at `now_ms`, at a relay whose secrets are `secrets`. The MAC
/// comes before each time: a text that this relay did not write learns
/// nothing of why it failed.
pub fn verify(secrets: &[Secret], token: &str, now_ms: u64) -> Result<Owned, Refused> {
    verify_after(secrets, token, now_ms, |_| 0)
}

/// [`verify`] where each owner has its floor: a token issued before it has
/// ended, and one issued at it is good, also where the clock was ahead when
/// the floor was set.
pub fn verify_after(
    secrets: &[Secret],
    token: &str,
    now_ms: u64,
    floor: impl FnOnce(&Owner) -> u64,
) -> Result<Owned, Refused> {
    let (owned, mac) = parts(token).ok_or(Refused::Forbidden)?;
    let message = message(&owned.owner, owned.issued_ms, owned.expires_ms);
    // Each secret is tried, also after a match, so that the time does not
    // tell which one it is.
    let taken = secrets.iter().fold(false, |taken, secret| secret.over(&message).verify_slice(&mac).is_ok() | taken);
    if !taken {
        return Err(Refused::Forbidden);
    }
    if owned.expires_ms <= now_ms {
        return Err(Refused::Expired);
    }
    let floor = floor(&owned.owner);
    if owned.issued_ms < floor {
        return Err(Refused::Ended);
    }
    // A clock that went back: the token is of a time that has not come.
    if owned.issued_ms > now_ms.saturating_add(SKEW_MS).max(floor) {
        return Err(Refused::Forbidden);
    }
    Ok(owned)
}

/// The fields and the MAC of `token`, once its form is right.
fn parts(token: &str) -> Option<(Owned, [u8; 32])> {
    if token.len() > TEXT_MAX {
        return None;
    }
    let mut it = token.split('.');
    let (prefix, owner, issued, expires, mac) = (it.next()?, it.next()?, it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || prefix != PREFIX || mac.bytes().any(|b| b.is_ascii_uppercase()) {
        return None;
    }
    let owned = Owned { owner: Owner::parse(owner)?, issued_ms: number(issued)?, expires_ms: number(expires)? };
    Some((owned, parse_digest(mac)?))
}

/// A decimal number in its one form.
fn number(text: &str) -> Option<u64> {
    let number: u64 = text.parse().ok().filter(|n| *n <= EXPIRY_MAX)?;
    (number.to_string() == text).then_some(number)
}

#[cfg(test)]
#[path = "owner_tests.rs"]
mod tests;
