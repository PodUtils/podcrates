//! A new P-256 key for a server: the key that [`super::signing_key`] takes.
//! `rcgen`'s `KeyPair::generate()` makes P-384, which the server refuses.
//! The scalar comes from the system's entropy (`pod-core`) and the PKCS #8
//! is written by hand, so that the helper adds no dependency that the
//! server does not have already. A binary that does not call it drops it.

use pod_core::entropy::{Entropy, OsEntropy};
use zeroize::Zeroizing;

/// The PKCS #8 of a P-256 key with its public point, before the scalar
/// (RFC 5915 inside RFC 5208), as ring and OpenSSL write it.
const PKCS8_HEAD: [u8; 36] = [
    0x30, 0x81, 0x87, 0x02, 0x01, 0x00, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08,
    0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x04, 0x6d, 0x30, 0x6b, 0x02, 0x01, 0x01, 0x04, 0x20,
];
/// Between the scalar and the uncompressed point.
const PKCS8_POINT: [u8; 5] = [0xa1, 0x44, 0x03, 0x42, 0x00];
/// Draws of a scalar before the source is taken as broken: a draw of 32
/// bytes is no valid scalar about once in 2^32 draws.
const DRAWS: usize = 8;

/// A new P-256 key (prime256v1) as PKCS #8 DER, from the system's entropy.
/// [`super::signing_key`] takes it as a `PRIVATE KEY` PEM block, and
/// `rcgen::KeyPair::try_from` takes the DER, for a test leaf that the server
/// serves. Use it in place of `rcgen::KeyPair::generate()`: that makes a
/// P-384 key, and the server refuses P-384.
pub fn generate_key() -> Result<Zeroizing<Vec<u8>>, String> {
    let mut scalar = Zeroizing::new([0u8; 32]);
    for _ in 0..DRAWS {
        OsEntropy.fill(&mut scalar[..]).map_err(|e| format!("no P-256 key could be made: {e}"))?;
        let Ok(secret) = p256::ecdsa::SigningKey::from_slice(&scalar[..]) else { continue };
        let point = secret.verifying_key().to_sec1_point(false);
        let mut der = Zeroizing::new(Vec::with_capacity(PKCS8_HEAD.len() + 32 + PKCS8_POINT.len() + 65));
        der.extend_from_slice(&PKCS8_HEAD);
        der.extend_from_slice(&scalar[..]);
        der.extend_from_slice(&PKCS8_POINT);
        der.extend_from_slice(point.as_bytes());
        return Ok(der);
    }
    Err("no P-256 key could be made: the system's random bytes gave no valid scalar".into())
}
