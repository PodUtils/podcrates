//! The `ephm1` token of each deployment and middleware of the relays (the
//! ruling "Relays", call C1682).
//!
//! A token is `ephm1.EXPIRY.SCOPE.MAC`:
//!
//! * EXPIRY: the decimal milliseconds since the epoch at which the token
//!   ends, with no leading zero, at most 2^53 - 1 (a number of JavaScript).
//! * SCOPE: `forward` (the ssh relay) or `iroh`.
//! * MAC: the lowercase hex of HMAC-SHA256 under the bytes of the secret of
//!   the scope, over `ephm-token-v1`, a newline, EXPIRY, a newline, SCOPE.
//!
//! A minter gives a life of 72 h at most. A relay takes a token while
//! `now < EXPIRY <= now + 72 h + 5 min`: the 5 minutes ([`SKEW_MS`]) let a
//! relay take a token of a minter whose clock is a little ahead (call
//! C1708). A relay holds a list of secrets for each scope (the current one,
//! then the one before it), so that a rotation does not end each live token
//! at once. A refusal names its kind and never holds the secret or the MAC.
//!
//! [`plain`] gives the same token as bytes and text in, `Option` out: the
//! form of the operator's Worker, for a port line by line.

pub mod plain;

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use zeroize::Zeroizing;

/// The first part of each token.
pub const PREFIX: &str = "ephm1";
/// The first line of the message of the MAC.
pub const DOMAIN: &str = "ephm-token-v1";
/// The longest life of a token that a minter gives: 72 hours.
pub const LIFE_MAX_MS: u64 = 259_200_000;
/// The clock skew that a relay allows: 5 minutes. A relay takes an expiry
/// up to [`AHEAD_MAX_MS`] after its own clock.
pub const SKEW_MS: u64 = 300_000;
/// The farthest expiry after now that a relay takes: 72 hours and 5
/// minutes.
pub const AHEAD_MAX_MS: u64 = LIFE_MAX_MS + SKEW_MS;
/// The fewest bytes of a secret.
pub const SECRET_MIN: usize = 32;
/// The largest expiry: the largest exact integer of JavaScript, so that a
/// Worker reads each expiry as this crate does.
pub const EXPIRY_MAX: u64 = (1 << 53) - 1;
/// The hex digits of a MAC.
pub const MAC_HEX: usize = 64;
/// The longest token text that the parser reads; a real token has fewer
/// than 100 bytes.
pub const TEXT_MAX: usize = 128;

/// The scope of a token: the relay that takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Scope {
    /// The ssh relay: the forward road and the roads of the ssh contract.
    Forward,
    /// The iroh relay.
    Iroh,
}

impl Scope {
    /// Each scope.
    pub const ALL: [Scope; 2] = [Scope::Forward, Scope::Iroh];

    /// The name of the scope in a token.
    pub fn name(self) -> &'static str {
        match self {
            Scope::Forward => "forward",
            Scope::Iroh => "iroh",
        }
    }

    /// The scope of `name`, or `None` for a name that is not in the set.
    pub fn parse(name: &str) -> Option<Scope> {
        Scope::ALL.into_iter().find(|s| s.name() == name)
    }
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// The secret of one scope of a deployment: its `MINT_SECRET` as bytes.
/// The bytes are wiped when the value drops, and no format shows them.
#[derive(Clone)]
pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    /// The secret of `bytes`, which must have [`SECRET_MIN`] bytes or more.
    pub fn new(bytes: &[u8]) -> Result<Secret, Error> {
        if bytes.len() < SECRET_MIN {
            return Err(Error::ShortSecret);
        }
        Ok(Secret(Zeroizing::new(bytes.to_vec())))
    }

    fn hmac(&self, exp_ms: u64, scope: Scope) -> Hmac<Sha256> {
        self.over(&format!("{DOMAIN}\n{exp_ms}\n{}", scope.name()))
    }

    /// The HMAC over `message`, whose first line is the domain of the token:
    /// no token of one domain is a token of another one.
    pub(crate) fn over(&self, message: &str) -> Hmac<Sha256> {
        // HMAC takes a key of each length, so this never fails; the arm
        // keeps the code free of a panic.
        let mut mac = match Hmac::<Sha256>::new_from_slice(&self.0) {
            Ok(mac) => mac,
            Err(_) => <Hmac<Sha256> as KeyInit>::new(&Default::default()),
        };
        mac.update(message.as_bytes());
        mac
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(..)")
    }
}

/// A failure of [`mint`] or of [`Secret::new`]: an error of the caller's
/// settings, not of a token.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The secret has fewer than [`SECRET_MIN`] bytes.
    ShortSecret,
    /// The life is 0, or more than [`LIFE_MAX_MS`].
    Life,
    /// The expiry is after [`EXPIRY_MAX`].
    Time,
}

impl Error {
    /// The name of the kind, as the vectors write it.
    pub fn kind(self) -> &'static str {
        match self {
            Error::ShortSecret => "short-secret",
            Error::Life => "life",
            Error::Time => "time",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Error::ShortSecret => "the secret has fewer than 32 bytes",
            Error::Life => "the life of a token must be 1 ms to 72 hours",
            Error::Time => "the expiry is after the largest time that a token can hold",
        })
    }
}

impl std::error::Error for Error {}

/// Why [`verify`] refused a token. Each kind has one line; no line holds
/// the token, its MAC or a secret.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The text does not have the form `ephm1.EXPIRY.SCOPE.MAC`.
    Form,
    /// The scope is not in the set.
    Scope,
    /// The scope is in the set, but it is not the scope of this relay.
    OtherScope,
    /// The MAC is not 64 lowercase hex digits.
    MacForm,
    /// The expiry is now or before now.
    Expired,
    /// The expiry is more than 72 hours and 5 minutes after now.
    TooFar,
    /// No secret of the scope gives the MAC.
    Mac,
    /// The relay holds no secret for the scope.
    NoSecret,
}

impl Refusal {
    /// The name of the kind, as the vectors and a log write it.
    pub fn kind(self) -> &'static str {
        match self {
            Refusal::Form => "form",
            Refusal::Scope => "scope",
            Refusal::OtherScope => "other-scope",
            Refusal::MacForm => "mac-form",
            Refusal::Expired => "expired",
            Refusal::TooFar => "too-far",
            Refusal::Mac => "mac",
            Refusal::NoSecret => "no-secret",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Refusal::Form => "the token does not have the form ephm1.EXPIRY.SCOPE.MAC",
            Refusal::Scope => "the scope of the token is not forward or iroh",
            Refusal::OtherScope => "the token is for a different relay",
            Refusal::MacForm => "the MAC of the token is not 64 lowercase hex digits",
            Refusal::Expired => "the token is expired",
            Refusal::TooFar => "the expiry of the token is more than 72 hours and 5 minutes after now",
            Refusal::Mac => "the MAC of the token is not correct",
            Refusal::NoSecret => "the relay has no secret for the scope of the token",
        })
    }
}

impl std::error::Error for Refusal {}

/// A token that [`verify`] took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verified {
    /// The scope of the token.
    pub scope: Scope,
    /// The expiry, in milliseconds since the epoch.
    pub exp_ms: u64,
    /// The index of the secret that gives the MAC: 0 for the current one,
    /// 1 for the one before it.
    pub secret: usize,
}

/// The lowercase hex MAC of a token of `scope` that ends at `exp_ms`.
pub fn mac(secret: &Secret, exp_ms: u64, scope: Scope) -> String {
    let bytes = secret.hmac(exp_ms, scope).finalize().into_bytes();
    let mut out = String::with_capacity(MAC_HEX);
    for b in bytes {
        out.push(char::from(HEX[usize::from(b >> 4)]));
        out.push(char::from(HEX[usize::from(b & 0xf)]));
    }
    out
}

const HEX: &[u8; 16] = b"0123456789abcdef";

/// A token of `scope` that lives `life_ms` from `now_ms`.
pub fn mint(secret: &Secret, scope: Scope, now_ms: u64, life_ms: u64) -> Result<String, Error> {
    if life_ms == 0 || life_ms > LIFE_MAX_MS {
        return Err(Error::Life);
    }
    let exp_ms = now_ms.checked_add(life_ms).filter(|e| *e <= EXPIRY_MAX).ok_or(Error::Time)?;
    Ok(format!("{PREFIX}.{exp_ms}.{}.{}", scope.name(), mac(secret, exp_ms, scope)))
}

/// Take `token` at a relay of `scope` whose secrets are `secrets` (the
/// current one first) at `now_ms`, or refuse it. The checks run in this
/// order: the form, the scope, the form of the MAC, the window, the MAC.
/// The MAC is compared in constant time with each secret.
pub fn verify(secrets: &[Secret], scope: Scope, token: &str, now_ms: u64) -> Result<Verified, Refusal> {
    let (exp_ms, scope_text, mac_text) = parts(token).ok_or(Refusal::Form)?;
    let theirs = Scope::parse(scope_text).ok_or(Refusal::Scope)?;
    if theirs != scope {
        return Err(Refusal::OtherScope);
    }
    let given = unhex(mac_text).ok_or(Refusal::MacForm)?;
    if exp_ms <= now_ms {
        return Err(Refusal::Expired);
    }
    if exp_ms - now_ms > AHEAD_MAX_MS {
        return Err(Refusal::TooFar);
    }
    if secrets.is_empty() {
        return Err(Refusal::NoSecret);
    }
    // Each secret is tried, also after a match, so that the time does not
    // tell which secret took the token.
    let mut taken = None;
    for (i, secret) in secrets.iter().enumerate() {
        if secret.hmac(exp_ms, scope).verify_slice(&given).is_ok() && taken.is_none() {
            taken = Some(i);
        }
    }
    taken.map(|secret| Verified { scope, exp_ms, secret }).ok_or(Refusal::Mac)
}

/// The expiry, the scope and the MAC of `token`, once its form is right.
fn parts(token: &str) -> Option<(u64, &str, &str)> {
    if token.len() > TEXT_MAX {
        return None;
    }
    let mut it = token.split('.');
    let (prefix, exp, scope, mac) = (it.next()?, it.next()?, it.next()?, it.next()?);
    if it.next().is_some() || prefix != PREFIX || scope.is_empty() {
        return None;
    }
    let canonical =
        !exp.is_empty() && exp.bytes().all(|b| b.is_ascii_digit()) && !(exp.len() > 1 && exp.starts_with('0'));
    let exp: u64 = exp.parse().ok().filter(|_| canonical).filter(|e| *e <= EXPIRY_MAX)?;
    Some((exp, scope, mac))
}

/// The 32 bytes of 64 lowercase hex digits.
fn unhex(text: &str) -> Option<[u8; 32]> {
    let digits = text.as_bytes();
    if digits.len() != MAC_HEX {
        return None;
    }
    let value = |d: u8| HEX.iter().position(|h| *h == d).and_then(|v| u8::try_from(v).ok());
    let mut out = [0u8; 32];
    for (byte, &[high, low]) in out.iter_mut().zip(digits.as_chunks::<2>().0) {
        *byte = (value(high)? << 4) | value(low)?;
    }
    Some(out)
}
