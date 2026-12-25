//! What a relay keeps of one owner: the list, or the floor of its serial
//! alone; the decision on a put; and the file of a record (section 4 of
//! `docs/relay-nets.md`).

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::super::pairs::hex;
use super::index::{Fault, Index, Listed};
use super::{
    AHEAD_S, Code, ENDED_S, Key, LATE_MS, LIFE_S, LIST_MOST, OwnerId, REQUEST_MOST, Refusal, UNUSED_MS, lower_hex,
    sshsig,
};

/// The most bytes of the file of a record: a request, and the values beside.
pub const FILE_MOST: u64 = REQUEST_MOST as u64 + 4096;

/// A list as its owner gives it: the index, its signature (the base64 of the
/// SSHSIG blob), and the body, which a deletion does not have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Put {
    pub index: String,
    pub signature: String,
    pub body: Option<Vec<u8>>,
}

impl Put {
    /// The put of a request's body.
    pub fn read(sent: &[u8]) -> Result<Put, Refusal> {
        let bad = |what: &str| Refusal::new(Code::BadRequest, what.to_string());
        let value: Value = serde_json::from_slice(sent).map_err(|_| bad("the request is not JSON"))?;
        let text = |name: &str| value.get(name).and_then(Value::as_str);
        let (Some(index), Some(signature)) = (text("index"), text("signature")) else {
            return Err(bad("the request has no text \"index\" and \"signature\""));
        };
        let body = match value.get("body") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(STANDARD.decode(text).map_err(|_| bad("the body is not base64"))?),
            Some(_) => return Err(bad("the body is not base64")),
        };
        Ok(Put { index: index.to_string(), signature: signature.to_string(), body })
    }

    /// The fields of a request, and of an answer that gives the list.
    pub fn json(&self) -> Value {
        let mut out = json!({ "index": self.index, "signature": self.signature });
        if let Some(body) = &self.body {
            out["body"] = json!(STANDARD.encode(body));
        }
        out
    }
}

/// A put whose bytes are the owner's: each check that needs no record and no
/// clock passed.
#[derive(Debug, Clone)]
pub struct Checked {
    put: Put,
    index: Index,
    digest: [u8; 32],
}

impl Checked {
    /// Check `put` for the path of `owner`: the size, the form, the type of
    /// the key, the owner, the signature, then the body. A client checks the
    /// list that a relay gives it with the same function.
    pub fn of(put: Put, owner: &OwnerId) -> Result<Checked, Refusal> {
        let size = put.index.len().saturating_add(put.body.as_ref().map_or(0, Vec::len));
        if size > LIST_MOST {
            return Err(Refusal::new(Code::TooLarge, format!("the list has {size} bytes, more than {LIST_MOST}")));
        }
        let index = Index::parse(&put.index).map_err(|fault| match fault {
            Fault::Form(why) => Refusal::new(Code::BadIndex, why),
            Fault::KeyType(kind) => {
                let words = format!("the relay verifies an owner's key of the type ssh-ed25519 alone, not {kind}");
                Refusal::new(Code::KeyType, words)
            }
        })?;
        if index.owner_id() != *owner {
            return Err(Refusal::new(Code::BadRequest, "the owner of the index is not the OWNER of the path"));
        }
        if !sshsig::verify(&put.signature, &index.owner, sshsig::NAMESPACE, put.index.as_bytes()) {
            let words = "the signature is not the owner's for this index in the namespace podssh-net-index";
            return Err(Refusal::new(Code::BadSignature, words));
        }
        let fits = match (&index.list, &put.body) {
            (None, None) => true,
            (Some(list), Some(body)) => {
                list.size == body.len() as u64 && list.body == <[u8; 32]>::from(Sha256::digest(body))
            }
            _ => false,
        };
        if !fits {
            return Err(Refusal::new(Code::BadBody, "the body is not the one whose size and SHA-256 the index has"));
        }
        let digest = Sha256::digest(put.index.as_bytes()).into();
        Ok(Checked { put, index, digest })
    }

    pub fn index(&self) -> &Index {
        &self.index
    }

    pub fn put(&self) -> &Put {
        &self.put
    }
}

/// A list that the relay holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// The owner's Ed25519 key, which the operator may let in no more.
    pub owner: Key,
    pub put: Put,
    pub listed: Listed,
}

/// The record of one owner: with no list, the floor of its serial.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Record {
    pub serial: u64,
    pub issued: u64,
    /// The SHA-256 of the index.
    pub digest: [u8; 32],
    /// The owner deleted the list.
    pub deleted: bool,
    /// When the relay took the index, in ms.
    pub taken_ms: u64,
    /// The last use of the list that the file knows, in ms; for a floor, when
    /// its list went.
    pub used_ms: u64,
    pub list: Option<Held>,
}

/// What a put changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decided {
    /// The relay holds this index: nothing changes.
    Same,
    Taken(Box<Record>),
}

/// The decision on `checked` against the record `held` at `now_ms`.
pub fn decide(held: Option<&Record>, checked: Checked, now_ms: u64) -> Result<Decided, Refusal> {
    let Checked { put, index, digest } = checked;
    if let Some(held) = held {
        let known = Some((held.serial, held.deleted));
        if index.serial < held.serial {
            let words = format!("the relay knows the serial {}, which is higher", held.serial);
            return Err(Refusal { known, ..Refusal::new(Code::OldSerial, words) });
        }
        if index.serial == held.serial {
            if digest != held.digest {
                let words = format!("the relay knows another index with the serial {}", held.serial);
                return Err(Refusal { known, ..Refusal::new(Code::SerialConflict, words) });
            }
            if held.deleted || held.list.is_some() {
                return Ok(Decided::Same);
            }
        }
    }
    let now = now_ms / 1000;
    let by_time = |code, words: &str| Refusal { now_ms: Some(now_ms), ..Refusal::new(code, words) };
    // A deletion ends too, when the floor that it makes would be forgotten.
    let ends = index.list.as_ref().map_or(index.issued.saturating_add(LIFE_S), |list| list.expires);
    if ends <= now {
        return Err(by_time(Code::PutEnded, "the index ended by the clock of the relay"));
    }
    if index.issued > now.saturating_add(AHEAD_S) {
        return Err(by_time(Code::Clock, "the index was signed later than now by the clock of the relay"));
    }
    if held.is_some_and(|held| index.issued < held.issued) {
        return Err(by_time(Code::Clock, "the index was signed before the one of the last serial"));
    }
    let deleted = index.list.is_none();
    let (serial, issued) = (index.serial, index.issued);
    let owner = index.owner;
    let list = index.list.map(|listed| Held { owner, put, listed });
    Ok(Decided::Taken(Box::new(Record { serial, issued, digest, deleted, taken_ms: now_ms, used_ms: now_ms, list })))
}

/// What the time does to a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Due {
    Nothing,
    /// The list goes, the floor stays.
    Drop,
    /// The floor goes: each older index has ended.
    Forget,
}

/// The file of a record. The list is checked again when it is read.
#[derive(Serialize, Deserialize)]
struct File {
    version: u64,
    owner: String,
    serial: u64,
    issued: u64,
    digest: String,
    deleted: bool,
    taken: u64,
    used: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    list: Option<Value>,
}

impl Record {
    /// Whether `key` is in the list; none is in a floor.
    pub fn names(&self, key: &Key) -> bool {
        self.list.as_ref().is_some_and(|list| list.listed.members.contains(key))
    }

    /// Whether the list has ended at `now_ms`; a floor has.
    pub fn ended(&self, now_ms: u64) -> bool {
        self.list.as_ref().is_none_or(|list| list.listed.expires <= now_ms / 1000)
    }

    /// The record with no list, which went at `now_ms`.
    pub fn floor(&self, now_ms: u64) -> Record {
        Record { list: None, used_ms: now_ms, ..self.clone() }
    }

    /// The floor of an owner whose record cannot be read, and was written at
    /// `written_ms`. The relay took no index that was issued more than
    /// [`AHEAD_S`] after that, so each one issued before is refused: the
    /// serial is not known, and none that is older comes back.
    pub fn unknown(written_ms: u64) -> Record {
        let issued = (written_ms / 1000).saturating_add(AHEAD_S).saturating_add(1);
        let (serial, digest, deleted) = (0, [0; 32], false);
        Record { serial, issued, digest, deleted, taken_ms: written_ms, used_ms: written_ms, list: None }
    }

    /// Whether the relay does not know the serial of the owner
    /// ([`Record::unknown`]): the first serial of an index is 1.
    pub fn is_unknown(&self) -> bool {
        self.serial == 0
    }

    /// Whether the owner has a place among the lists at `now_ms`: while the
    /// list is held, and [`UNUSED_MS`] after it went, so that it can come
    /// back to a full relay.
    pub fn has_place(&self, now_ms: u64) -> bool {
        self.list.is_some() || now_ms < self.used_ms.saturating_add(UNUSED_MS)
    }

    /// What is due at `now_ms` for a record used last at `used_ms`.
    pub fn due(&self, used_ms: u64, now_ms: u64) -> Due {
        let now = now_ms / 1000;
        match &self.list {
            Some(list) if now >= list.listed.expires.saturating_add(ENDED_S) => Due::Drop,
            Some(_) if now_ms >= used_ms.saturating_add(UNUSED_MS) => Due::Drop,
            Some(_) => Due::Nothing,
            None if now > self.issued.saturating_add(LIFE_S + AHEAD_S + LATE_MS / 1000) => Due::Forget,
            None => Due::Nothing,
        }
    }

    /// The bytes of the record's file.
    pub fn to_file(&self, owner: &OwnerId) -> Vec<u8> {
        let file = File {
            version: 1,
            owner: owner.hex(),
            serial: self.serial,
            issued: self.issued,
            digest: hex(&self.digest),
            deleted: self.deleted,
            taken: self.taken_ms,
            used: self.used_ms,
            list: self.list.as_ref().map(|list| list.put.json()),
        };
        serde_json::to_vec(&file).unwrap_or_default()
    }

    /// The owner and the record of `bytes`, each value checked as a put is.
    pub fn from_file(bytes: &[u8]) -> Result<(OwnerId, Record), String> {
        let file: File = serde_json::from_slice(bytes).map_err(|e| format!("not the record of a net: {e}"))?;
        let owner = OwnerId::parse(&file.owner).filter(|_| file.version == 1);
        let owner = owner.ok_or("not the record of a net of version 1")?;
        let digest = lower_hex(&file.digest).ok_or("the digest is not 64 hexadecimal digits")?;
        let list = match &file.list {
            None => None,
            Some(list) => {
                let read = Put::read(&serde_json::to_vec(list).map_err(|e| e.to_string())?);
                let checked = read.and_then(|put| Checked::of(put, &owner)).map_err(|why| why.words)?;
                if (checked.index.serial, checked.index.issued, checked.digest) != (file.serial, file.issued, digest) {
                    return Err("the serial is not the one of the list".into());
                }
                let owner = checked.index.owner;
                checked.index.list.map(|listed| Held { owner, put: checked.put, listed })
            }
        };
        if list.is_some() && file.deleted {
            return Err("a deletion with a list".into());
        }
        if file.serial > file.issued {
            return Err("a serial higher than the time of its issue".into());
        }
        let (serial, issued, deleted) = (file.serial, file.issued, file.deleted);
        Ok((owner, Record { serial, issued, digest, deleted, taken_ms: file.taken, used_ms: file.used, list }))
    }
}
