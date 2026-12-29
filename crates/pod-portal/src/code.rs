//! The codes of the answers before the upgrade: one stable word for each
//! reason, its HTTP status, its sentence and its class. No sentence names a
//! secret or a path of the host.

use std::borrow::Cow;

use pod_core::{Class, http1};
use serde::Serialize;

/// Why a request opened no WebSocket.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Code {
    /// The token or the `Origin` is wrong; the answer never says which one.
    Forbidden,
    /// The request is not the upgrade of a WebSocket.
    NotWebsocket,
    /// No target has the path or the name of the request.
    UnknownTarget,
    /// Each slot of the open connections is taken.
    Busy,
    /// Each place of the connections that are opened ahead is taken.
    AheadFull,
    /// Too many connections wait with no whole request. The oldest one got
    /// this answer.
    Crowded,
    /// Nothing listens on the port of the target.
    NoListener,
    /// Another process holds a listening socket on the port of the target.
    ForeignListener,
    /// The target listens on an address that is not the loopback.
    BeyondLoopback,
    /// The owner file of the target does not exist.
    OwnerFileMissing,
    /// The owner file of the target cannot be read or does not parse.
    OwnerFileBad,
    /// The process of the owner file ended, or another one has its id, or its
    /// program is not the file at the path any more.
    OwnerChanged,
    /// The descriptors of the process, or the sockets of the host, cannot be
    /// read, or not in time: a process that is not dumpable gives this.
    OwnerUnreadable,
    /// The connection to the target failed.
    Refused,
}

impl Code {
    pub const ALL: [Code; 14] = [
        Code::Forbidden,
        Code::NotWebsocket,
        Code::UnknownTarget,
        Code::Busy,
        Code::AheadFull,
        Code::Crowded,
        Code::NoListener,
        Code::ForeignListener,
        Code::BeyondLoopback,
        Code::OwnerFileMissing,
        Code::OwnerFileBad,
        Code::OwnerChanged,
        Code::OwnerUnreadable,
        Code::Refused,
    ];

    /// The stable word.
    pub fn name(self) -> &'static str {
        match self {
            Code::Forbidden => "forbidden",
            Code::NotWebsocket => "not_websocket",
            Code::UnknownTarget => "unknown_target",
            Code::Busy => "busy",
            Code::AheadFull => "ahead_full",
            Code::Crowded => "crowded",
            Code::NoListener => "no_listener",
            Code::ForeignListener => "foreign_listener",
            Code::BeyondLoopback => "beyond_loopback",
            Code::OwnerFileMissing => "owner_file_missing",
            Code::OwnerFileBad => "owner_file_bad",
            Code::OwnerChanged => "owner_changed",
            Code::OwnerUnreadable => "owner_unreadable",
            Code::Refused => "refused",
        }
    }

    /// The HTTP status of the answer.
    pub fn status(self) -> u16 {
        match self {
            Code::Forbidden => 403,
            Code::NotWebsocket => 400,
            Code::UnknownTarget => 404,
            Code::Busy | Code::AheadFull => 429,
            Code::Crowded => 503,
            _ => 502,
        }
    }

    /// One sentence for a person.
    pub fn sentence(self) -> &'static str {
        match self {
            Code::Forbidden => "This request may not open a connection.",
            Code::NotWebsocket => "This server takes the upgrade of a WebSocket only.",
            Code::UnknownTarget => "No target has this path or this name.",
            Code::Busy => "Each connection of the limit is in use.",
            Code::AheadFull => "Each place of the connections that are opened ahead is in use.",
            Code::Crowded => "Too many connections wait with no request.",
            Code::NoListener => "Nothing listens on the port of the target.",
            Code::ForeignListener => "Another process listens on the port of the target.",
            Code::BeyondLoopback => "The target listens on an address that is not the loopback.",
            Code::OwnerFileMissing => "The owner file of the target does not exist.",
            Code::OwnerFileBad => "The owner file of the target is not valid.",
            Code::OwnerChanged => "The process of the target ended or started again, or its program was replaced.",
            Code::OwnerUnreadable => "The sockets of the process of the target cannot be read.",
            Code::Refused => "The connection to the target failed.",
        }
    }

    /// What a caller can do about it: `podportal check-owner` exits with the
    /// code of this class.
    pub fn class(self) -> Class {
        match self {
            Code::Forbidden => Class::Refused,
            Code::NotWebsocket | Code::UnknownTarget => Class::Usage,
            Code::Busy | Code::AheadFull | Code::Crowded | Code::OwnerChanged => Class::TempFail,
            Code::NoListener | Code::Refused => Class::Unavailable,
            Code::ForeignListener | Code::BeyondLoopback => Class::Policy,
            Code::OwnerFileMissing => Class::NotFound,
            Code::OwnerFileBad => Class::Data,
            Code::OwnerUnreadable => Class::Permission,
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// The seconds of `Retry-After` in the answer of a full server.
const RETRY_AFTER: &str = "5";

/// One answer before the upgrade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub(crate) code: Code,
    /// The sentence, where it says more than the one of the code.
    said: Option<Cow<'static, str>>,
    /// The places in use and their limit, for a full server.
    full: Option<(usize, usize)>,
}

/// The body of an answer: its fields in their order.
#[derive(Serialize)]
struct Body<'a> {
    error: &'static str,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    open: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    limit: Option<usize>,
}

impl From<Code> for Refusal {
    fn from(code: Code) -> Refusal {
        Refusal { code, said: None, full: None }
    }
}

impl Refusal {
    /// `code` with a sentence of its own.
    pub(crate) fn saying(code: Code, said: impl Into<Cow<'static, str>>) -> Refusal {
        Refusal { code, said: Some(said.into()), full: None }
    }

    /// `code` of a full server, with the places in use and their limit.
    pub(crate) fn full(code: Code, open: usize, limit: usize) -> Refusal {
        Refusal { code, said: None, full: Some((open, limit)) }
    }

    /// The whole answer, after which the connection closes.
    pub(crate) fn answer(&self) -> Vec<u8> {
        let body = Body {
            error: self.code.name(),
            message: self.said.as_deref().unwrap_or(self.code.sentence()),
            open: self.full.map(|(open, _)| open),
            limit: self.full.map(|(_, limit)| limit),
        };
        let body = serde_json::to_string(&body).unwrap_or_default();
        let (status, length) = (self.code.status(), body.len().to_string());
        let mut headers = vec![
            ("Content-Type", "application/json"),
            ("Content-Length", length.as_str()),
            ("Cache-Control", "no-store"),
            ("Connection", "close"),
        ];
        if self.full.is_some() || self.code == Code::Crowded {
            headers.push(("Retry-After", RETRY_AFTER));
        }
        // No header holds a line break: the head is always made.
        let head = http1::response_head(status, http1::reason(status), &headers).unwrap_or_default();
        format!("{head}{body}").into_bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_code_has_its_own_word_and_one_sentence() {
        let mut names: Vec<_> = Code::ALL.iter().map(|c| c.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), Code::ALL.len());
        for code in Code::ALL {
            assert!(code.sentence().ends_with('.') && code.sentence().matches(". ").count() == 0, "{code}");
            assert!((400..=503).contains(&code.status()), "{code}");
        }
    }

    #[test]
    fn a_busy_answer_has_the_count_the_limit_and_the_time_to_wait() {
        let text = String::from_utf8(Refusal::full(Code::Busy, 32, 32).answer()).unwrap();
        assert!(text.starts_with("HTTP/1.1 429 Too Many Requests\r\n"), "{text}");
        assert!(text.contains("\r\nRetry-After: 5\r\n"), "{text}");
        let body = text.split_once("\r\n\r\n").unwrap().1;
        let sentence = Code::Busy.sentence();
        assert_eq!(body, format!("{{\"error\":\"busy\",\"message\":\"{sentence}\",\"open\":32,\"limit\":32}}"));
        assert!(text.contains(&format!("\r\nContent-Length: {}\r\n", body.len())), "{text}");
    }

    #[test]
    fn another_answer_has_a_code_and_a_message_alone() {
        let text = String::from_utf8(Refusal::from(Code::Forbidden).answer()).unwrap();
        let body: serde_json::Value = serde_json::from_str(text.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body, serde_json::json!({ "error": "forbidden", "message": Code::Forbidden.sentence() }));
        assert!(!text.contains("Retry-After"), "{text}");
    }
}
