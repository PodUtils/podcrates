//! Why a target was not reached, or why its stream broke: one stable word, one
//! line for a person, and a class of five, each with an exit code that a caller
//! can act on.

use std::time::Duration;

use pod_core::{Class, Failure, Stage, text};
use pod_ws::headers::{Header, MASK};
use pod_ws::url::{self, WsUrl};
use pod_ws::{ConnectError, SessionError};
use serde::Deserialize;

/// The most bytes of the words of another program in a line.
const WORDS: usize = 300;
/// The shortest part of a secret that no text shows.
const PART: usize = 8;

/// Why there is no connection. No text of it has a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    word: &'static str,
    stage: Stage,
    class: Class,
    text: String,
    wait: Option<Duration>,
    said: Option<String>,
    sent: Sent,
}

/// Whether a byte of the caller reached the target.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Sent {
    /// None did, for certain: the caller can do the same again.
    #[default]
    No,
    /// It is not known.
    Unknown,
    /// The server wrote bytes of the caller to the connection of the target.
    Yes,
}

impl Sent {
    /// `true`, `false`, or none where it is not known.
    pub fn known(self) -> Option<bool> {
        match self {
            Sent::No => Some(false),
            Sent::Unknown => None,
            Sent::Yes => Some(true),
        }
    }
}

/// The codes of `podportal`, each with what a caller can do about it. The
/// classes are those of `pod_portal::Code`, in the five of this crate.
const CODES: [(&str, Class); 14] = [
    ("forbidden", Class::Refused),
    ("not_websocket", Class::Usage),
    ("unknown_target", Class::Usage),
    ("busy", Class::TempFail),
    ("ahead_full", Class::TempFail),
    ("crowded", Class::TempFail),
    ("owner_changed", Class::TempFail),
    ("no_listener", Class::Unavailable),
    ("foreign_listener", Class::Unavailable),
    ("beyond_loopback", Class::Unavailable),
    ("owner_file_missing", Class::Unavailable),
    ("owner_file_bad", Class::Unavailable),
    ("owner_unreadable", Class::Unavailable),
    ("refused", Class::Unavailable),
];

/// The code `word` of `podportal`, if it is one.
pub(crate) fn code(word: &str) -> Option<(&'static str, Class)> {
    CODES.into_iter().find(|(name, _)| *name == word)
}

/// The body of a refusal of `podportal`.
#[derive(Deserialize)]
struct Answer {
    error: String,
    #[serde(default)]
    message: String,
}

impl Error {
    pub(crate) fn new(word: &'static str, stage: Stage, class: Class, words: impl AsRef<str>) -> Error {
        let text = text::clip(&text::one_line(words.as_ref()), WORDS);
        Error { word, stage, class, text, wait: None, said: None, sent: Sent::No }
    }

    /// The config cannot be used.
    pub(crate) fn config(words: impl AsRef<str>) -> Error {
        Error::new("config", Stage::Host, Class::Config, words)
    }

    /// The connection ended with no word of the server.
    pub(crate) fn lost(words: impl AsRef<str>) -> Error {
        Error::new("lost", Stage::WebSocket, Class::TempFail, words)
    }

    /// The stable word: a code of `podportal` (`busy`, `no_listener`), or
    /// `usage`, `config`, `tls`, `credentials`, `signed_out`, `sign_in`,
    /// `proxy_refused`, `network`, `http`, `lost`, `closed`, `not_ahead`.
    pub fn word(&self) -> &'static str {
        self.word
    }

    /// The part of the path that broke.
    pub fn stage(&self) -> Stage {
        self.stage
    }

    /// `Usage`, `Unavailable`, `TempFail`, `Refused` or `Config`.
    pub fn class(&self) -> Class {
        self.class
    }

    /// 64: the call is wrong. 69: nobody is there. 75: try again. 77: refused,
    /// do not repeat it. 78: the config cannot be used.
    pub fn exit_code(&self) -> u8 {
        self.class.exit_code()
    }

    /// Whether the same call can work later with nothing changed.
    pub fn again(&self) -> bool {
        matches!(self.class, Class::TempFail | Class::Unavailable)
    }

    /// Whether another way to the same target can work now. It is false for a
    /// wrong call, and where the server found the target itself not there: each
    /// way ends at the same target.
    pub fn other_way(&self) -> bool {
        !matches!(self.word, "usage" | "no_listener" | "refused" | "foreign_listener" | "beyond_loopback")
    }

    /// Whether a byte of the caller reached the target.
    pub fn sent(&self) -> Sent {
        self.sent
    }

    pub(crate) fn with_sent(self, sent: Sent) -> Error {
        Error { sent, ..self }
    }

    /// The last line that the command wrote on its error output, with no control
    /// character.
    pub fn said(&self) -> Option<&str> {
        self.said.as_deref()
    }

    pub(crate) fn saying(self, said: Option<String>) -> Error {
        Error { said: said.map(|line| text::clip(&line, WORDS)), ..self }
    }

    /// The command said that the user is signed out. It does not run again
    /// before [`crate::Config::changed`].
    pub fn signed_out(&self) -> bool {
        self.word == "signed_out"
    }

    pub(crate) fn waiting(self, wait: Duration) -> Error {
        Error { wait: Some(wait), ..self }
    }

    /// The wait that the server asked for in `Retry-After`, or the time in which
    /// a target whose credentials were refused is not dialed again.
    pub fn wait(&self) -> Option<Duration> {
        self.wait
    }

    /// Whether other credentials can help: the command runs one time again.
    pub(crate) fn of_credentials(&self) -> bool {
        matches!(self.word, "forbidden" | "sign_in")
    }

    /// No answer came: the way to the server broke, and not the server.
    pub(crate) fn of_network(&self) -> bool {
        self.word == "network"
    }

    /// The same error, whose text shows no part of `secrets`: a page of a gate
    /// can quote a cookie with no name before it.
    pub(crate) fn masked(mut self, secrets: &[Header]) -> Error {
        for (_, value) in secrets {
            for part in value.split([';', ' ', '=', ',', '"']).filter(|part| part.len() >= PART) {
                if self.text.contains(part) {
                    self.text = self.text.replace(part, MASK);
                }
            }
        }
        self
    }

    /// The failure of a dial of `url`.
    pub(crate) fn dial(url: &WsUrl, e: &ConnectError) -> Error {
        let (stage, class) = e.stage_and_class();
        let words = url::failure(url, e);
        if let ConnectError::Refused { status, body, .. } = e {
            let answer = answer(body);
            let known = answer.as_ref().and_then(|answer| code(&answer.error));
            let (word, class) = known.unwrap_or_else(|| of_status(*status));
            let words = match (&answer, known) {
                (Some(answer), Some(_)) => format!("{}: {word}: {}", url.shown(), answer.message),
                _ => words,
            };
            return Error { wait: e.retry_after(), ..Error::new(word, stage, class, words) };
        }
        let (word, class) = match class {
            Class::Refused if stage == Stage::Proxy => ("proxy_refused", Class::Refused),
            // A certificate that the trust of this end does not take.
            Class::Refused => ("tls", Class::Config),
            Class::Config | Class::Usage | Class::Policy | Class::Unsupported => ("config", Class::Config),
            Class::Protocol => ("http", Class::Unavailable),
            _ => ("network", Class::TempFail),
        };
        Error::new(word, stage, class, words)
    }

    /// The Close of the server with `reason`.
    pub(crate) fn closed(code: Option<u16>, reason: &str) -> Error {
        let known = self::code(reason);
        let (word, class) = known.unwrap_or(("closed", Class::TempFail));
        let number = code.map_or_else(String::new, |code| format!(" {code}"));
        Error::new(word, Stage::WebSocket, class, format!("the server closed the connection:{number} {reason}"))
    }

    /// The end of the session with no Close.
    pub(crate) fn session(e: &SessionError) -> Error {
        Error::lost(format!("the connection to the server broke: {e}"))
    }
}

/// The answer of `podportal` in `body`. Words of this end can follow the JSON.
fn answer(body: &str) -> Option<Answer> {
    serde_json::from_str(&body[..=body.rfind('}')?]).ok()
}

/// A status of a gate or an entry in front of `podportal`. A redirect goes to
/// the page of a sign-in.
fn of_status(status: u16) -> (&'static str, Class) {
    match status {
        300..=399 => ("sign_in", Class::Refused),
        401 | 403 => ("forbidden", Class::Refused),
        407 => ("proxy_refused", Class::Refused),
        408 | 425 | 429 | 500..=599 => ("http", Class::TempFail),
        _ => ("http", Class::Unavailable),
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text)
    }
}

impl std::error::Error for Error {}

impl From<Error> for Failure {
    fn from(e: Error) -> Failure {
        Failure::said(e.stage, e.class, e.text.clone(), e)
    }
}

/// For the reader of a [`crate::Stream`], who takes the [`Error`] out again
/// ([`Error::of`]).
impl From<Error> for std::io::Error {
    fn from(e: Error) -> std::io::Error {
        std::io::Error::new(std::io::ErrorKind::ConnectionReset, e)
    }
}

impl Error {
    /// The error of this crate in an error of a [`crate::Stream`].
    pub fn of(e: &std::io::Error) -> Option<&Error> {
        e.get_ref()?.downcast_ref()
    }
}

#[cfg(test)]
#[path = "error_tests.rs"]
mod tests;
