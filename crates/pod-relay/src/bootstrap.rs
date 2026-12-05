//! A bootstrap lease (`docs/wire.md`, "Bootstrap leases"; GitHub #277): a
//! lease of `scope: "bootstrap-pair"`, whose target is `/v1/pair`, lets one
//! `POST /v1/pair` in, in the place of a token. A provisioner gives it to a
//! new host, which makes its own pair with it once, then renews the pair
//! ([`crate::sliding`]).
//!
//! It is a lease of [`crate::lease`] and nothing more: the same form, the
//! same signer, the same check, and the same record of each lease taken, so
//! a second use is refused as `spent`. A relay role mints one at `POST
//! /v1/mint` with `{"scope":"bootstrap-pair"}` for a caller that its policy
//! takes; an issuer that the relay takes mints one with [`lease::mint`] and
//! the target [`TARGET`]. The module does no IO and reads no clock.

use std::fmt;

use serde::Deserialize;
use serde_json::Value;
use zeroize::Zeroizing;

use crate::lease::{self, Lease, Leases, Refused, Verified};
use pod_identity::{Identity, PublicKey};

/// The target of a bootstrap lease: the path that makes a pair.
pub const TARGET: &str = "/v1/pair";
/// The scope of a bootstrap lease in `/v1/mint`.
pub const SCOPE: &str = "bootstrap-pair";
/// The scope of a forward token in `/v1/mint`.
pub const FORWARD: &str = "forward";

/// What a body of `/v1/mint` asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// A forward token: `{}`, an empty body, or `{"scope":"forward"}`.
    Forward,
    /// A bootstrap lease: `{"scope":"bootstrap-pair"}`.
    BootstrapPair,
}

impl Scope {
    /// The scope's name on the wire.
    pub fn name(self) -> &'static str {
        match self {
            Scope::Forward => FORWARD,
            Scope::BootstrapPair => SCOPE,
        }
    }

    /// The body of `/v1/mint` that asks for this scope.
    pub fn body(self) -> String {
        match self {
            Scope::Forward => "{}".to_string(),
            Scope::BootstrapPair => format!(r#"{{"scope":"{SCOPE}"}}"#),
        }
    }

    /// The scope of a body of `/v1/mint`, as a relay role reads it. `None`:
    /// not an object, or another scope, a `400`. Other members are kept out.
    pub fn read(body: &[u8]) -> Option<Scope> {
        if body.iter().all(u8::is_ascii_whitespace) {
            return Some(Scope::Forward);
        }
        let value: Value = serde_json::from_slice(body).ok()?;
        match value.as_object()?.get("scope") {
            None => Some(Scope::Forward),
            Some(scope) => match scope.as_str()? {
                FORWARD => Some(Scope::Forward),
                SCOPE => Some(Scope::BootstrapPair),
                _ => None,
            },
        }
    }
}

/// A bootstrap lease, minted: its text and its end. Its `Debug` shows no
/// lease.
pub struct Minted {
    lease: Zeroizing<String>,
    /// The end of the lease's window, in milliseconds since the epoch.
    pub expires_ms: u64,
}

impl fmt::Debug for Minted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Minted").field("expires_ms", &self.expires_ms).finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
struct Wire {
    lease: String,
    expires: u64,
    scope: String,
}

impl Minted {
    /// The lease, for `X-Relay-Lease` of one `POST /v1/pair`.
    pub fn lease(&self) -> &str {
        &self.lease
    }

    /// The answer of `/v1/mint`, as a relay role writes it: `lease`,
    /// `expires` and `scope`, in this order, with no space.
    pub fn text(&self) -> Zeroizing<String> {
        Zeroizing::new(format!(r#"{{"lease":"{}","expires":{},"scope":"{SCOPE}"}}"#, self.lease.as_str(), self.expires_ms))
    }

    /// The answer `body` of `/v1/mint`, as a client reads it: a lease of
    /// the scope, for the relay host `host` and [`TARGET`], whose end is
    /// `expires`. No refusal quotes the body.
    pub fn read(body: &[u8], host: &str) -> Result<Minted, Refused> {
        let wire: Wire = serde_json::from_slice(body).map_err(|_| Refused::Form)?;
        let text = Zeroizing::new(wire.lease);
        let read = Lease::read(&text)?;
        if wire.scope != SCOPE || wire.expires != read.exp.saturating_mul(1000) {
            return Err(Refused::Form);
        }
        if !read.is_for(host) {
            return Err(Refused::Audience);
        }
        if read.target != TARGET {
            return Err(Refused::Target);
        }
        Ok(Minted { lease: text, expires_ms: wire.expires })
    }
}

/// A bootstrap lease that `signer` signs for the relay host `host`, from
/// `now` (seconds since the epoch) for [`lease::LIFE`] seconds, with the
/// caller's fresh `nonce`.
pub fn mint(signer: &Identity, host: &str, now: u64, nonce: [u8; 16]) -> Result<Minted, Refused> {
    let lease = lease::mint(signer, host, TARGET, now, lease::LIFE, nonce)?;
    Ok(Minted { lease, expires_ms: now.saturating_add(lease::LIFE).saturating_mul(1000) })
}

/// Take the bootstrap lease `text` of a `POST /v1/pair` at the relay host
/// `host`, at `now`: [`Leases::verify`] with the target [`TARGET`]. `Ok`
/// once; a second use is [`Refused::Spent`].
pub fn take(
    leases: &Leases,
    text: &str,
    host: &str,
    issuers: impl Fn(&PublicKey) -> bool,
    now: u64,
) -> Result<Verified, Refused> {
    leases.verify(text, host, TARGET, issuers, now)
}

#[cfg(test)]
#[path = "bootstrap_tests.rs"]
mod tests;
