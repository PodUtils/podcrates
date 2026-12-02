//! Ephemeral key exchange: X25519, secp256r1 and secp384r1.
//!
//! **Each group here completed a handshake with a TLS stack that this crate
//! did not write**: X25519 and secp256r1 with the live relay, secp384r1 with
//! OpenSSL's `s_server` (`tests/tls12.rs`) and rustls (`tests/tls_group.rs`);
//! a group that had not would be a claim, not a capability. secp384r1 is
//! for the servers that take it alone (the magic-wormhole servers of Least
//! Authority).

use std::fmt;

use p256::elliptic_curve::sec1::{FromSec1Point, ModulusSize, ToSec1Point};
use p256::elliptic_curve::{AffinePoint, CurveArithmetic, FieldBytes, FieldBytesSize, PublicKey, SecretKey};
use rustls::crypto::{ActiveKeyExchange, GetRandomFailed, SecureRandom, SharedSecret, SupportedKxGroup};
use rustls::{Error, NamedGroup, PeerMisbehaved};
use x25519_dalek::{PublicKey as XPublicKey, StaticSecret};
use zeroize::Zeroize as _;

/// `x25519-dalek`'s `StaticSecret` keeps the 32 OS bytes as they are and
/// clamps the scalar at each use (`mul_clamped`), which is what RFC 7748
/// requires.
pub static X25519: &dyn SupportedKxGroup = &KxGroup { name: NamedGroup::X25519 };

pub static SECP256R1: &dyn SupportedKxGroup = &KxGroup { name: NamedGroup::secp256r1 };

pub static SECP384R1: &dyn SupportedKxGroup = &KxGroup { name: NamedGroup::secp384r1 };

struct KxGroup {
    name: NamedGroup,
}

impl fmt::Debug for KxGroup {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.name.fmt(f)
    }
}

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

impl SupportedKxGroup for KxGroup {
    fn start(&self) -> Result<Box<dyn ActiveKeyExchange>, Error> {
        start_with(self.name, &crate::crypto::random::OsRandom)
    }

    fn ffdhe_group(&self) -> Option<rustls::ffdhe_groups::FfdheGroup<'static>> {
        // Not an FFDHE group, and saying `None` explicitly avoids the
        // linker-unfriendly `FfdheGroup::from_named_group` the default
        // implementation calls.
        None
    }

    fn name(&self) -> NamedGroup {
        self.name
    }
}

/// Start a key exchange of `group`, its secret drawn from `random`. A source
/// that gives no bytes is `Error::FailedToGetRandomBytes`, never a panic: no
/// generator here can panic. The source is a parameter so that a test can
/// plant one that fails.
pub fn start_with(group: NamedGroup, random: &dyn SecureRandom) -> Result<Box<dyn ActiveKeyExchange>, Error> {
    match group {
        NamedGroup::X25519 => {
            let mut bytes = [0u8; 32];
            random.fill(&mut bytes)?;
            let secret = StaticSecret::from(bytes);
            let public = x25519_dalek::PublicKey::from(&secret);
            let exchange = X25519Exchange { secret, public: public.to_bytes().to_vec() };
            bytes.zeroize();
            Ok(Box::new(exchange))
        }
        NamedGroup::secp256r1 => Ok(Box::new(EcExchange::<p256::NistP256>::start(group, random)?)),
        NamedGroup::secp384r1 => Ok(Box::new(EcExchange::<p384::NistP384>::start(group, random)?)),
        // Unreachable: the only values of this type are the statics
        // above. This is a *local* configuration fault, not a peer fault,
        // so it is a `General` error and deliberately not one of the
        // `PeerMisbehaved` variants — blaming the peer for a bug in this
        // provider is how a real fault gets misdiagnosed.
        _ => {
            Err(Error::General("the pure provider: a key exchange group with no implementation was constructed".into()))
        }
    }
}

/// A secret of the curve `C` from as many drawn bytes as its field has (32
/// for P-256, 48 for P-384). A draw that is zero or not below the order of
/// the group (about one in 2^32 for P-256, less for P-384) is drawn again,
/// eight times at most; a source that gives only such draws is as broken as
/// one that gives none. `EphemeralSecret::random` would panic where the
/// source fails.
fn ec_secret<C: CurveArithmetic>(random: &dyn SecureRandom) -> Result<SecretKey<C>, Error> {
    for _ in 0..8 {
        let mut bytes = zeroize::Zeroizing::new(FieldBytes::<C>::default());
        random.fill(&mut bytes[..])?;
        if let Ok(secret) = SecretKey::<C>::from_bytes(&bytes) {
            return Ok(secret);
        }
    }
    Err(GetRandomFailed.into())
}

struct X25519Exchange {
    /// Wiped when the exchange is dropped (see `_static_secret_wipes`).
    secret: StaticSecret,
    public: Vec<u8>,
}

impl ActiveKeyExchange for X25519Exchange {
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, Error> {
        // RFC 8446 §4.2.8.2: a key share in curve25519 is exactly 32 bytes,
        // and a length that is not is a malformed share rather than one to be
        // padded or truncated.
        if peer.len() != 32 {
            return Err(PeerMisbehaved::InvalidKeyShare.into());
        }
        let peer_key = XPublicKey::from(<[u8; 32]>::try_from(peer).map_err(|_| {
            // Unreachable after the length check above, and kept rather than
            // unwrapped so a future edit to that check cannot turn a peer
            // error into a panic.
            PeerMisbehaved::InvalidKeyShare
        })?);
        let shared = self.secret.diffie_hellman(&peer_key);
        // An all-zero shared secret is the small-subgroup / low-order-point
        // case. RFC 8446 requires it be treated as an invalid key share, and
        // x25519-dalek deliberately leaves the check to the caller.
        if !shared.was_contributory() {
            return Err(PeerMisbehaved::InvalidKeyShare.into());
        }
        Ok(SharedSecret::from(shared.as_bytes().to_vec()))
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

/// An exchange over a NIST curve: secp256r1 (`p256`) or secp384r1 (`p384`).
struct EcExchange<C: CurveArithmetic> {
    /// Zeroized on drop by `elliptic-curve`.
    secret: SecretKey<C>,
    public: Vec<u8>,
    name: NamedGroup,
}

impl<C> EcExchange<C>
where
    C: CurveArithmetic,
    FieldBytesSize<C>: ModulusSize,
    AffinePoint<C>: FromSec1Point<C> + ToSec1Point<C>,
{
    fn start(name: NamedGroup, random: &dyn SecureRandom) -> Result<Self, Error> {
        let secret = ec_secret::<C>(random)?;
        let public = secret.public_key().to_sec1_point(false).as_bytes().to_vec();
        Ok(EcExchange { secret, public, name })
    }
}

impl<C> ActiveKeyExchange for EcExchange<C>
where
    C: CurveArithmetic,
    FieldBytesSize<C>: ModulusSize,
    AffinePoint<C>: FromSec1Point<C> + ToSec1Point<C>,
{
    fn complete(self: Box<Self>, peer: &[u8]) -> Result<SharedSecret, Error> {
        // SEC1 §2.3.3, cited by rustls's own reference: an uncompressed
        // point starts 0x04. A compressed or hybrid encoding is not what a
        // TLS key share may be.
        if peer.first() != Some(&0x04) {
            return Err(PeerMisbehaved::InvalidKeyShare.into());
        }
        let peer_key = PublicKey::<C>::from_sec1_bytes(peer).map_err(|_| PeerMisbehaved::InvalidKeyShare)?;
        let shared = p256::elliptic_curve::ecdh::diffie_hellman(self.secret.to_nonzero_scalar(), peer_key.as_affine());
        Ok(SharedSecret::from(shared.raw_secret_bytes().to_vec()))
    }

    fn ffdhe_group(&self) -> Option<rustls::ffdhe_groups::FfdheGroup<'static>> {
        None
    }

    fn group(&self) -> NamedGroup {
        self.name
    }

    fn pub_key(&self) -> &[u8] {
        &self.public
    }
}
