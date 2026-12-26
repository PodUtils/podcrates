//! The nets that a public relay keeps (feature `nets`, T-4529): one signed
//! list for each owner's key, which the relay takes with the owner's
//! signature and a higher serial, gives to the members of that list, and
//! draws legs by. `docs/relay-nets.md` is the contract.
//!
//! * [`index`]: the signed text of a list, its one form.
//! * [`sshsig`]: OpenSSH's signature of it by an Ed25519 key.
//! * [`record`]: what the relay keeps of one owner, the decision on a put,
//!   and the file of a record.
//! * [`table`]: the records of a relay with their limits.
//!
//! The pairs of a net are `super::pairs`'s ([`super::pairs::Net`]). The
//! clock, the files and the sockets are the caller's.

pub mod index;
pub mod record;
pub mod sshsig;
pub mod table;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::pairs::{hex, parse_digest};
use super::proof::ssh_blob;

/// The version of the contract, as `/relays.json` names it.
pub const VERSION: u64 = 1;
/// The most bytes of an index and its body together.
pub const LIST_MOST: usize = 65_536;
/// The most bytes of a request: the list with its body in base64.
pub const REQUEST_MOST: usize = 98_304;
/// The most members of one list.
pub const MEMBERS_MOST: usize = 512;
/// The longest life of an index, in seconds: 400 days. A floor stays so long,
/// as each older index has ended then.
pub const LIFE_S: u64 = 400 * 86_400;
/// How far `issued` may be ahead of the relay's clock, in seconds.
pub const AHEAD_S: u64 = 600;
/// A list that nobody asked for in this time is dropped.
pub const UNUSED_MS: u64 = 30 * 86_400_000;
/// A list is dropped this long after its index ended.
pub const ENDED_S: u64 = 30 * 86_400;
/// How long the relay runs, with its wall clock in agreement with the clock
/// that never goes back, before the time drops a list or forgets a floor.
pub const STEADY_MS: u64 = 86_400_000;
/// How far past the last hourly work before it a start may be, for the time of
/// [`STEADY_MS`] to go on. A floor stays so much longer, as a wrong clock can
/// be ahead by this much and pass.
pub const LATE_MS: u64 = 2 * 3_600_000;
/// How long a challenge that an answer gives for the next request lives.
pub const NEXT_MS: u64 = 300_000;
/// The largest whole number of an index: JavaScript holds it exactly.
pub const EXACT_MOST: u64 = 9_007_199_254_740_991;

/// The close of each pair and each leg of a key that left its net.
pub const GONE_CODE: u16 = 1008;
pub const GONE: &str = crate::contract::ssh::reverse::NOT_A_MEMBER.reason;

/// An Ed25519 public key.
pub type Key = [u8; 32];

/// The name of an owner in a path: the SHA-256 of the SSH encoding of its
/// public key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OwnerId(pub [u8; 32]);

impl OwnerId {
    /// The id of the owner whose Ed25519 key is `key`.
    pub fn of(key: &Key) -> OwnerId {
        OwnerId(Sha256::digest(ssh_blob(key)).into())
    }

    /// 64 lower case hexadecimal digits, and no other form.
    pub fn parse(text: &str) -> Option<OwnerId> {
        lower_hex(text).map(OwnerId)
    }

    pub fn hex(&self) -> String {
        hex(&self.0)
    }
}

/// 32 bytes of 64 lower case hexadecimal digits.
pub fn lower_hex(text: &str) -> Option<[u8; 32]> {
    parse_digest(text).filter(|_| !text.bytes().any(|b| b.is_ascii_uppercase()))
}

/// Read the fields of a `get`, `pair` or `leg`: the serial that the member
/// holds (0 for none). The proof is all there, or not there: a field of
/// another form is a fault of the request, never a request with no proof.
pub fn have(sent: &[u8]) -> Result<u64, Refusal> {
    let bad = |what: &str| Refusal::new(Code::BadRequest, what.to_string());
    let value: Value = serde_json::from_slice(sent).map_err(|_| bad("the request is not JSON"))?;
    let fields = value.as_object().ok_or_else(|| bad("the request is not a JSON object"))?;
    let proof = ["key", "challenge", "signature"].map(|name| fields.get(name));
    let given = proof.iter().filter(|field| field.is_some_and(Value::is_string)).count();
    if given != 3 && proof.iter().any(Option::is_some) {
        return Err(bad("a proof is the texts \"key\", \"challenge\" and \"signature\""));
    }
    match fields.get("have") {
        None => Ok(0),
        Some(have) => have
            .as_u64()
            .filter(|have| *have <= EXACT_MOST)
            .ok_or_else(|| bad("\"have\" is a serial: a whole number from 0 to 9007199254740991")),
    }
}

/// The prefix of the paths of the nets.
const PREFIX: &str = super::routes::path::NET;

/// What a request of a net asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Put,
    Get,
    Pair,
    /// A leg to the node of this key.
    Leg(Key),
}

/// The owner and the ask of `path`, with no query.
pub fn asked(path: &str) -> Result<(OwnerId, Ask), Refusal> {
    let bad = || Refusal::new(Code::BadRequest, "the path is /v1/net/OWNER/put, get, pair or leg/KEY".to_string());
    let (owner, ask) = path.strip_prefix(PREFIX).and_then(|rest| rest.split_once('/')).ok_or_else(bad)?;
    let owner = OwnerId::parse(owner)
        .ok_or_else(|| Refusal::new(Code::BadRequest, "OWNER is 64 lower case hexadecimal digits".to_string()))?;
    let ask =
        match ask {
            "put" => Ask::Put,
            "get" => Ask::Get,
            "pair" => Ask::Pair,
            ask => {
                let key = ask.strip_prefix("leg/").ok_or_else(bad)?;
                Ask::Leg(lower_hex(key).ok_or_else(|| {
                    Refusal::new(Code::BadRequest, "KEY is 64 lower case hexadecimal digits".to_string())
                })?)
            }
        };
    Ok((owner, ask))
}

/// The path of `ask` in the net of `owner`.
pub fn path(owner: &OwnerId, ask: &Ask) -> String {
    let owner = owner.hex();
    match ask {
        Ask::Put => format!("{PREFIX}{owner}/put"),
        Ask::Get => format!("{PREFIX}{owner}/get"),
        Ask::Pair => format!("{PREFIX}{owner}/pair"),
        Ask::Leg(key) => format!("{PREFIX}{owner}/leg/{}", hex(key)),
    }
}

/// The code of a refusal, which a program reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Code {
    BadRequest,
    Method,
    BadProof,
    NotListed,
    /// A pair or a leg by an index that ended.
    Ended,
    OwnerRefused,
    NotInNet,
    NoNode,
    OldSerial,
    SerialConflict,
    TooLarge,
    BadIndex,
    KeyType,
    BadSignature,
    BadBody,
    /// A put of an index that ended.
    PutEnded,
    Clock,
    SlowDown,
    PairsFull,
    Store,
    Full,
}

impl Code {
    /// The status, the name and whether the same request can work later with
    /// no change by a person.
    pub fn row(self) -> (u16, &'static str, bool) {
        match self {
            Code::BadRequest => (400, "bad_request", false),
            Code::Method => (405, "method", false),
            Code::BadProof => (403, "bad_proof", false),
            Code::NotListed => (403, "not_listed", false),
            Code::Ended => (403, "ended", false),
            Code::OwnerRefused => (403, "owner_refused", false),
            Code::NotInNet => (404, "not_in_net", false),
            Code::NoNode => (404, "no_node", true),
            Code::OldSerial => (409, "old_serial", false),
            Code::SerialConflict => (409, "serial_conflict", false),
            Code::TooLarge => (413, "too_large", false),
            Code::BadIndex => (422, "bad_index", false),
            Code::KeyType => (422, "key_type", false),
            Code::BadSignature => (422, "bad_signature", false),
            Code::BadBody => (422, "bad_body", false),
            Code::PutEnded => (422, "ended", false),
            Code::Clock => (422, "clock", false),
            Code::SlowDown => (429, "slow_down", true),
            Code::PairsFull => (429, "pairs_full", true),
            Code::Store => (503, "store", true),
            Code::Full => (507, "full", false),
        }
    }
}

/// A refusal: its code, its words for a person, and what a client needs to
/// act on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub code: Code,
    pub words: String,
    /// The seconds of `Retry-After`, for a code that can be tried again.
    pub wait_s: Option<u64>,
    /// The serial that the relay knows, and whether it is a deletion.
    pub known: Option<(u64, bool)>,
    /// The relay's clock, for a refusal by a time.
    pub now_ms: Option<u64>,
}

impl Refusal {
    pub fn new(code: Code, words: impl Into<String>) -> Refusal {
        // A code that can be tried again always says when.
        let wait_s = code.row().2.then_some(5);
        Refusal { code, words: words.into(), wait_s, known: None, now_ms: None }
    }

    pub fn wait(self, seconds: u64) -> Refusal {
        Refusal { wait_s: Some(seconds.max(1)), ..self }
    }

    /// The body of the answer.
    pub fn json(&self) -> Value {
        let (_, name, retry) = self.code.row();
        let mut body = json!({ "code": name, "retry": retry, "words": self.words });
        if let Some((serial, deleted)) = self.known {
            body["serial"] = json!(serial);
            body["deleted"] = json!(deleted);
        }
        if let Some(now) = self.now_ms {
            body["now"] = json!(now);
        }
        body
    }
}

/// The refusal of a key that no list of the owner names, and of an owner
/// with no list: one answer, so that nobody learns which it is.
pub fn not_listed() -> Refusal {
    Refusal::new(Code::NotListed, "this relay holds no list of that owner that names the key")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_path_reads_back_and_another_form_is_refused() {
        let owner = OwnerId([0xab; 32]);
        for ask in [Ask::Put, Ask::Get, Ask::Pair, Ask::Leg([7; 32])] {
            assert_eq!(asked(&path(&owner, &ask)), Ok((owner, ask)));
        }
        let id = owner.hex();
        for bad in [
            "/v1/net/".to_string(),
            format!("/v1/net/{id}"),
            format!("/v1/net/{id}/"),
            format!("/v1/net/{id}/puts"),
            format!("/v1/net/{id}/leg"),
            format!("/v1/net/{id}/leg/zz"),
            format!("/v1/net/{}/get", id.to_uppercase()),
            format!("/v1/net/{}/get", &id[1..]),
        ] {
            assert_eq!(asked(&bad).unwrap_err().code, Code::BadRequest, "{bad}");
        }
    }

    #[test]
    fn a_request_of_a_wrong_form_is_no_request_with_no_proof() {
        assert_eq!(have(b"{}"), Ok(0));
        assert_eq!(have(br#"{"have":7}"#), Ok(7));
        assert_eq!(have(br#"{"key":"a","challenge":"b","signature":"c","have":9007199254740991}"#), Ok(EXACT_MOST));
        for bad in [
            "",
            "{",
            "[]",
            r#"{"have":"7"}"#,
            r#"{"have":-1}"#,
            r#"{"have":1.5}"#,
            r#"{"have":null}"#,
            r#"{"have":9007199254740992}"#,
            r#"{"key":"a"}"#,
            r#"{"key":"a","challenge":"b","signature":7}"#,
        ] {
            assert_eq!(have(bad.as_bytes()).unwrap_err().code, Code::BadRequest, "{bad}");
        }
    }

    #[test]
    fn a_refusal_says_whether_to_try_again_and_when() {
        let busy = Refusal::new(Code::SlowDown, "busy").wait(0);
        assert_eq!((busy.wait_s, busy.json()["retry"].as_bool()), (Some(1), Some(true)));
        assert!(Refusal::new(Code::NoNode, "x").wait_s.is_some(), "a wait with no caller's value");
        let old = Refusal { known: Some((9, true)), ..Refusal::new(Code::OldSerial, "old") };
        let body = old.json();
        assert_eq!((old.wait_s, &body["code"], &body["retry"]), (None, &json!("old_serial"), &json!(false)));
        assert_eq!((&body["serial"], &body["deleted"]), (&json!(9), &json!(true)));
    }
}
