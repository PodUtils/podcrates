//! Why the mint of the cleartext road gave no token ([`MintError`]), as a
//! type: the class of a failure comes from the variant, not from its words.

use pod_core::{Class, Stage};
use pod_proxy::DialError;
use pod_ws::ConnectError;

/// Why a token of one session was not minted in cleartext.
#[derive(Debug)]
pub enum MintError {
    /// The caller's headers do not go to this host in cleartext, or are bad.
    Headers(ConnectError),
    /// The connection to the relay host failed.
    Dial(DialError),
    /// The hop cut the mint: the line, in the words of the system.
    NoAnswer(String),
    /// The mint gave no answer within `secs` seconds.
    Silent { secs: u64 },
    /// The relay asks for a key, and this client's key cannot be loaded.
    Key(String),
    /// `429`: the mint is braked.
    Braked,
    /// `503`: the relay mints no token here.
    NotIssued,
    /// Another status: the mint refused, with its body when it has one.
    Refused { status: u16, body: String },
    /// The answer is not the expected JSON.
    NotJson,
    /// The token does not live for one session (`"once": true`, minutes).
    NotOnce,
    /// The answer holds no usable token.
    Unusable,
}

impl std::fmt::Display for MintError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MintError::Headers(e) => write!(f, "{e}"),
            MintError::Dial(e) => write!(f, "{e}"),
            MintError::NoAnswer(line) => f.write_str(line),
            MintError::Silent { secs } => write!(f, "the mint gave no answer within {secs} s"),
            MintError::Key(why) => {
                write!(f, "the relay mints for the keys of its list; this client's key: {why}")
            }
            MintError::Braked => f.write_str("the mint is braked (429); ask again later"),
            MintError::NotIssued => f.write_str("the relay mints no token here (503)"),
            MintError::Refused { status, body } => {
                let said = if body.is_empty() { String::new() } else { format!(": {body}") };
                write!(f, "the mint refused a token of one session: HTTP {status}{said}")
            }
            MintError::NotJson => f.write_str("the mint's answer is not the expected JSON"),
            MintError::NotOnce => f.write_str(
                "the relay minted no token of one session (\"once\": true, minutes long), and podssh sends no other \
                 token in cleartext",
            ),
            MintError::Unusable => f.write_str("the mint's answer holds no usable token"),
        }
    }
}

impl MintError {
    /// The stage and the class of the failure.
    pub fn stage_and_class(&self) -> (Stage, Class) {
        match self {
            MintError::Headers(e) => e.stage_and_class(),
            MintError::Dial(e) => ConnectError::Dial(e.clone()).stage_and_class(),
            MintError::NoAnswer(_) => (Stage::Relay, Class::Unavailable),
            MintError::Silent { .. } => (Stage::Relay, Class::Timeout),
            MintError::Key(_) => (Stage::Host, Class::Config),
            MintError::Braked => (Stage::Relay, Class::TempFail),
            MintError::NotIssued => (Stage::Relay, Class::Unsupported),
            MintError::Refused { status: 400 | 403, body } if crate::open::is_policy_refusal(body) => {
                (Stage::Relay, Class::Policy)
            }
            MintError::Refused { status: 401 | 403, .. } => (Stage::Relay, Class::Refused),
            MintError::Refused { .. } => (Stage::Relay, Class::Unavailable),
            MintError::NotJson | MintError::NotOnce | MintError::Unusable => (Stage::Relay, Class::Protocol),
        }
    }
}
