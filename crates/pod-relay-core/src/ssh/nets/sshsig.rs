//! OpenSSH's SSHSIG of an Ed25519 key, with the hash `sha512`: the signature
//! of an index as `ssh-keygen -Y sign` makes it. The relay takes this one
//! form alone, so that a relay in another language compares bytes and checks
//! one Ed25519 signature.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use sha2::{Digest, Sha512};

use super::super::proof::{ED25519, put_string, ssh_blob, verifies};
use super::Key;

/// The namespace of the signature of an index: no signature of a net's
/// document passes for it.
pub const NAMESPACE: &str = "podssh-net-index";
const MAGIC: &[u8] = b"SSHSIG";
const HASH: &str = "sha512";
/// The most characters of a signature that are decoded: one has 248.
const TEXT_MOST: usize = 1024;

/// The bytes that the key signs for `message` in `namespace`: for a signer
/// that holds the key itself, or an agent.
pub fn to_sign(namespace: &str, message: &[u8]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    put_string(&mut out, namespace.as_bytes());
    put_string(&mut out, b"");
    put_string(&mut out, HASH.as_bytes());
    put_string(&mut out, &Sha512::digest(message));
    out
}

/// The SSHSIG blob of `signature`, which `key` made of [`to_sign`].
pub fn blob(key: &Key, namespace: &str, signature: &[u8; 64]) -> Vec<u8> {
    let mut out = MAGIC.to_vec();
    out.extend_from_slice(&1u32.to_be_bytes());
    put_string(&mut out, &ssh_blob(key));
    put_string(&mut out, namespace.as_bytes());
    put_string(&mut out, b"");
    put_string(&mut out, HASH.as_bytes());
    let mut inner = Vec::with_capacity(83);
    put_string(&mut inner, ED25519.as_bytes());
    put_string(&mut inner, signature);
    put_string(&mut out, &inner);
    out
}

/// Whether `text`, the base64 of an SSHSIG blob, is `key`'s signature of
/// `message` in `namespace`.
pub fn verify(text: &str, key: &Key, namespace: &str, message: &[u8]) -> bool {
    if text.len() > TEXT_MOST {
        return false;
    }
    let Ok(raw) = STANDARD.decode(text) else { return false };
    let signature = raw.len().checked_sub(64).and_then(|at| <[u8; 64]>::try_from(raw.get(at..)?).ok());
    let Some(signature) = signature else { return false };
    // Each byte before the signature is known, so the blob is written again.
    raw == blob(key, namespace, &signature) && verifies(key, &to_sign(namespace, message), &signature)
}

/// The base64 in one line of the armour that `ssh-keygen -Y sign` writes, as
/// a put carries it.
pub fn unarmour(armour: &str) -> Option<String> {
    let mut lines = armour.trim().lines().map(str::trim);
    let (first, last) = (lines.next()?, lines.next_back()?);
    let armoured = first == "-----BEGIN SSH SIGNATURE-----" && last == "-----END SSH SIGNATURE-----";
    let text: String = lines.collect();
    (armoured && STANDARD.decode(&text).is_ok()).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_armour_gives_its_base64_in_one_line() {
        let text = STANDARD.encode(blob(&[1; 32], NAMESPACE, &[2; 64]));
        let (a, b) = text.split_at(70);
        let armour = format!("-----BEGIN SSH SIGNATURE-----\r\n{a}\r\n{b}\r\n-----END SSH SIGNATURE-----\r\n");
        assert_eq!(unarmour(&armour).as_deref(), Some(text.as_str()));
        assert_eq!(unarmour(&text), None);
        assert_eq!(unarmour(""), None);
    }

    /// A key of small order verifies a signature of each message by the
    /// plain equation of Ed25519: it signs nothing here.
    #[test]
    fn a_key_of_small_order_signs_nothing() {
        let mut identity = [0u8; 32];
        identity[0] = 1;
        let mut signature = [0u8; 64];
        signature[0] = 1;
        let text = STANDARD.encode(blob(&identity, NAMESPACE, &signature));
        assert!(!verify(&text, &identity, NAMESPACE, b"any"));
    }
}
