//! The mint for keys (podssh T-448, T-455; feature `keys`): a mint or a pair
//! that comes as the contract sends it, `{}`, gets `401` and a challenge
//! that this relay made ([`super::once::Once::challenge`]); the request that
//! comes back with a key, the challenge and the key's signature of
//! [`message`] gets its token or its pair when the key is one of a list (the
//! format of a node's allowlist) or a member that a net lets mint, and each
//! other request `403`. A challenge lives a minute and is taken once
//! ([`Answered`]), so a signature that was seen cannot be sent again. The
//! signature is checked before whom the key is: the net's words name the
//! net and its member, for the key's holder alone.
//!
//! The list and the net are the caller's ([`Listed`], [`Members`]): it reads
//! them again for each request, from a file or from the copy of a URL's
//! list ([`Held`]).

use std::collections::HashMap;
use std::sync::Mutex;

use base64::Engine as _;
use pod_identity::PublicKey;
use pod_identity::allow::Allowlist;
use serde_json::{Value, json};

use super::once::Once;

#[cfg(feature = "net")]
pub mod net;

/// How long a challenge may be answered.
pub const CHALLENGE_MS: u64 = 60_000;

/// The first bytes of each signed message: its purpose and its version, so
/// that no signature of the key serves another proof. The client
/// (`pod_relay::keyed`) signs with this one, and sends [`proof`].
pub const LABEL: &[u8] = b"podssh relay key, version 1\0";

/// The words of the `401` that say what to sign.
pub const SIGN: &str = "podssh relay key, version 1";

/// What a key signs: the label, the relay's name as the request's `Host`
/// sends it, the path, and the relay's challenge, apart by a zero byte.
pub fn message(host: &str, path: &str, challenge: &str) -> Vec<u8> {
    [LABEL, host.as_bytes(), b"\0", path.as_bytes(), b"\0", challenge.as_bytes()].concat()
}

/// The body that proves the key `identity` for `challenge`: the key, the
/// challenge and the key's signature of [`message`], as a client sends it.
pub fn proof(identity: &pod_identity::Identity, host: &str, path: &str, challenge: &str) -> Vec<u8> {
    let signature = identity.sign(&message(host, path, challenge));
    json!({
        "key": identity.public().hex(),
        "challenge": challenge,
        "signature": base64::engine::general_purpose::STANDARD.encode(signature),
    })
    .to_string()
    .into_bytes()
}

/// A list of keys that the caller reads for each request.
pub trait Listed: Send + Sync {
    /// The list now, with no wait; `Err` with why there is none to read,
    /// which the caller keeps for its owner.
    fn read(&self) -> Result<Allowlist, String>;
}

/// The members of a net, for whom a relay mints (podssh T-455). The caller
/// reads the net's document and checks its owner's signature; it answers for
/// each key, now.
pub trait Members: Send + Sync {
    /// The member that `key` is, in words, when it may mint now; else why
    /// not, in words that name the key.
    fn mints(&self, key: &PublicKey) -> Result<String, String>;
    /// Whom it mints for, in the words of the daemon's first line; `Err`
    /// when it mints for nobody now, which stops the start.
    fn shown(&self) -> Result<String, String>;
    /// How many members it may mint for now, for each key's share of the
    /// pairs: a count too high makes each share smaller, and never lets one
    /// key take another's; 0 when it mints for nobody now.
    fn count(&self) -> usize;
}

/// Whom a keyed mint lets in: the keys of a list, the members of a net, or
/// both.
#[derive(Clone, Copy)]
pub struct Whom<'a> {
    pub list: Option<&'a dyn Listed>,
    pub net: Option<&'a dyn Members>,
}

impl<'a> Whom<'a> {
    /// The keys of `list` alone.
    pub fn list(list: &'a dyn Listed) -> Whom<'a> {
        Whom { list: Some(list), net: None }
    }

    /// How many keys it lets in now, the list's and the net's, each read
    /// again as for each request, for each key's share of the pairs; a list
    /// that cannot be read counts none.
    pub fn count(&self) -> usize {
        let listed = self.list.and_then(|list| list.read().ok()).map_or(0, |list| list.len());
        listed + self.net.map_or(0, |net| net.count())
    }

    /// Whether `key` is let in: `Ok` with the net's words for its member
    /// (none for a key of the list), `Err` with why not.
    pub fn admits(&self, key: &PublicKey) -> Result<Option<String>, String> {
        let mut refused = Vec::new();
        if let Some(list) = self.list {
            match list.read() {
                Ok(read) if read.admits(key) => return Ok(None),
                Ok(_) => refused.push(format!("the key {} is not on this relay's list", key.fingerprint())),
                // The owner's file or URL, which the client never sees named;
                // a copy of a URL's too old to read among them.
                Err(_) => refused.push("this relay cannot read its list of keys".to_string()),
            }
        }
        if let Some(net) = self.net {
            match net.mints(key) {
                Ok(member) => return Ok(Some(member)),
                Err(why) => refused.push(why),
            }
        }
        Err(refused.join(", and "))
    }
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

/// The copy of a list that a URL serves, and when it came: read until its
/// TTL and its stale window pass, then no one mints.
#[derive(Debug, Clone)]
pub struct Held {
    ttl_ms: u64,
    stale_ms: u64,
    copy: Option<(Allowlist, u64)>,
}

impl Held {
    /// No copy yet, of a list fetched each `ttl_ms` and read for `stale_ms`
    /// past it while its server fails.
    pub fn new(ttl_ms: u64, stale_ms: u64) -> Held {
        Held { ttl_ms, stale_ms, copy: None }
    }

    /// The list at `now_ms`: `Err` with why there is none to read, a copy
    /// that never came or one past its TTL and its stale window, in words
    /// that start with `shown`, the list's place.
    pub fn read(&self, shown: &str, now_ms: u64) -> Result<Allowlist, String> {
        match &self.copy {
            None => Err(format!("{shown}: no copy of the list has come")),
            Some((_, at)) if now_ms >= at.saturating_add(self.ttl_ms.saturating_add(self.stale_ms)) => {
                let age = now_ms.saturating_sub(*at) / 1000;
                Err(format!("{shown}: its copy of {age} s ago is past its TTL and its stale window"))
            }
            Some((list, _)) => Ok(list.clone()),
        }
    }

    /// Take what a fetch gave at `now_ms`: an answer is the list, whatever it
    /// holds, and a body that is no text holds no key; a failure leaves the
    /// copy to age. The new list, or why none came.
    pub fn put(&mut self, fetched: Result<Vec<u8>, String>, now_ms: u64) -> Result<Allowlist, String> {
        let list = match String::from_utf8(fetched?) {
            Ok(text) => Allowlist::parse(&text),
            Err(_) => Allowlist::default(),
        };
        self.copy = Some((list.clone(), now_ms));
        Ok(list)
    }
}

/// What a request proved.
#[derive(Debug, PartialEq, Eq)]
pub enum Proof {
    /// A key that this relay mints for, which signed its challenge; with the
    /// net's words for its member when it is one.
    Key(PublicKey, Option<String>),
    /// No proof: the answer is `401` with this challenge, and its end.
    Ask(String, u64),
    /// A proof that fails: `403`, with why.
    Refused(String),
}

/// A request to prove: the `Host` of its head, the name that its TLS asked
/// for, its path, and its body.
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    pub host: &'a str,
    pub sni: Option<&'a str>,
    pub path: &'a str,
    pub body: &'a [u8],
}

/// The challenges of this run and the ones that a key answered.
pub struct Prover<'a> {
    pub once: &'a Once,
    pub answered: &'a Answered,
}

impl Prover<'_> {
    /// Whether `asked` proves a key that `whom` lets in at `now_ms`; a
    /// request with no proof gets a challenge of `nonce`, 16 bytes that the
    /// caller drew.
    pub fn prove(&self, whom: &Whom<'_>, asked: &Asked<'_>, now_ms: u64, nonce: [u8; 16]) -> Proof {
        let value: Value = serde_json::from_slice(asked.body).unwrap_or(Value::Null);
        let field = |name: &str| value.get(name).and_then(Value::as_str);
        let (Some(key), Some(challenge), Some(signature)) = (field("key"), field("challenge"), field("signature"))
        else {
            let (challenge, ends) = self.once.challenge(now_ms, CHALLENGE_MS, nonce);
            return Proof::Ask(challenge, ends);
        };
        // A request that names another relay than the one that its TLS
        // reached was sent on by a relay in the middle, with a signature made
        // for it.
        if asked.sni.is_some_and(|sni| !same_name(asked.host, sni)) {
            return Proof::Refused("the request's Host is not the name that its TLS asked for".into());
        }
        let Some(ends) = self.once.check_challenge(challenge, now_ms) else {
            return Proof::Refused("the challenge is not this relay's, or it ended; ask again".into());
        };
        let Some(key) = PublicKey::parse(key) else {
            return Proof::Refused("the key is not an Ed25519 key in 64 hex digits".into());
        };
        let signature = base64::engine::general_purpose::STANDARD.decode(signature).ok();
        let Some(signature) = signature.and_then(|s| <[u8; 64]>::try_from(s).ok()) else {
            return Proof::Refused("the signature is not 64 bytes in base64".into());
        };
        if !key.verifies(&message(asked.host, asked.path, challenge), &signature) {
            return Proof::Refused(format!("the signature does not verify for the key {}", key.fingerprint()));
        }
        // Whom the key is, once its holder proved itself: the net's words
        // name the net and the member, which a stranger with a member's
        // public key and no signature of it must not learn.
        let member = match whom.admits(&key) {
            Ok(member) => member,
            Err(why) => return Proof::Refused(why),
        };
        if !self.answered.take(challenge, ends, now_ms) {
            return Proof::Refused("this challenge was answered before; ask again".into());
        }
        Proof::Key(key, member)
    }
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
#[path = "keys_tests.rs"]
mod tests;
