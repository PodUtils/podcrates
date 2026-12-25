//! The target and the options of a request-target `/connect/...` of the
//! forward road, as the contract writes them.

use core::time::Duration;

use crate::contract::ssh::flow::PRECHECK_MAX_MS;

/// The cap of `?precheck=<ms>`.
pub const PRECHECK_CAP: Duration = Duration::from_millis(PRECHECK_MAX_MS);

/// What `/connect/` was asked: the target and its options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    pub host: String,
    pub port: u16,
    pub family: Option<u8>,
    pub lazy: bool,
    pub precheck: Duration,
    /// `?end=frame`: the client says the end of its side in a frame, and not
    /// with its Close ([`end_frame`]).
    pub end_frame: bool,
    /// `?taken=frame`: the relay counts the bytes that its connection to the
    /// target took ([`taken`]).
    pub taken_frame: bool,
}

impl Asked {
    /// The first frame of the relay for the options that were asked: one text
    /// for all of them, `window` being the relay's own. `None` for a client
    /// that asked for none, which gets no text frame.
    pub fn hello(&self, window: u64) -> Option<String> {
        match (self.end_frame, self.taken_frame) {
            (false, false) => None,
            (true, false) => Some(end_frame::HELLO.to_string()),
            (false, true) => Some(format!(r#"{{"type":"hello","taken":"frame","window":{window}}}"#)),
            (true, true) => Some(format!(r#"{{"type":"hello","end":"frame","taken":"frame","window":{window}}}"#)),
        }
    }
}

/// The target and options of a request-target `/connect/<host>/<port>?...`;
/// an IPv6 literal comes bare or in brackets. `None` is a bad target, `400`.
pub fn asked(target: &str) -> Option<Asked> {
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let rest = path.strip_prefix("/connect/")?;
    // `[v6]:PORT` and `HOST:PORT` in one segment, as the contract takes them.
    let (host, port) = match rest.rsplit_once('/') {
        Some(split) => split,
        None => match rest.strip_prefix('[').and_then(|r| r.split_once("]:")) {
            Some(bracketed) => bracketed,
            None if rest.matches(':').count() == 1 => rest.split_once(':')?,
            None => return None,
        },
    };
    let port: u16 = port.parse().ok().filter(|p| *p != 0)?;
    let host = host_of(host)?;
    let mut asked =
        Asked { host, port, family: None, lazy: false, precheck: Duration::ZERO, end_frame: false, taken_frame: false };
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
        match key {
            "family" => asked.family = value.parse().ok().filter(|f| *f == 4 || *f == 6),
            "dial" => asked.lazy = value == "lazy",
            "end" => asked.end_frame = value == "frame",
            "taken" => asked.taken_frame = value == "frame",
            // A value that is not a number is 0, as the default relay reads it.
            "precheck" => asked.precheck = Duration::from_millis(value.parse().unwrap_or(0)).min(PRECHECK_CAP),
            _ => {}
        }
    }
    Some(asked)
}

/// The host of a target as the default relay takes one: in brackets, or
/// with a colon, an IPv6 literal with no zone (`[not-an-ip]`,
/// `[fe80::1%eth0]` and `1::2::3` are no names); else a name of letters,
/// digits, dots and hyphens; and a host of digits and dots, or one that
/// starts `0x`, an IPv4 address of four parts in its plain form, as `127.1`,
/// `2130706433`, `0177.0.0.1` and `0x7f.0.0.1` are read as addresses by some
/// resolvers.
fn host_of(raw: &str) -> Option<String> {
    let bracketed = raw.starts_with('[') || raw.ends_with(']');
    if bracketed || raw.contains(':') {
        let inner = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')).unwrap_or(raw);
        if bracketed && !(raw.starts_with('[') && raw.ends_with(']')) {
            return None;
        }
        return inner.parse::<core::net::Ipv6Addr>().is_ok().then(|| inner.to_ascii_lowercase());
    }
    let named = |b: u8| b.is_ascii_alphanumeric() || b == b'.' || b == b'-';
    let edge = |b: Option<&u8>| b.is_some_and(u8::is_ascii_alphanumeric);
    if raw.len() > 253 || !raw.bytes().all(named) || !edge(raw.as_bytes().first()) || !edge(raw.as_bytes().last()) {
        return None;
    }
    let numeric = raw.bytes().all(|b| b.is_ascii_digit() || b == b'.');
    if (numeric || raw.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("0x")))
        && raw.parse::<core::net::Ipv4Addr>().is_err()
    {
        return None;
    }
    Some(raw.to_string())
}

/// The two text frames of `?end=frame`, beside the contract.
///
/// A client that closes its WebSocket can read no more of it when it is a web
/// page, so the Close cannot be its half-close. Such a client asks for
/// `?end=frame`. The relay says [`end_frame::HELLO`] first. A relay that
/// does not know the option says nothing, and the client does not use it.
/// The client then sends a text frame whose `type` is `end`: the relay shuts
/// the writing side of the target after the bytes before it, and the bytes
/// of the target still come until its own end.
pub mod end_frame {
    /// The first frame of the relay on a session of `?end=frame`.
    pub const HELLO: &str = r#"{"type":"hello","end":"frame"}"#;
    /// The end of the client's side.
    pub const END: &str = r#"{"type":"end"}"#;
    /// The reason of the Close `1003` for bytes after [`END`].
    pub const AFTER_END: &str = "data after the end frame";
    /// The largest text frame that is read as one.
    const MAX: usize = 1024;

    /// Whether a text frame is the end of the client's side. A member that is
    /// not known is no fault.
    pub fn is_end(payload: &[u8]) -> bool {
        payload.len() <= MAX
            && serde_json::from_slice::<serde_json::Value>(payload).is_ok_and(|v| v["type"].as_str() == Some("end"))
    }
}

/// The count of `?taken=frame`, beside the contract.
///
/// A WebSocket cannot tell a sender to wait. A relay that has to read each
/// frame can then only end an upload to a slow target (`1013 target write
/// backlog`). A client of this option keeps the bytes that the relay did not
/// count at the window of the relay or less. The relay says the window in
/// the header [`taken::HEADER`] of its `101` and in its hello
/// ([`Asked::hello`]), and sends [`taken::text`] as its connection to the
/// target takes the bytes.
pub mod taken {
    /// The header of the `101` that says the window, before the client's
    /// first byte.
    pub const HEADER: &str = "X-Relay-Taken";
    /// The window of a relay that holds what its target did not take in a
    /// queue of 4 MiB: the rest is for the bytes that a client sent before
    /// it read the hello.
    pub const WINDOW: u64 = 3 * 1024 * 1024;
    /// The least bytes between two counts, so that a session of small
    /// messages gets none for each.
    pub const LEAST: u64 = 64 * 1024;

    /// The bytes after which a relay of `window` sends a count.
    pub const fn step(window: u64) -> u64 {
        if window / 8 > LEAST { window / 8 } else { LEAST }
    }

    /// A count: all bytes of payload, from the start of the session, whose
    /// write to the target ended.
    pub fn text(bytes: u64) -> String {
        format!(r#"{{"type":"taken","bytes":{bytes}}}"#)
    }
}

/// The contract's Close of a client frame past `max_frame_bytes`.
pub fn oversize() -> String {
    format!("frame larger than {} bytes", crate::contract::ssh::LIMITS.max_frame_bytes)
}

/// The words of a Close after the client's, when the target was silent for
/// `idle`: the contract's, `client half-closed, target idle for 15s`.
pub fn half_closed(idle: Duration) -> String {
    format!("client half-closed, target idle for {}s", idle.as_secs())
}

#[cfg(test)]
#[path = "asked_tests.rs"]
mod tests;
