//! The key that signs a certificate, of any type that OpenSSH takes for a
//! CA: Ed25519, ECDSA of NIST P-256, P-384 or P-521, and RSA with SHA-256
//! or SHA-512. An [`Issuer`] gives the SSH blob of its public key and the
//! SSH blob of a signature; the crate holds no private RSA code, so an RSA
//! CA (or a CA in an agent) signs through [`Detached`], a closure of the
//! caller. [`EcdsaP256`] (feature `grant-ecdsa`) signs in pure Rust.
//!
//! The check of a signature ([`verify`]): Ed25519 always, ECDSA P-256 with
//! the feature `grant-ecdsa`, RSA with the feature `grant-rsa` (a public
//! key alone: the private-key timing issue of the `rsa` crate,
//! RUSTSEC-2023-0071, does not apply).

use pod_identity::Identity;

use super::cert::{KEY_TYPE, Reader, key_blob, put};

/// Each type of a key of a CA, and the names of the signatures that it
/// gives. `ssh-rsa` (SHA-1) is not one: OpenSSH refuses it for a CA.
const TYPES: [(&str, &[&str]); 5] = [
    (KEY_TYPE, &[KEY_TYPE]),
    ("ecdsa-sha2-nistp256", &["ecdsa-sha2-nistp256"]),
    ("ecdsa-sha2-nistp384", &["ecdsa-sha2-nistp384"]),
    ("ecdsa-sha2-nistp521", &["ecdsa-sha2-nistp521"]),
    ("ssh-rsa", &["rsa-sha2-256", "rsa-sha2-512"]),
];

/// The key that signs a certificate.
pub trait Issuer {
    /// The SSH blob of the public key: its type, then its fields
    /// (RFC 4253, 5656, 8709).
    fn key_blob(&self) -> Vec<u8>;
    /// The SSH blob of the signature of `data`: the name of the signature,
    /// then its bytes (RFC 5656, 8332, 8709).
    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, String>;
}

/// An Ed25519 issuer: the bytes of [`super::Mint::sign_with`].
impl Issuer for Identity {
    fn key_blob(&self) -> Vec<u8> {
        key_blob(&self.public())
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(83);
        put(&mut out, KEY_TYPE.as_bytes());
        put(&mut out, &Identity::sign(self, data));
        Ok(out)
    }
}

/// An issuer of the caller: the SSH blob of its public key, and a closure
/// that gives the SSH blob of a signature (a key in memory, an RSA signer,
/// an agent).
pub struct Detached<F> {
    key: Vec<u8>,
    sign: F,
}

impl<F: Fn(&[u8]) -> Result<Vec<u8>, String>> Detached<F> {
    /// The issuer of the key blob `key` that signs by `sign`.
    pub fn new(key: Vec<u8>, sign: F) -> Detached<F> {
        Detached { key, sign }
    }
}

impl<F: Fn(&[u8]) -> Result<Vec<u8>, String>> Issuer for Detached<F> {
    fn key_blob(&self) -> Vec<u8> {
        self.key.clone()
    }

    fn sign(&self, data: &[u8]) -> Result<Vec<u8>, String> {
        (self.sign)(data)
    }
}

/// The type of the key blob `key`, when it is the key of a CA that OpenSSH
/// takes; the error names the type.
pub(super) fn key_type(key: &[u8]) -> Result<&'static str, String> {
    let name = Reader(key).bytes()?;
    TYPES.iter().map(|(t, _)| *t).find(|t| t.as_bytes() == name).ok_or_else(|| {
        format!("its issuer's key is of the type {:?}, which is not the key of a CA", String::from_utf8_lossy(name))
    })
}

/// The name of the signature blob `signature`, when the key type `key`
/// gives it, and its bytes after the name.
pub(super) fn signature_type<'s>(key: &str, signature: &'s [u8]) -> Result<(&'static str, &'s [u8]), String> {
    let mut r = Reader(signature);
    let name = r.bytes()?;
    let bytes = r.bytes()?;
    if !r.0.is_empty() {
        return Err("bytes after its signature".into());
    }
    let names = TYPES.iter().find(|(t, _)| *t == key).map_or(&[][..], |(_, names)| *names);
    match names.iter().find(|n| n.as_bytes() == name) {
        Some(name) => Ok((name, bytes)),
        None => Err(format!(
            "a signature {:?} of a key {key}: the key gives {}",
            String::from_utf8_lossy(name),
            names.join(" or ")
        )),
    }
}

/// Whether `signature` (its name and its bytes, as [`signature_type`]
/// gives them) of the key blob `key` signs `data`. Err: the crate checks no
/// signature of this name (`ecdsa-sha2-nistp384`, `ecdsa-sha2-nistp521`,
/// or a type of a feature that is off).
pub(super) fn verify(key: &[u8], name: &str, signature: &[u8], data: &[u8]) -> Result<bool, String> {
    let mut r = Reader(key);
    let _type = r.bytes()?;
    match name {
        KEY_TYPE => {
            let (Ok(key), Ok(signature)) = (<[u8; 32]>::try_from(r.bytes()?), <[u8; 64]>::try_from(signature)) else {
                return Ok(false);
            };
            Ok(pod_identity::PublicKey(key).verifies(data, &signature))
        }
        #[cfg(feature = "grant-ecdsa")]
        "ecdsa-sha2-nistp256" => {
            if r.bytes()? != b"nistp256" {
                return Ok(false);
            }
            Ok(super::ecdsa::verify(r.bytes()?, signature, data))
        }
        #[cfg(feature = "grant-rsa")]
        "rsa-sha2-256" | "rsa-sha2-512" => {
            let (e, n) = (r.bytes()?, r.bytes()?);
            Ok(super::rsa::verify(e, n, name == "rsa-sha2-512", signature, data))
        }
        other => Err(format!("the crate does not check a signature {other}")),
    }
}

#[cfg(feature = "grant-ecdsa")]
pub use super::ecdsa::EcdsaP256;

#[cfg(test)]
mod tests {
    use super::*;

    /// A signature that the type of the key does not give is refused, and
    /// so is a key type that is no key of a CA.
    #[test]
    fn a_signature_of_another_type_than_the_key_s_is_refused() {
        let blob = |name: &str, bytes: &[u8]| {
            let mut out = Vec::new();
            put(&mut out, name.as_bytes());
            put(&mut out, bytes);
            out
        };
        assert_eq!(signature_type("ssh-rsa", &blob("rsa-sha2-512", b"s")).unwrap().0, "rsa-sha2-512");
        let why = signature_type("ssh-rsa", &blob("ssh-rsa", b"s")).unwrap_err();
        assert!(why.contains("rsa-sha2-256 or rsa-sha2-512"), "{why}");
        assert!(signature_type(KEY_TYPE, &blob("ecdsa-sha2-nistp256", b"s")).is_err());
        assert!(key_type(&blob("ssh-dss", b"")).unwrap_err().contains("ssh-dss"));
        assert_eq!(key_type(&blob("ssh-rsa", b"")).unwrap(), "ssh-rsa");
    }
}
