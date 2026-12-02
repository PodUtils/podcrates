//! ECDSA of NIST P-256 with SHA-256 (`ecdsa-sha2-nistp256`, RFC 5656) for
//! a CA, in pure Rust (`p256`): the issuer [`EcdsaP256`] and the check of
//! a signature.

use p256::ecdsa::signature::hazmat::{PrehashSigner, PrehashVerifier};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use sha2::{Digest, Sha256};

use super::Issuer;
use super::cert::{Reader, put};

const NAME: &str = "ecdsa-sha2-nistp256";
const CURVE: &str = "nistp256";

/// An ECDSA P-256 key of a CA. Its signatures are deterministic
/// (RFC 6979): the same data gives the same bytes.
pub struct EcdsaP256(SigningKey);

impl EcdsaP256 {
    /// The key of the scalar `scalar` (32 bytes, big endian), or none when
    /// it is zero or not below the order of the curve.
    pub fn from_scalar(scalar: &[u8; 32]) -> Option<EcdsaP256> {
        SigningKey::from_slice(scalar).ok().map(EcdsaP256)
    }

    /// The key of a `p256` signing key.
    pub fn new(key: SigningKey) -> EcdsaP256 {
        EcdsaP256(key)
    }
}

impl Issuer for EcdsaP256 {
    fn key_blob(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(104);
        put(&mut out, NAME.as_bytes());
        put(&mut out, CURVE.as_bytes());
        put(&mut out, self.0.verifying_key().to_sec1_point(false).as_bytes());
        out
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        let signature: Signature =
            self.0.sign_prehash(&Sha256::digest(data)).map_err(|_| "ECDSA P-256 did not sign".to_string())?;
        let bytes = signature.to_bytes();
        let mut inner = Vec::with_capacity(74);
        put(&mut inner, &mpint(&bytes[..32]));
        put(&mut inner, &mpint(&bytes[32..]));
        let mut out = Vec::with_capacity(97);
        put(&mut out, NAME.as_bytes());
        put(&mut out, &inner);
        Ok(out)
    }
}

/// An unsigned number of SSH (`mpint`): no zero byte first, and one zero
/// byte before a first byte with its high bit set.
fn mpint(value: &[u8]) -> Vec<u8> {
    let start = value.iter().position(|b| *b != 0).unwrap_or(value.len());
    let mut out = Vec::with_capacity(value.len() + 1);
    if value.get(start).is_some_and(|b| b & 0x80 != 0) {
        out.push(0);
    }
    out.extend_from_slice(&value[start..]);
    out
}

/// A scalar of 32 bytes from an `mpint`, or none when it is longer.
fn scalar(mpint: &[u8]) -> Option<[u8; 32]> {
    let start = mpint.iter().position(|b| *b != 0).unwrap_or(mpint.len());
    let digits = &mpint[start..];
    let mut out = [0u8; 32];
    out.get_mut(32usize.checked_sub(digits.len())?..)?.copy_from_slice(digits);
    Some(out)
}

/// Whether the signature bytes `signature` (`mpint r`, `mpint s`) of the
/// point `point` (SEC 1, uncompressed) sign `data`.
pub(super) fn verify(point: &[u8], signature: &[u8], data: &[u8]) -> bool {
    let mut r = Reader(signature);
    let (Ok(first), Ok(second)) = (r.bytes(), r.bytes()) else { return false };
    let (Some(first), Some(second)) = (scalar(first), scalar(second)) else { return false };
    if !r.0.is_empty() {
        return false;
    }
    let Ok(key) = VerifyingKey::from_sec1_bytes(point) else { return false };
    let Ok(signature) = Signature::from_slice(&[first, second].concat()) else { return false };
    key.verify_prehash(&Sha256::digest(data), &signature).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_mpint_has_no_zero_first_and_a_zero_before_a_high_bit() {
        assert_eq!(mpint(&[0, 0, 0x12]), [0x12]);
        assert_eq!(mpint(&[0, 0x80, 1]), [0, 0x80, 1]);
        assert_eq!(mpint(&[0, 0]), Vec::<u8>::new());
        assert_eq!(scalar(&[0, 0x80, 1]).unwrap()[29..], [0, 0x80, 1]);
        assert_eq!(scalar(&[1; 33]), None);
    }

    #[test]
    fn a_signature_verifies_and_a_changed_byte_does_not() {
        let issuer = EcdsaP256::from_scalar(&[0x33; 32]).unwrap();
        let blob = issuer.sign(b"data").unwrap();
        let mut r = Reader(&blob);
        assert_eq!(r.bytes().unwrap(), NAME.as_bytes());
        let signature = r.bytes().unwrap();
        let point = issuer.0.verifying_key().to_sec1_point(false);
        assert!(verify(point.as_bytes(), signature, b"data"));
        assert!(!verify(point.as_bytes(), signature, b"other"));
        assert_eq!(issuer.sign(b"data").unwrap(), blob, "RFC 6979: the same bytes");
    }
}
