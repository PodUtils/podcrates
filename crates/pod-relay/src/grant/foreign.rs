//! A certificate of an Ed25519 key that a CA of any type signs: Ed25519,
//! ECDSA or RSA ([`Issuer`]). A stock sshd takes one when its
//! `TrustedUserCAKeys` names that CA. [`Mint::sign_by`] writes one in the
//! order and the form of `ssh-keygen -s`; [`Mint::unsigned`] gives what the
//! CA signs, for a signer that answers later (an agent); [`ForeignCert`]
//! reads one. A grant stays a [`super::Cert`]: its issuer is Ed25519.

use super::cert::{Fields, Mint, Options, Reader, blob_of_line, line_of_blob, put};
use super::issuer::{key_type, signature_type, verify};
use super::{Extension, Issuer};
use pod_identity::PublicKey;

/// A certificate of an Ed25519 key, read: each field, the SSH blob of the
/// key of its CA, and the signature of the CA.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForeignCert {
    pub nonce: Vec<u8>,
    /// The key that the certificate is for.
    pub key: PublicKey,
    pub serial: u64,
    /// [`super::USER`] or [`super::HOST`].
    pub kind: u32,
    pub key_id: String,
    pub principals: Vec<String>,
    pub valid_after: u64,
    pub valid_before: u64,
    pub critical: Options,
    pub extensions: Options,
    /// The SSH blob of the key of the CA.
    pub issuer: Vec<u8>,
    /// The type of the key of the CA: `ssh-ed25519`, `ecdsa-sha2-nistp256`,
    /// `ecdsa-sha2-nistp384`, `ecdsa-sha2-nistp521` or `ssh-rsa`.
    pub issuer_type: &'static str,
    /// The name of the signature: the type of an Ed25519 or ECDSA key, or
    /// `rsa-sha2-256` or `rsa-sha2-512`.
    pub signature_type: &'static str,
    /// The SSH blob of the signature.
    signature: Vec<u8>,
    /// Each field before the signature: what the CA signed.
    signed: Vec<u8>,
}

impl ForeignCert {
    /// The certificate in `text`: its first line that is no comment, `TYPE
    /// BASE64 [COMMENT]`, as `ssh-keygen -s` writes `KEY-cert.pub`.
    pub fn from_text(text: &str) -> Result<ForeignCert, String> {
        ForeignCert::from_blob(&blob_of_line(text)?)
    }

    /// The certificate in its wire form: each field checked for its shape,
    /// a key of a CA, a signature that its type gives, and nothing after the
    /// signature. [`ForeignCert::signed_by_issuer`] checks the signature.
    pub fn from_blob(blob: &[u8]) -> Result<ForeignCert, String> {
        let mut r = Reader(blob);
        let f = Fields::read(&mut r)?;
        let issuer = r.bytes()?.to_vec();
        let issuer_type = key_type(&issuer)?;
        let signed = blob[..blob.len() - r.0.len()].to_vec();
        let signature = r.bytes()?.to_vec();
        if !r.0.is_empty() {
            return Err("bytes after its signature".into());
        }
        let (signature_type, _) = signature_type(issuer_type, &signature)?;
        Ok(ForeignCert {
            nonce: f.nonce,
            key: f.key,
            serial: f.serial,
            kind: f.kind,
            key_id: f.key_id,
            principals: f.principals,
            valid_after: f.valid_after,
            valid_before: f.valid_before,
            critical: f.critical,
            extensions: f.extensions,
            issuer,
            issuer_type,
            signature_type,
            signature,
            signed,
        })
    }

    /// Whether the key of the CA signed each field. Err: the crate checks
    /// no signature of this type (ECDSA P-384 and P-521; ECDSA P-256 with
    /// no feature `grant-ecdsa`; RSA with no feature `grant-rsa`).
    pub fn signed_by_issuer(&self) -> Result<bool, String> {
        let (name, bytes) = signature_type(self.issuer_type, &self.signature)?;
        verify(&self.issuer, name, bytes, &self.signed)
    }

    /// The wire form.
    pub fn blob(&self) -> Vec<u8> {
        let mut out = self.signed.clone();
        put(&mut out, &self.signature);
        out
    }

    /// The line of `KEY-cert.pub`, with `comment` after it when one is given.
    pub fn to_line(&self, comment: &str) -> String {
        line_of_blob(&self.blob(), comment)
    }
}

/// A certificate before its signature: what the CA signs ([`ToSign::data`]),
/// and the end of it with the signature ([`ToSign::finish`]).
#[derive(Debug, Clone)]
pub struct ToSign {
    signed: Vec<u8>,
}

impl ToSign {
    /// The bytes that the CA signs.
    pub fn data(&self) -> &[u8] {
        &self.signed
    }

    /// The certificate with `signature`, the SSH blob of the signature of
    /// [`ToSign::data`]. A signature of a name that the key of the CA does
    /// not give is refused.
    pub fn finish(self, signature: &[u8]) -> Result<ForeignCert, String> {
        let mut blob = self.signed;
        put(&mut blob, signature);
        ForeignCert::from_blob(&blob)
    }
}

impl Mint<'_> {
    /// The user certificate of these fields and `extensions` before its
    /// signature, with `issuer` (the SSH blob of the key of the CA) as the
    /// key that signs. The checks of [`Mint::sign_with`] apply, and a key
    /// that is not of a CA is refused.
    pub fn unsigned(&self, issuer: &[u8], extensions: &[Extension]) -> Result<ToSign, String> {
        self.check(extensions)?;
        key_type(issuer)?;
        let (signed, _, _) = self.body(issuer, extensions);
        Ok(ToSign { signed })
    }

    /// The user certificate of these fields and `extensions`, signed by
    /// `issuer`, of any type of [`Issuer`]. With an Ed25519 [`pod_identity::Identity`]
    /// it has the bytes of [`Mint::sign_with`].
    pub fn sign_by(&self, issuer: &dyn Issuer, extensions: &[Extension]) -> Result<ForeignCert, String> {
        let unsigned = self.unsigned(&issuer.key_blob(), extensions)?;
        let signature = issuer.sign(unsigned.data())?;
        unsigned.finish(&signature)
    }
}
