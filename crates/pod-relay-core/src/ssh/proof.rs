//! The proof of an Ed25519 key (feature `proof`): the bytes that a key
//! signs, the body that carries the signature, and its check. The mint for
//! keys (`super::keys`), the leg of a member and the nets (`super::nets`)
//! take the same proof. It uses no crate that reads the system, so that a
//! Worker links it.
//!
//! A request with no proof gets `401` and a challenge that this relay made
//! ([`Once::challenge`]). The request that comes back names its key, the
//! challenge and the key's signature of [`message`]. The message names the
//! relay and the path, so that no proof serves another request or another
//! relay: the relay takes a message with a name of its own alone
//! ([`Names`]). Without that, a hostile relay asks this one for a challenge
//! under the hostile name, and hands the member's signature on.

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD};
use ed25519_dalek::{Signature, VerifyingKey};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::once::Once;

/// How long a challenge may be answered.
pub const CHALLENGE_MS: u64 = 60_000;

/// The first bytes of each signed message: its purpose and its version, so
/// that no signature of the key serves another proof. The client
/// (`pod_relay::keyed`) signs with this one.
pub const LABEL: &[u8] = b"podssh relay key, version 1\0";

/// The words of the `401` that say what to sign.
pub const SIGN: &str = "podssh relay key, version 1";

/// The type of an Ed25519 key in OpenSSH's encoding.
pub const ED25519: &str = "ssh-ed25519";

/// What a key signs: the label, the relay's name as the request's `Host`
/// sends it, the path, and the relay's challenge, apart by a zero byte.
pub fn message(host: &str, path: &str, challenge: &str) -> Vec<u8> {
    [LABEL, host.as_bytes(), b"\0", path.as_bytes(), b"\0", challenge.as_bytes()].concat()
}

/// The SSH encoding of an Ed25519 public key: its type and its 32 bytes,
/// each with its length.
pub fn ssh_blob(key: &[u8; 32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(51);
    put_string(&mut out, ED25519.as_bytes());
    put_string(&mut out, key);
    out
}

/// Append an SSH `string`: `bytes` with their length in 4 bytes.
pub(super) fn put_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_be_bytes());
    out.extend_from_slice(bytes);
}

/// The SHA256 fingerprint of a key, as OpenSSH shows it.
pub fn fingerprint(key: &[u8; 32]) -> String {
    format!("SHA256:{}", STANDARD_NO_PAD.encode(Sha256::digest(ssh_blob(key))))
}

/// Whether `signature` is `key`'s of `message`, by the strict rules of
/// Ed25519 that refuse a weak key and a malleable signature.
pub fn verifies(key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let Ok(key) = VerifyingKey::from_bytes(key) else { return false };
    key.verify_strict(message, &Signature::from_bytes(signature)).is_ok()
}

/// The challenges answered, each until its end, so that none is taken twice.
#[derive(Default)]
pub struct Answered(Mutex<HashMap<String, u64>>);

impl Answered {
    /// Take `challenge`, which ends at `ends`: false when it was taken before.
    pub fn take(&self, challenge: &str, ends: u64, now_ms: u64) -> bool {
        let mut taken = self.0.lock().unwrap_or_else(|e| e.into_inner());
        taken.retain(|_, end| *end > now_ms);
        taken.insert(challenge.to_string(), ends).is_none()
    }
}

/// The names of this relay, against which a proof is read.
#[derive(Debug, Clone, Copy)]
pub enum Names<'a> {
    /// The relay's own names, with no port: the `Host` must be one, and the
    /// name of the TLS too, where it asked for one. No name takes no proof.
    Own(&'a [String]),
    /// A relay whose caller gave no name: the `Host` must be the name of the
    /// TLS. A relay in the middle can use a proof there.
    Unknown,
}

impl Names<'_> {
    /// Whether a request of `host`, whose TLS asked for `sni`, came to this
    /// relay by a name of its own.
    pub fn take(self, host: &str, sni: Option<&str>) -> bool {
        match self {
            Names::Own(names) => {
                let own = |name: &str| names.iter().any(|own| same_name(name, own));
                own(host) && sni.is_none_or(own)
            }
            Names::Unknown => sni.is_none_or(|sni| same_name(host, sni)),
        }
    }
}

/// A request to prove: the `Host` of its head, the name that its TLS asked
/// for, the relay's own names, its path, and its body.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub host: &'a str,
    pub sni: Option<&'a str>,
    pub names: Names<'a>,
    pub path: &'a str,
    pub body: &'a [u8],
}

/// A key that signed a challenge of this relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signed {
    pub key: [u8; 32],
    pub challenge: String,
    /// The end of the challenge, for [`Answered::take`].
    pub ends: u64,
}

/// What the body of a request proves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// It holds no proof: the answer is a challenge.
    Bare,
    /// Its challenge is not this relay's, or it ended.
    Stale,
    /// A proof that fails, with why.
    Refused(String),
    Signed(Signed),
}

/// Read the proof of `asked` at `now_ms`, against the challenges of `once`;
/// `key_of` reads the form of a key. Who the key is, and whether the
/// challenge was answered before, are the caller's.
pub fn read(once: &Once, asked: &Asked<'_>, now_ms: u64, key_of: impl Fn(&str) -> Option<[u8; 32]>) -> Read {
    let value: Value = serde_json::from_slice(asked.body).unwrap_or(Value::Null);
    let field = |name: &str| value.get(name).and_then(Value::as_str);
    let (Some(key), Some(challenge), Some(signature)) = (field("key"), field("challenge"), field("signature")) else {
        return Read::Bare;
    };
    // The name in the signed bytes is the Host: a name that is not this
    // relay's came with a signature made for another one.
    if !asked.names.take(asked.host, asked.sni) {
        return Read::Refused(match asked.names {
            Names::Own(_) => "the request's Host, or the name that its TLS asked for, is no name of this relay".into(),
            Names::Unknown => "the request's Host is not the name that its TLS asked for".into(),
        });
    }
    let Some(ends) = once.check_challenge(challenge, now_ms) else { return Read::Stale };
    let Some(key) = key_of(key) else {
        return Read::Refused("the key is not an Ed25519 key in 64 hex digits".into());
    };
    let signature = STANDARD.decode(signature).ok().and_then(|s| <[u8; 64]>::try_from(s).ok());
    let Some(signature) = signature else {
        return Read::Refused("the signature is not 64 bytes in base64".into());
    };
    if !verifies(&key, &message(asked.host, asked.path, challenge), &signature) {
        return Read::Refused(format!("the signature does not verify for the key {}", fingerprint(&key)));
    }
    Read::Signed(Signed { key, challenge: challenge.to_string(), ends })
}

/// The body of the `401` that asks for a key: the challenge and its end.
pub fn ask_body(challenge: &str, ends: u64) -> String {
    json!({ "challenge": challenge, "expires": ends, "sign": SIGN }).to_string()
}

/// Whether the `Host` of a request names `sni`, with no port and in any
/// case.
pub fn same_name(host: &str, sni: &str) -> bool {
    let name = match host.strip_prefix('[') {
        Some(rest) => rest.split(']').next().unwrap_or_default(),
        None => match host.rsplit_once(':') {
            Some((name, port)) if port.bytes().all(|b| b.is_ascii_digit()) => name,
            _ => host,
        },
    };
    name.trim_end_matches('.').eq_ignore_ascii_case(sni.trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use ed25519_dalek::{Signer, SigningKey};

    use super::*;

    const HONEST: &str = "honest.test";
    const HOSTILE: &str = "hostile.test";

    /// The body of the member's proof for `challenge` at the relay `host`.
    fn proof(host: &str, challenge: &str) -> Vec<u8> {
        let member = SigningKey::from_bytes(&[1; 32]);
        let signature = member.sign(&message(host, "/v1/mint", challenge)).to_bytes();
        let key: String = member.verifying_key().to_bytes().iter().map(|b| format!("{b:02x}")).collect();
        json!({ "key": key, "challenge": challenge, "signature": STANDARD.encode(signature) }).to_string().into_bytes()
    }

    fn hex_key(text: &str) -> Option<[u8; 32]> {
        super::super::pairs::parse_digest(text)
    }

    /// A member asks the hostile relay, which asks the honest one under the
    /// hostile name, hands the challenge to the member, and sends the
    /// member's signature on: the honest relay takes no such proof, whatever
    /// the TLS asked for.
    #[test]
    fn a_relay_in_the_middle_gets_nothing_for_a_proof_made_for_it() {
        let honest = Once::new([1; 32]);
        let names = [HONEST.to_string(), "second.honest.test".to_string()];
        let (challenge, _) = honest.challenge(1_000, CHALLENGE_MS, [7; 16]);
        let body = proof(HOSTILE, &challenge);
        let read = |host: &str, sni: Option<&str>, body: &[u8], names: Names<'_>| {
            read(&honest, &Asked { host, sni, names, path: "/v1/mint", body }, 2_000, hex_key)
        };
        let own = Names::Own(&names);
        for sni in [Some(HOSTILE), Some(HONEST), None] {
            let got = read(HOSTILE, sni, &body, own);
            assert!(matches!(&got, Read::Refused(why) if why.contains("no name of this relay")), "{sni:?}: {got:?}");
        }
        assert!(matches!(read(HONEST, Some(HONEST), &body, own), Read::Refused(why) if why.contains("not verify")));
        // The member at the honest relay itself, by each name of it.
        let direct = proof("Honest.test:8443", &challenge);
        for sni in [Some(HONEST), Some("second.honest.test"), None] {
            assert!(matches!(read("Honest.test:8443", sni, &direct, own), Read::Signed(_)), "{sni:?}");
        }
        assert!(matches!(read(HONEST, Some(HOSTILE), &proof(HONEST, &challenge), own), Read::Refused(_)));
        assert!(matches!(read(HONEST, None, &proof(HONEST, &challenge), Names::Own(&[])), Read::Refused(_)));
        // With no name configured, the TLS name alone is compared.
        assert!(matches!(read(HOSTILE, Some(HOSTILE), &body, Names::Unknown), Read::Signed(_)));
        assert!(matches!(read(HOSTILE, Some(HONEST), &body, Names::Unknown), Read::Refused(_)));
    }
}
