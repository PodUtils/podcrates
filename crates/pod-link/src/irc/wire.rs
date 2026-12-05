//! The wire of the irc carrier: the parser of one IRC line (RFC 2812, 2.3;
//! the IRCv3 tags are dropped), the lines that the client sends, and the
//! frames of a byte stream in the text of a `PRIVMSG`. Each function has a
//! limit on each length: a line that it makes fits in [`LINE_MAX`], and a
//! frame that it reads holds at most [`CHUNK`] bytes.
//!
//! A frame is the text `PN1:SSSSSSSS:QQQQQQQQ:BASE64` (the stream id and
//! the sequence number in 8 hex digits, then at most [`CHUNK`] bytes in
//! base64), or `PN1:SSSSSSSS:EOF` at the end of the stream.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

/// The longest line that a client sends, with its CRLF (RFC 2812, 2.3).
/// The server adds the prefix of the sender to a relayed line, which must
/// also fit: [`CHUNK`] keeps room for it.
pub const LINE_MAX: usize = 512;

/// The longest line that the client reads: a message of 512 bytes and 8191
/// bytes of IRCv3 tags.
pub const READ_MAX: usize = 512 + 8191;

/// The payload bytes of one `PRIVMSG`: 320 characters of base64. With the
/// longest channel name, a data line has 404 bytes, and a prefix of the
/// sender of up to 108 bytes fits in [`LINE_MAX`].
pub const CHUNK: usize = 240;

/// The longest channel name, with its `#` (RFC 2812, 1.3).
pub const CHANNEL_MAX: usize = 50;

/// The longest nick that the carrier sends. RFC 2812 gives 9; the servers
/// of today take 30 or more (`NICKLEN` of `005`).
pub const NICK_MAX: usize = 30;

/// The head of the text of each frame.
pub const TAG: &str = "PN1:";

/// The longest base64 text of a frame.
const BASE64_MAX: usize = CHUNK.div_ceil(3) * 4;

/// One line of IRC: its source (the prefix with no `:`), its command, and
/// its parameters (the last one with no `:`). The tags are dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub source: Option<String>,
    pub command: String,
    pub params: Vec<String>,
}

impl Line {
    /// The nick of the source: the prefix up to its `!`.
    pub fn nick(&self) -> Option<&str> {
        self.source.as_deref().map(|s| s.split('!').next().unwrap_or(s))
    }
}

/// The line of `text`, or none when it has no command.
pub fn parse(text: &str) -> Option<Line> {
    let mut rest = text.trim_end_matches(['\r', '\n']);
    if let Some(tagged) = rest.strip_prefix('@') {
        rest = tagged.split_once(' ')?.1.trim_start_matches(' ');
    }
    let mut source = None;
    if let Some(prefixed) = rest.strip_prefix(':') {
        let (from, after) = prefixed.split_once(' ')?;
        source = Some(from.to_string());
        rest = after.trim_start_matches(' ');
    }
    let (command, mut tail) = rest.split_once(' ').unwrap_or((rest, ""));
    if command.is_empty() {
        return None;
    }
    let mut params = Vec::new();
    loop {
        tail = tail.trim_start_matches(' ');
        if tail.is_empty() {
            break;
        }
        if let Some(trailing) = tail.strip_prefix(':') {
            params.push(trailing.to_string());
            break;
        }
        let (param, after) = tail.split_once(' ').unwrap_or((tail, ""));
        params.push(param.to_string());
        tail = after;
    }
    Some(Line { source, command: command.to_ascii_uppercase(), params })
}

/// True for a numeric reply of an error (400 to 599): a nick in use, a
/// refused join.
pub fn is_refusal(code: &str) -> bool {
    code.len() == 3 && code.parse::<u16>().is_ok_and(|n| (400..600).contains(&n))
}

/// Why the wire refused a value or a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    /// A nick, a channel or a token that IRC cannot carry.
    Name { what: &'static str, why: String },
    /// A line of more bytes than its limit.
    Long { len: usize, max: usize },
    /// A frame with the tag whose text is not a frame.
    Frame(String),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::Name { what, why } => write!(f, "the IRC {what} {why}"),
            WireError::Long { len, max } => write!(f, "an IRC line of {len} bytes, more than {max}"),
            WireError::Frame(why) => write!(f, "a bad frame in a PRIVMSG: {why}"),
        }
    }
}

impl std::error::Error for WireError {}

fn name(what: &'static str, why: impl Into<String>) -> WireError {
    WireError::Name { what, why: why.into() }
}

/// A byte that ends or splits a parameter of IRC.
fn breaks(b: u8) -> bool {
    matches!(b, b'\0' | b'\r' | b'\n' | b' ')
}

/// A nick: 1 to [`NICK_MAX`] bytes, a letter or one of `[]\`_^{|}` first,
/// then also digits and `-` (RFC 2812, 2.3.1).
pub fn check_nick(nick: &str) -> Result<(), WireError> {
    let special = |b: u8| b"[]\\`_^{|}".contains(&b);
    let bytes = nick.as_bytes();
    match bytes.first() {
        None => return Err(name("nick", "is empty")),
        Some(b) if !(b.is_ascii_alphabetic() || special(*b)) => {
            return Err(name("nick", format!("{nick:?} does not start with a letter")));
        }
        _ => {}
    }
    if bytes.len() > NICK_MAX {
        return Err(name("nick", format!("{nick:?} has more than {NICK_MAX} bytes")));
    }
    if let Some(b) = bytes.iter().find(|b| !(b.is_ascii_alphanumeric() || special(**b) || **b == b'-')) {
        return Err(name("nick", format!("{nick:?} holds the byte {b:#04x}")));
    }
    Ok(())
}

/// A channel: `#` or `&` first, 2 to [`CHANNEL_MAX`] bytes, and no space,
/// comma, BEL, NUL, CR or LF (RFC 2812, 1.3).
pub fn check_channel(channel: &str) -> Result<(), WireError> {
    let bytes = channel.as_bytes();
    if !matches!(bytes.first(), Some(b'#' | b'&')) || bytes.len() < 2 {
        return Err(name("channel", format!("{channel:?} is not # or & and a name")));
    }
    if bytes.len() > CHANNEL_MAX {
        return Err(name("channel", format!("{channel:?} has more than {CHANNEL_MAX} bytes")));
    }
    if let Some(b) = bytes.iter().find(|b| breaks(**b) || matches!(**b, b',' | 0x07)) {
        return Err(name("channel", format!("{channel:?} holds the byte {b:#04x}")));
    }
    Ok(())
}

/// `line` when it fits in [`LINE_MAX`].
fn fit(line: String) -> Result<String, WireError> {
    if line.len() > LINE_MAX {
        return Err(WireError::Long { len: line.len(), max: LINE_MAX });
    }
    Ok(line)
}

/// The registration of `nick` and the join of `channel`: `NICK`, `USER`
/// and `JOIN`.
pub fn registration(nick: &str, channel: &str) -> Result<String, WireError> {
    check_nick(nick)?;
    check_channel(channel)?;
    Ok(format!("NICK {nick}\r\nUSER {nick} 0 * :{nick}\r\nJOIN {channel}\r\n"))
}

/// The `PONG` of the token of a `PING`.
pub fn pong(token: &str) -> Result<String, WireError> {
    if let Some(b) = token.bytes().find(|b| matches!(b, b'\0' | b'\r' | b'\n')) {
        return Err(name("token", format!("holds the byte {b:#04x}")));
    }
    fit(format!("PONG :{token}\r\n"))
}

/// The `PRIVMSG` of one chunk of at most [`CHUNK`] bytes of the stream
/// `stream`, with the sequence number `seq`.
pub fn data(channel: &str, stream: u32, seq: u32, chunk: &[u8]) -> Result<String, WireError> {
    check_channel(channel)?;
    if chunk.len() > CHUNK {
        return Err(WireError::Frame(format!("a chunk of {} bytes, more than {CHUNK}", chunk.len())));
    }
    let text = BASE64.encode(chunk);
    fit(format!("PRIVMSG {channel} :{TAG}{stream:08x}:{seq:08x}:{text}\r\n"))
}

/// The `PRIVMSG` of the end of the stream `stream`.
pub fn eof(channel: &str, stream: u32) -> Result<String, WireError> {
    check_channel(channel)?;
    fit(format!("PRIVMSG {channel} :{TAG}{stream:08x}:EOF\r\n"))
}

/// The frame of a `PRIVMSG`: data of a stream, or its end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Frame {
    Data { sender: Option<String>, channel: String, stream: u32, seq: u32, payload: Vec<u8> },
    Eof { sender: Option<String>, channel: String, stream: u32 },
}

/// Eight hex digits.
fn hex8(text: &str, what: &str) -> Result<u32, WireError> {
    if text.len() != 8 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(WireError::Frame(format!("the {what} {text:?} is not 8 hex digits")));
    }
    u32::from_str_radix(text, 16).map_err(|_| WireError::Frame(format!("the {what} {text:?}")))
}

/// The frame of `line`: none when the line is not a `PRIVMSG` to a channel
/// whose text starts with [`TAG`], an error when the text after the tag is
/// not a frame or holds more than [`CHUNK`] bytes.
pub fn frame(line: &Line) -> Result<Option<Frame>, WireError> {
    if line.command != "PRIVMSG" {
        return Ok(None);
    }
    let [channel, text] = line.params.as_slice() else { return Ok(None) };
    let Some(body) = text.strip_prefix(TAG) else { return Ok(None) };
    let (sender, channel) = (line.nick().map(str::to_string), channel.clone());
    let (id, tail) = body.split_once(':').ok_or_else(|| WireError::Frame("no stream id".into()))?;
    let stream = hex8(id, "stream id")?;
    if tail == "EOF" {
        return Ok(Some(Frame::Eof { sender, channel, stream }));
    }
    let (seq, text) = tail.split_once(':').ok_or_else(|| WireError::Frame("no sequence number".into()))?;
    let seq = hex8(seq, "sequence number")?;
    if text.len() > BASE64_MAX {
        return Err(WireError::Frame(format!("{} characters of base64, more than {BASE64_MAX}", text.len())));
    }
    let payload = BASE64.decode(text).map_err(|e| WireError::Frame(format!("the base64: {e}")))?;
    Ok(Some(Frame::Data { sender, channel, stream, seq, payload }))
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
