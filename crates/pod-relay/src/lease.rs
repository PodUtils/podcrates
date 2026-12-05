//! A lease (`docs/wire.md`, "Leases"; cfb's ask A-S-14, PodUtils/podssh@T-722): a
//! short credential of one use that an issuer's Ed25519 key signs for one
//! relay host (the audience), one path of an upgrade (the target) and one
//! window. A caller sends it in `X-Relay-Lease` in the place of a relay
//! token: it puts the lease where a token goes, and `pod-ws` writes it under
//! that header on each road ([`pod_ws::handshake::credential_header`]).
//!
//! The form: [`MAGIC`] (12 bytes), the issuer's key (32), `nbf` and `exp`
//! (u64, big-endian, seconds since the epoch), a nonce (16), the audience (a
//! u8 length, then its bytes), the target (a u16 length, then its bytes),
//! then the issuer's signature of each byte before it (64). Its text is
//! [`PREFIX`] and the base64url of the bytes, with no padding.
//!
//! The relay role checks a lease before the upgrade with [`Leases::verify`],
//! and takes each lease once. The module does no IO but [`read_file`], so a
//! relay role on `wasm32` takes it too.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use pod_identity::{Identity, PublicKey};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::once::{NotTaken, Record};

pub use pod_ws::handshake::{LEASE_HEADER as HEADER, LEASE_PREFIX as PREFIX};

/// The first bytes of a lease: the form and its version.
pub const MAGIC: &[u8; 12] = b"pod-lease/1\n";
/// The longest window of a lease: `exp` is at most this after `nbf`.
pub const LIFE: u64 = 300;
/// The skew of the clocks that the verifier allows at each end of a window.
pub const SKEW: u64 = 10;
/// The longest audience: a DNS name.
pub const MAX_AUDIENCE: usize = 253;
/// The longest target: a path of an upgrade.
pub const MAX_TARGET: usize = 1024;
/// The most live entries of a verifier's record of the leases it took.
pub const SEEN: usize = 16_384;
/// The largest file of a lease that [`read_file`] reads.
pub const MAX_FILE: u64 = 4096;

/// The size of the fixed fields before the audience.
const FIXED: usize = MAGIC.len() + 32 + 8 + 8 + 16;

/// The audience as the verifier compares it: lowercase, with no last dot.
fn host_form(host: &str) -> String {
    host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase()
}

/// The fields of a lease before its signature: what the issuer signs.
#[derive(Clone)]
pub struct Unsigned {
    message: Vec<u8>,
}

impl Unsigned {
    /// A lease of `issuer` for the relay host `audience` and the path
    /// `target`, valid from `nbf` to `exp`, with the issuer's fresh `nonce`.
    /// A field out of its bounds is refused with [`Refused::Form`] or
    /// [`Refused::Life`].
    pub fn new(
        issuer: PublicKey,
        audience: &str,
        target: &str,
        nbf: u64,
        exp: u64,
        nonce: [u8; 16],
    ) -> Result<Unsigned, Refused> {
        let audience = host_form(audience);
        if !fields_fit(&audience, target) {
            return Err(Refused::Form);
        }
        if exp <= nbf || exp - nbf > LIFE {
            return Err(Refused::Life);
        }
        let mut message = Vec::with_capacity(FIXED + 3 + audience.len() + target.len());
        message.extend_from_slice(MAGIC);
        message.extend_from_slice(&issuer.0);
        message.extend_from_slice(&nbf.to_be_bytes());
        message.extend_from_slice(&exp.to_be_bytes());
        message.extend_from_slice(&nonce);
        message.push(audience.len() as u8);
        message.extend_from_slice(audience.as_bytes());
        message.extend_from_slice(&(target.len() as u16).to_be_bytes());
        message.extend_from_slice(target.as_bytes());
        Ok(Unsigned { message })
    }

    /// The bytes that the issuer signs, as they are.
    pub fn message(&self) -> &[u8] {
        &self.message
    }

    /// The text of the lease, with the issuer's `signature` of
    /// [`Unsigned::message`].
    pub fn signed(&self, signature: &[u8; 64]) -> Zeroizing<String> {
        let mut bytes = Zeroizing::new(Vec::with_capacity(self.message.len() + 64));
        bytes.extend_from_slice(&self.message);
        bytes.extend_from_slice(signature);
        Zeroizing::new(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(&*bytes)))
    }
}

/// Whether an audience and a target fit the form: a host of 1 to 253 bytes
/// with no space, no slash and no control character, and a path of 1 to
/// 1024 visible ASCII bytes that starts with `/` and holds no query.
fn fields_fit(audience: &str, target: &str) -> bool {
    let host = |c: char| c.is_ascii_graphic() && !"/?#@".contains(c);
    (1..=MAX_AUDIENCE).contains(&audience.len())
        && audience.chars().all(host)
        && (1..=MAX_TARGET).contains(&target.len())
        && target.starts_with('/')
        && target.bytes().all(|b| b.is_ascii_graphic() && b != b'?' && b != b'#')
}

/// A lease that `issuer` signs, from `nbf` for `life` seconds.
pub fn mint(
    issuer: &Identity,
    audience: &str,
    target: &str,
    nbf: u64,
    life: u64,
    nonce: [u8; 16],
) -> Result<Zeroizing<String>, Refused> {
    let unsigned = Unsigned::new(issuer.public(), audience, target, nbf, nbf.saturating_add(life), nonce)?;
    Ok(unsigned.signed(&issuer.sign(unsigned.message())))
}

/// A lease, read: its fields, unchecked but for the form.
#[derive(Clone)]
pub struct Lease {
    pub issuer: PublicKey,
    pub nbf: u64,
    pub exp: u64,
    pub audience: String,
    pub target: String,
    signed: Vec<u8>,
    signature: [u8; 64],
}

/// The nonce and the signature stay out of each print.
impl fmt::Debug for Lease {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Lease")
            .field("issuer", &self.issuer.fingerprint())
            .field("audience", &self.audience)
            .field("target", &self.target)
            .field("nbf", &self.nbf)
            .field("exp", &self.exp)
            .finish_non_exhaustive()
    }
}

impl Lease {
    /// The lease of the text `text`: the prefix, the base64url, the magic,
    /// each length and each field's bounds are checked; the signature not.
    pub fn read(text: &str) -> Result<Lease, Refused> {
        let encoded = text.strip_prefix(PREFIX).ok_or(Refused::Form)?;
        // A text longer than the largest lease is not decoded.
        if encoded.len() > (FIXED + 3 + MAX_AUDIENCE + MAX_TARGET + 64) * 4 / 3 + 4 {
            return Err(Refused::Form);
        }
        let bytes = Zeroizing::new(URL_SAFE_NO_PAD.decode(encoded).map_err(|_| Refused::Form)?);
        Lease::from_bytes(&bytes)
    }

    fn from_bytes(bytes: &[u8]) -> Result<Lease, Refused> {
        if bytes.len() < FIXED + 3 + 64 || !bytes.starts_with(MAGIC) {
            return Err(Refused::Form);
        }
        let number = |at: usize| u64::from_be_bytes(bytes[at..at + 8].try_into().expect("8 bytes"));
        let m = MAGIC.len();
        let issuer = PublicKey(bytes[m..m + 32].try_into().expect("32 bytes"));
        let (nbf, exp) = (number(m + 32), number(m + 40));
        let audience_len = bytes[FIXED] as usize;
        let target_at = FIXED + 1 + audience_len;
        let after = bytes.get(target_at..target_at + 2).ok_or(Refused::Form)?;
        let target_len = u16::from_be_bytes([after[0], after[1]]) as usize;
        let signed_len = target_at + 2 + target_len;
        if bytes.len() != signed_len + 64 {
            return Err(Refused::Form);
        }
        let text = |at: usize, len: usize| std::str::from_utf8(&bytes[at..at + len]).map_err(|_| Refused::Form);
        let audience = text(FIXED + 1, audience_len)?.to_string();
        let target = text(target_at + 2, target_len)?.to_string();
        if !fields_fit(&audience, &target) || audience != host_form(&audience) {
            return Err(Refused::Form);
        }
        Ok(Lease {
            issuer,
            nbf,
            exp,
            audience,
            target,
            signed: bytes[..signed_len].to_vec(),
            signature: bytes[signed_len..].try_into().expect("64 bytes"),
        })
    }

    /// Whether the lease is for the relay host `host`.
    pub fn is_for(&self, host: &str) -> bool {
        self.audience == host_form(host)
    }

    /// The digest that names the lease once taken: SHA-256 of the signed
    /// bytes.
    pub fn digest(&self) -> [u8; 32] {
        Sha256::digest(&self.signed).into()
    }
}

/// Why a verifier refused a lease: one class for each check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not the form of a lease.
    Form,
    /// It is for another relay host.
    Audience,
    /// It is for another path.
    Target,
    /// Its issuer is not a key that the relay takes.
    Issuer,
    /// Its signature does not verify under its issuer's key.
    Signature,
    /// Its `exp` is not after its `nbf`, or more than [`LIFE`] after it.
    Life,
    /// Its `nbf` is more than [`SKEW`] after now.
    Early,
    /// Now is at or after its `exp` and the skew.
    Expired,
    /// It was used already.
    Spent,
    /// The record of the leases is full, so it cannot be recorded.
    Full,
}

impl Refused {
    /// The class's stable name, for a log, a vector and a test.
    pub fn name(self) -> &'static str {
        match self {
            Refused::Form => "form",
            Refused::Audience => "audience",
            Refused::Target => "target",
            Refused::Issuer => "issuer",
            Refused::Signature => "signature",
            Refused::Life => "life",
            Refused::Early => "early",
            Refused::Expired => "expired",
            Refused::Spent => "spent",
            Refused::Full => "full",
        }
    }
}

/// The text names the class and the rule, never a byte of the lease.
impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let why = match self {
            Refused::Form => "it is not a lease",
            Refused::Audience => "it is for another relay host",
            Refused::Target => "it is for another path",
            Refused::Issuer => "its issuer is not a key that this relay takes",
            Refused::Signature => "its signature does not verify",
            Refused::Life => "its window is not 1 to 300 s",
            Refused::Early => "its window starts later than now and the skew",
            Refused::Expired => "its window ended",
            Refused::Spent => "it was used already",
            Refused::Full => "the record of leases is full",
        };
        write!(f, "a lease refused ({}): {why}", self.name())
    }
}

impl std::error::Error for Refused {}

/// A lease that let an upgrade in: what the relay's line says of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified {
    pub issuer: PublicKey,
    pub nbf: u64,
    pub exp: u64,
}

/// A relay's verifier of leases: the record of each lease for its window.
pub struct Leases {
    taken: Record,
}

/// The count of the record, never a lease.
impl fmt::Debug for Leases {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Leases").field("held", &self.taken.held()).field("limit", &self.taken.limit()).finish()
    }
}

impl Default for Leases {
    fn default() -> Leases {
        Leases::with_limit(SEEN)
    }
}

impl Leases {
    /// A verifier whose record holds at most `limit` live entries.
    pub fn with_limit(limit: usize) -> Leases {
        Leases { taken: Record::with_limit(limit) }
    }

    /// Check the lease `text` of an upgrade to `target` at the relay host
    /// `audience`, at `now` (seconds since the epoch); `issuers` says
    /// whether the relay takes an issuer's key. `Ok` once: the lease is
    /// recorded until its window and the skew end.
    pub fn verify(
        &self,
        text: &str,
        audience: &str,
        target: &str,
        issuers: impl Fn(&PublicKey) -> bool,
        now: u64,
    ) -> Result<Verified, Refused> {
        let lease = Lease::read(text)?;
        if !lease.is_for(audience) {
            return Err(Refused::Audience);
        }
        if lease.target != target {
            return Err(Refused::Target);
        }
        if !issuers(&lease.issuer) {
            return Err(Refused::Issuer);
        }
        if !lease.issuer.verifies(&lease.signed, &lease.signature) {
            return Err(Refused::Signature);
        }
        if lease.exp <= lease.nbf || lease.exp - lease.nbf > LIFE {
            return Err(Refused::Life);
        }
        if lease.nbf > now.saturating_add(SKEW) {
            return Err(Refused::Early);
        }
        let until = lease.exp.saturating_add(SKEW);
        if now >= until {
            return Err(Refused::Expired);
        }
        self.taken.take(lease.digest(), until, now).map_err(|e| match e {
            NotTaken::Used => Refused::Spent,
            NotTaken::Full => Refused::Full,
        })?;
        Ok(Verified { issuer: lease.issuer, nbf: lease.nbf, exp: lease.exp })
    }
}

/// The lease in the file `path`, for a client: read as a key is read (a
/// private file of the user, no link, at most [`MAX_FILE`] bytes), with the
/// white space at its ends cut, and refused when it is not the form of a
/// lease. A refusal names the file and its rule, never a byte of it.
pub fn read_file(path: &std::path::Path) -> Result<Zeroizing<String>, String> {
    let bytes = Zeroizing::new(pod_core::files::read_secret(path, MAX_FILE)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("{} holds no text of a lease", path.display()))?;
    let text = Zeroizing::new(text.trim().to_string());
    Lease::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text)
}

#[cfg(test)]
#[path = "lease_tests.rs"]
mod tests;
