//! The ephemeral X25519 exchange of the pure provider (`kx::X25519`) and the
//! classical part of the hybrid group (`hybrid::X25519MLKEM768`).

use rustls::crypto::{ActiveKeyExchange, SecureRandom, SharedSecret};
use rustls::{Error, NamedGroup, PeerMisbehaved};
use x25519_dalek::{PublicKey, StaticSecret};
use zeroize::Zeroize as _;

/// The length of a key share and of a shared secret of X25519.
pub(crate) const LEN: usize = 32;

/// A private scalar left in memory after a dropped key exchange is a key that
/// outlives the session it belonged to. `StaticSecret` wipes itself on drop
/// with x25519-dalek's `zeroize` feature, which the workspace turns on, and
/// says so with `ZeroizeOnDrop` (3.0); this does not compile without it. (A
/// wiped copy of the bytes, the earliest guard, left the scalar inside
/// `StaticSecret` as it was.)
const _: fn() = || {
    fn wipes_on_drop<T: zeroize::ZeroizeOnDrop>() {}
    wipes_on_drop::<StaticSecret>();
};

/// An X25519 exchange, its secret drawn from `random`. `x25519-dalek`'s
/// `StaticSecret` keeps the 32 bytes as they are and clamps the scalar at
/// each use (`mul_clamped`), which is what RFC 7748 requires.
pub(crate) fn start(random: &dyn SecureRandom) -> Result<X25519Exchange, Error> {
    let mut bytes = [0u8; LEN];
    random.fill(&mut bytes)?;
    let secret = StaticSecret::from(bytes);
    bytes.zeroize();
    let public = PublicKey::from(&secret).to_bytes();
    Ok(X25519Exchange { secret, public })
}

pub(crate) struct X25519Exchange {
    /// Wiped when the exchange is dropped (see the assertion above).
    secret: StaticSecret,
    public: [u8; LEN],
}

impl X25519Exchange {
    /// The shared secret with the share `peer`, which `complete` gives to
    /// rustls and the hybrid group puts after the secret of ML-KEM.
    pub(crate) fn agree(&self, peer: &[u8]) -> Result<SharedSecret, Error> {
        // RFC 8446 §4.2.8.2: a key share in curve25519 is exactly 32 bytes,
        // and a length that is not is a malformed share rather than one to be
        // padded or truncated.
        let peer: [u8; LEN] = peer.try_into().map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
        let shared = self.secret.diffie_hellman(&PublicKey::from(peer));
        // An all-zero shared secret is the small-subgroup / low-order-point
        // case. RFC 8446 requires it be treated as an invalid key share, and
        // x25519-dalek deliberately leaves the check to the caller.
        if !shared.was_contributory() {
            return Err(PeerMisbehaved::InvalidKeyShare.into());
        }
        Ok(SharedSecret::from(&shared.as_bytes()[..]))
    }
}

impl ActiveKeyExchange for X25519Exchange {
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, Error> {
        self.agree(peer)
    }

    fn ffdhe_group(&self) -> Option<rustls::ffdhe_groups::FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        NamedGroup::X25519
    }

    fn pub_key(&self) -> &[u8] {
        &self.public
    }
}
