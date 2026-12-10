//! The owner's signature of the net's document (podssh T-429): OpenSSH's
//! SSHSIG over the document's bytes, in the namespace `podssh-net`, so that
//! `ssh-keygen -Y verify` checks a document as this reader does. The signed
//! form is the document's bytes, then the armoured signature, in one file.
//! The owner's key is any key of OpenSSH that ssh-key reads (Ed25519, ECDSA,
//! RSA); a signature made with a certificate is refused with its own cause.

use base64::Engine;
use ssh_key::{HashAlg, PublicKey, SshSig};

use super::{Doc, PROGRAM, Program};

/// The namespace of the signature: a signature of the net is no signature
/// of git's, nor of a file's.
pub const NAMESPACE: &str = "podssh-net";
/// Where the armoured signature starts, on a line of its own.
const ARMOUR: &[u8] = b"-----BEGIN SSH SIGNATURE-----";

/// A document with its owner's signature, both checked.
#[derive(Debug, Clone)]
pub struct Signed {
    pub doc: Doc,
    /// The document's bytes, as signed.
    pub bytes: Vec<u8>,
    /// The armoured signature.
    pub signature: String,
}

impl Signed {
    /// The signed form: the document, then its signature.
    pub fn to_bytes(&self) -> Vec<u8> {
        [&self.bytes[..], self.signature.as_bytes()].concat()
    }
}

/// The owner key's fingerprint, as `ssh-keygen -l` shows it; empty for a
/// key that cannot be read.
pub fn owner_fingerprint(owner: &str) -> String {
    PublicKey::from_openssh(owner).map(|key| key.fingerprint(HashAlg::Sha256).to_string()).unwrap_or_default()
}

/// The two parts of the signed form: the document's bytes and the armour.
pub fn split(signed: &[u8]) -> Result<(&[u8], &[u8]), String> {
    let at = (0..signed.len())
        .find(|&i| signed[i..].starts_with(ARMOUR) && (i == 0 || signed[i - 1] == b'\n'))
        .ok_or("no signature after the document: a net's document is signed by its owner")?;
    Ok(signed.split_at(at))
}

/// Check `bytes` and its armoured `signature`: a signature in the namespace
/// of the net, made by the key that the document names as its owner, over
/// these bytes. A document that another key signed is refused, whatever
/// its owner field says.
pub fn verify(bytes: &[u8], signature: &[u8]) -> Result<Signed, String> {
    verify_as(bytes, signature, PROGRAM)
}

/// [`verify`], with the refusals of the document in the words of
/// `program`.
pub fn verify_as(bytes: &[u8], signature: &[u8], program: Program) -> Result<Signed, String> {
    let doc = Doc::parse_as(bytes, program)?;
    check_owner(bytes, signature, &doc.owner, NAMESPACE, "the document")?;
    let signature = String::from_utf8(signature.to_vec()).map_err(|_| "the signature is not text".to_string())?;
    Ok(Signed { doc, bytes: bytes.to_vec(), signature })
}

/// The signed form, checked.
pub fn verify_signed(signed: &[u8]) -> Result<Signed, String> {
    verify_signed_as(signed, PROGRAM)
}

/// [`verify_signed`], with the refusals of the document in the words of
/// `program`.
pub fn verify_signed_as(signed: &[u8], program: Program) -> Result<Signed, String> {
    let (bytes, signature) = split(signed)?;
    verify_as(bytes, signature, program)
}

/// Whether the armoured `signature` is a signature in `namespace` over
/// `bytes`, made by the plain key `owner` (an OpenSSH line); `what` names
/// the signed thing in the words. A signature made with a certificate is
/// refused with its own cause; the words of another fault are `ssh-keygen`'s.
pub fn check_owner(bytes: &[u8], signature: &[u8], owner: &str, namespace: &str, what: &str) -> Result<(), String> {
    if signer_type(signature).is_some_and(|kind| kind.ends_with(CERT_SUFFIX)) {
        return Err(format!("{what} is signed with a certificate; a net's owner signs with a plain key"));
    }
    let read = SshSig::from_pem(signature).map_err(|e| format!("Couldn't parse signature: {e}"))?;
    let owner = PublicKey::from_openssh(owner).map_err(|e| format!("the owner's key: {e}"))?;
    if read.public_key() != owner.key_data() {
        let by = PublicKey::new(read.public_key().clone(), "");
        return Err(format!(
            "{what} is signed by {}, not by its owner {}",
            by.fingerprint(HashAlg::Sha256),
            owner.fingerprint(HashAlg::Sha256)
        ));
    }
    if read.namespace() != namespace {
        return Err("Couldn't verify signature: namespace does not match".into());
    }
    owner.verify(namespace, bytes, &read).map_err(|_| "Signature verification failed: incorrect signature".to_string())
}

/// The end of the type of each certificate of OpenSSH.
const CERT_SUFFIX: &str = "-cert-v01@openssh.com";
/// The magic of an SSHSIG blob, then its version.
const MAGIC: &[u8] = b"SSHSIG\0\0\0\x01";

/// The type of the key in the armoured `signature` (`ssh-ed25519`, or a
/// certificate's `ssh-ed25519-cert-v01@openssh.com`); none when the armour
/// is not one that this reads. ssh-key reads a certificate's blob as no
/// key, so the type is read here, before it.
fn signer_type(signature: &[u8]) -> Option<String> {
    let text = std::str::from_utf8(signature).ok()?;
    let body: String = text.lines().filter(|line| !line.starts_with("-----")).map(str::trim).collect();
    let blob = base64::engine::general_purpose::STANDARD.decode(body).ok()?;
    let rest = blob.strip_prefix(MAGIC)?;
    // The key's blob, then in it the key's type, each with its length.
    let key = rest.get(4..)?;
    let len = usize::try_from(u32::from_be_bytes(key.get(..4)?.try_into().ok()?)).ok()?;
    String::from_utf8(key.get(4..4usize.checked_add(len)?)?.to_vec()).ok()
}
