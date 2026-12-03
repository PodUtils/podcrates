//! The hybrid key exchange group X25519MLKEM768 (codepoint 0x11EC,
//! draft-ietf-tls-ecdhe-mlkem): ML-KEM-768 of FIPS 203 (`ml-kem`) and X25519
//! (`x25519-dalek`), both pure Rust. The secret holds while one of the two
//! holds: a connection that an attacker records today stays closed after a
//! later break of X25519.
//!
//! **The ML-KEM part comes first** in each share and in the secret, as the
//! draft says for this group alone (the other hybrid groups put the curve
//! first). The client share is the encapsulation key (1184 bytes) and the
//! X25519 key (32); the server share is the ciphertext (1088) and the
//! X25519 key (32); the secret is the ML-KEM secret (32) and the X25519
//! secret (32). The vectors of `hybrid_tests.rs` come from Go's
//! `crypto/mlkem` and `crypto/ecdh`, a stack that this crate did not write.
//!
//! **The X25519 part is also offered alone.** The exchange names X25519 as
//! its hybrid component, so rustls puts a second share, X25519, in the same
//! ClientHello when the provider also has X25519. A server that does not
//! know the hybrid group takes that share with no HelloRetryRequest.
//!
//! TLS 1.3 only: TLS 1.2 has no key encapsulation.

use std::fmt;

use ml_kem::ml_kem_768::{Ciphertext, DecapsulationKey, EncapsulationKey};
use ml_kem::{B32, Decapsulate as _, Key, KeyExport as _, Seed};
use rustls::crypto::{
    ActiveKeyExchange, CompletedKeyExchange, CryptoProvider, SecureRandom, SharedSecret, SupportedKxGroup,
};
use rustls::{Error, NamedGroup, PeerMisbehaved, ProtocolVersion};
use zeroize::Zeroizing;

use super::random::OsRandom;
use super::x25519::{self, X25519Exchange};

/// The length of an ML-KEM-768 encapsulation key (FIPS 203, table 3).
pub const ENCAPSULATION_KEY_LEN: usize = 1184;
/// The length of an ML-KEM-768 ciphertext.
pub const CIPHERTEXT_LEN: usize = 1088;
/// The client share: the encapsulation key, then the X25519 key.
pub const CLIENT_SHARE_LEN: usize = ENCAPSULATION_KEY_LEN + x25519::LEN;
/// The server share: the ciphertext, then the X25519 key.
pub const SERVER_SHARE_LEN: usize = CIPHERTEXT_LEN + x25519::LEN;
/// The shared secret: the ML-KEM secret, then the X25519 secret.
pub const SECRET_LEN: usize = 32 + x25519::LEN;

/// The group. Its name is `NamedGroup::X25519MLKEM768`.
pub static X25519MLKEM768: &dyn SupportedKxGroup = &Hybrid;

/// A decapsulation key left in memory after a dropped key exchange is a key
/// that outlives its session. ml-kem wipes it on drop with its `zeroize`
/// feature, which the workspace turns on; this does not compile without it.
const _: fn() = || {
    fn wipes_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    wipes_on_drop::<DecapsulationKey>();
};

struct Hybrid;

impl fmt::Debug for Hybrid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        NamedGroup::X25519MLKEM768.fmt(f)
    }
}

impl SupportedKxGroup for Hybrid {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        start_with(&OsRandom)
    }

    /// A KEM is not a Diffie-Hellman exchange: the server's share is a
    /// ciphertext to the client's key, so the default (`start`, then
    /// `complete`) does not apply.
    fn start_and_complete(&self, client_share: &[u8]) -> Result<CompletedKeyExchange, Error> {
        accept_with(client_share, &OsRandom)
    }

    fn ffdhe_group(&self) -> Option<rustls::ffdhe_groups::FfdheGroup<'static>> {
        None
    }

    fn name(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn usable_for_version(&self, version: ProtocolVersion) -> bool {
        version == ProtocolVersion::TLSv1_3
    }
}

/// `provider` with X25519MLKEM768 first: its own group of that name where
/// it has one (aws-lc-rs), else the one of this module. The other groups
/// keep their order, and the suites, the signatures and the random source
/// stay as they are. A binary that keeps ring for its suites gets the hybrid
/// group with one call:
/// `Arc::new(pod_tls::crypto::hybrid_first(rustls::crypto::ring::default_provider()))`.
/// The first hello also holds an X25519 share where the provider has X25519.
pub fn hybrid_first(mut provider: CryptoProvider) -> CryptoProvider {
    let own = provider.kx_groups.iter().position(|g| g.name() == NamedGroup::X25519MLKEM768);
    let group = own.map_or(X25519MLKEM768, |at| provider.kx_groups.remove(at));
    provider.kx_groups.insert(0, group);
    provider
}

/// The client's side: an ML-KEM-768 key from a 64-byte seed (`d || z` of
/// FIPS 203), then an X25519 key, each drawn from `random` in this order.
/// A source that gives no bytes is `Error::FailedToGetRandomBytes`.
pub fn start_with(random: &dyn SecureRandom) -> Result<Box<dyn ActiveKeyExchange>, Error> {
    let mut seed = Zeroizing::new(Seed::default());
    random.fill(seed.as_mut_slice())?;
    let kem = DecapsulationKey::from_seed(*seed);
    let x25519 = x25519::start(random)?;
    let mut share = Vec::with_capacity(CLIENT_SHARE_LEN);
    share.extend_from_slice(&kem.encapsulation_key().to_bytes());
    share.extend_from_slice(x25519.pub_key());
    Ok(Box::new(HybridExchange { kem, x25519, share }))
}

/// The server's side: the ciphertext to the client's key, with the 32
/// bytes `m` of FIPS 203 from `random`, then an X25519 key from `random`.
/// A share of another length, or an encapsulation key that fails the check
/// of FIPS 203, section 7.2, is an invalid key share.
pub fn accept_with(client_share: &[u8], random: &dyn SecureRandom) -> Result<CompletedKeyExchange, Error> {
    if client_share.len() != CLIENT_SHARE_LEN {
        return Err(PeerMisbehaved::InvalidKeyShare.into());
    }
    let (key, x25519_share) = client_share.split_at(ENCAPSULATION_KEY_LEN);
    let key = Key::<EncapsulationKey>::try_from(key).map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
    let key = EncapsulationKey::new(&key).map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
    let mut m = Zeroizing::new(B32::default());
    random.fill(m.as_mut_slice())?;
    let (ciphertext, kem_secret) = key.encapsulate_deterministic(&m);
    let kem_secret = Zeroizing::new(kem_secret);
    let x25519 = x25519::start(random)?;
    let x25519_secret = x25519.agree(x25519_share)?;
    let mut pub_key = Vec::with_capacity(SERVER_SHARE_LEN);
    pub_key.extend_from_slice(&ciphertext);
    pub_key.extend_from_slice(x25519.pub_key());
    Ok(CompletedKeyExchange {
        group: NamedGroup::X25519MLKEM768,
        pub_key,
        secret: joined(&kem_secret, x25519_secret.secret_bytes()),
    })
}

/// The secret of the draft: the ML-KEM secret, then the X25519 secret. The
/// vector has its full size at once, so no copy is left by a reallocation;
/// `SharedSecret` wipes it on drop.
fn joined(kem: &[u8], x25519: &[u8]) -> SharedSecret {
    let mut secret = Vec::with_capacity(SECRET_LEN);
    secret.extend_from_slice(kem);
    secret.extend_from_slice(x25519);
    SharedSecret::from(secret)
}

struct HybridExchange {
    /// Wiped when the exchange is dropped (see the assertion above).
    kem: DecapsulationKey,
    x25519: X25519Exchange,
    share: Vec<u8>,
}

impl ActiveKeyExchange for HybridExchange {
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, Error> {
        if peer.len() != SERVER_SHARE_LEN {
            return Err(PeerMisbehaved::InvalidKeyShare.into());
        }
        let (ciphertext, x25519_share) = peer.split_at(CIPHERTEXT_LEN);
        let ciphertext = Ciphertext::try_from(ciphertext).map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
        // ML-KEM rejects a bad ciphertext implicitly (FIPS 203): the secret
        // is then a value that the server does not have, and the Finished
        // message of the handshake fails.
        let kem_secret = Zeroizing::new(self.kem.decapsulate(&ciphertext));
        let x25519_secret = self.x25519.agree(x25519_share)?;
        Ok(joined(&kem_secret, x25519_secret.secret_bytes()))
    }

    /// The X25519 part, which rustls offers as a second share.
    fn hybrid_component(&self) -> Option<(NamedGroup, &[u8])> {
        Some((NamedGroup::X25519, self.x25519.pub_key()))
    }

    /// The server took the X25519 share alone.
    fn complete_hybrid_component(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, Error> {
        self.x25519.agree(peer)
    }

    fn ffdhe_group(&self) -> Option<rustls::ffdhe_groups::FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519MLKEM768
    }

    fn pub_key(&self) -> &[u8] {
        &self.share
    }
}

#[cfg(test)]
#[path = "hybrid_tests.rs"]
mod tests;
