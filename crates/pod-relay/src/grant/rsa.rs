//! The check of an RSA signature of a CA (`rsa-sha2-256`, `rsa-sha2-512`,
//! RFC 8332): PKCS #1 v1.5 with a public key of 2048 to 4096 bits, by the
//! `rsa` crate. No private RSA code is here: an RSA CA signs through
//! [`super::Detached`].

use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::traits::PublicKeyParts;
use rsa::{Pkcs1v15Sign, PublicKey};
use sha2::{Digest, Sha256, Sha512};

/// The smallest key that is checked, as `pod-tls` takes one.
const MIN_BITS: u32 = 2048;

/// Whether `signature` of the key of the exponent `e` and the modulus `n`
/// (each an SSH `mpint`) signs `data`, with SHA-512 or SHA-256.
pub(super) fn verify(e: &[u8], n: &[u8], sha512: bool, signature: &[u8], data: &[u8]) -> bool {
    let Ok(key) = PublicKey::from_pkcs1_der(&der(n, e)) else { return false };
    if key.n().bit_width() < MIN_BITS {
        return false;
    }
    let result = if sha512 {
        key.verify(Pkcs1v15Sign::new::<Sha512>(), &Sha512::digest(data), signature)
    } else {
        key.verify(Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(data), signature)
    };
    result.is_ok()
}

/// The `RSAPublicKey` of PKCS #1 in DER: a SEQUENCE of the INTEGERs `n`
/// and `e`. An SSH `mpint` is the content of a DER INTEGER already.
fn der(n: &[u8], e: &[u8]) -> Vec<u8> {
    let body = [tlv(0x02, n), tlv(0x02, e)].concat();
    tlv(0x30, &body)
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = vec![tag];
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let skip = bytes.iter().take_while(|b| **b == 0).count();
        out.push(0x80 | (bytes.len() - skip) as u8);
        out.extend_from_slice(&bytes[skip..]);
    }
    out.extend_from_slice(content);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_of_der_takes_its_fewest_bytes() {
        assert_eq!(tlv(0x02, &[1]), [0x02, 1, 1]);
        assert_eq!(tlv(0x04, &[0; 0x80])[..3], [0x04, 0x81, 0x80]);
        assert_eq!(tlv(0x04, &[0; 0x101])[..4], [0x04, 0x82, 0x01, 0x01]);
    }

    #[test]
    fn a_key_too_small_or_no_key_checks_nothing() {
        assert!(!verify(&[1, 0, 1], &[0x7f; 64], true, &[0; 64], b"data"), "512 bits");
        assert!(!verify(&[], &[], false, &[], b"data"));
    }
}
