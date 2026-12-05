//! The messages of the Syncthing Relay Protocol v1 in XDR (RFC 4506): a
//! header of 12 bytes (the magic `0x9E79BC40`, the type and the length of
//! the body, big-endian), then the body. Each limit is the one of the relay
//! server of Syncthing: a body of at most [`BODY_MAX`] bytes, and a key, a
//! device ID or an address of at most [`OPAQUE_MAX`] bytes.
//!
//! A variable field is its length in 4 bytes, its bytes and zero bytes up
//! to a multiple of 4. A `uint16` and a `bool` take 4 bytes each.

use std::fmt;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// The magic of each header.
pub const MAGIC: u32 = 0x9E79_BC40;

/// The bytes of a header.
pub const HEADER: usize = 12;

/// The longest body that a relay reads.
pub const BODY_MAX: usize = 1024;

/// The longest key, device ID and address (`max:32` of the protocol).
pub const OPAQUE_MAX: usize = 32;

/// The type of each message.
pub mod kind {
    pub const PING: i32 = 0;
    pub const PONG: i32 = 1;
    pub const JOIN_RELAY_REQUEST: i32 = 2;
    pub const JOIN_SESSION_REQUEST: i32 = 3;
    pub const RESPONSE: i32 = 4;
    pub const CONNECT_REQUEST: i32 = 5;
    pub const SESSION_INVITATION: i32 = 6;
    pub const RELAY_FULL: i32 = 7;
}

/// The codes of a [`Message::Response`] that a relay sends.
pub mod code {
    pub const SUCCESS: i32 = 0;
    pub const NOT_FOUND: i32 = 1;
    pub const ALREADY_CONNECTED: i32 = 2;
    pub const WRONG_TOKEN: i32 = 3;
    pub const UNEXPECTED_MESSAGE: i32 = 100;
}

/// One message of the protocol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    Ping,
    Pong,
    /// A device that waits for invitations; the token of a private relay,
    /// or empty.
    JoinRelayRequest {
        token: String,
    },
    /// The join of a session, on its own connection, with the key of the
    /// invitation.
    JoinSessionRequest {
        key: Vec<u8>,
    },
    Response {
        code: i32,
        message: String,
    },
    /// A request for a session to the device of `id` (its 32 bytes).
    ConnectRequest {
        id: Vec<u8>,
    },
    /// A session: the device that asked, the key, the address and the port
    /// of the session (an empty or unspecified address: the relay's own),
    /// and whether this end is the server of the TLS of the two devices.
    SessionInvitation {
        from: Vec<u8>,
        key: Vec<u8>,
        address: Vec<u8>,
        port: u16,
        server_socket: bool,
    },
    /// The relay takes no more sessions.
    RelayFull,
}

/// Why a message cannot be encoded or decoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WireError {
    Magic(u32),
    /// A length under 0 or over [`BODY_MAX`].
    Length(i64),
    Kind(i32),
    /// A field of more bytes than its limit.
    Long {
        field: &'static str,
        len: usize,
        max: usize,
    },
    /// A body that ends in a field.
    Short(&'static str),
    /// Bytes after the last field.
    Trailing(usize),
    /// A field of no valid value (a port over 65535, a string that is not
    /// UTF-8).
    Value(&'static str),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WireError::Magic(m) => write!(f, "the magic {m:#010x} is not {MAGIC:#010x}"),
            WireError::Length(n) => write!(f, "a body length of {n}, not 0 to {BODY_MAX}"),
            WireError::Kind(k) => write!(f, "the message type {k} is not known"),
            WireError::Long { field, len, max } => write!(f, "the field {field} has {len} bytes, more than {max}"),
            WireError::Short(field) => write!(f, "the body ends in the field {field}"),
            WireError::Trailing(n) => write!(f, "{n} bytes after the last field"),
            WireError::Value(field) => write!(f, "the field {field} has no valid value"),
        }
    }
}

impl std::error::Error for WireError {}

fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_be_bytes());
}

fn put_opaque(out: &mut Vec<u8>, field: &'static str, bytes: &[u8], max: usize) -> Result<(), WireError> {
    if bytes.len() > max {
        return Err(WireError::Long { field, len: bytes.len(), max });
    }
    put_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
    out.resize(out.len() + (4 - bytes.len() % 4) % 4, 0);
    Ok(())
}

/// The bytes of `message`, its header first.
pub fn encode(message: &Message) -> Result<Vec<u8>, WireError> {
    let mut body = Vec::new();
    let kind = match message {
        Message::Ping => kind::PING,
        Message::Pong => kind::PONG,
        Message::RelayFull => kind::RELAY_FULL,
        Message::JoinRelayRequest { token } => {
            put_opaque(&mut body, "token", token.as_bytes(), BODY_MAX - 4)?;
            kind::JOIN_RELAY_REQUEST
        }
        Message::JoinSessionRequest { key } => {
            put_opaque(&mut body, "key", key, OPAQUE_MAX)?;
            kind::JOIN_SESSION_REQUEST
        }
        Message::Response { code, message } => {
            body.extend_from_slice(&code.to_be_bytes());
            put_opaque(&mut body, "message", message.as_bytes(), BODY_MAX - 8)?;
            kind::RESPONSE
        }
        Message::ConnectRequest { id } => {
            put_opaque(&mut body, "id", id, OPAQUE_MAX)?;
            kind::CONNECT_REQUEST
        }
        Message::SessionInvitation { from, key, address, port, server_socket } => {
            put_opaque(&mut body, "from", from, OPAQUE_MAX)?;
            put_opaque(&mut body, "key", key, OPAQUE_MAX)?;
            put_opaque(&mut body, "address", address, OPAQUE_MAX)?;
            put_u32(&mut body, u32::from(*port));
            put_u32(&mut body, u32::from(*server_socket));
            kind::SESSION_INVITATION
        }
    };
    if body.len() > BODY_MAX {
        return Err(WireError::Length(body.len() as i64));
    }
    let mut out = Vec::with_capacity(HEADER + body.len());
    put_u32(&mut out, MAGIC);
    out.extend_from_slice(&kind.to_be_bytes());
    put_u32(&mut out, body.len() as u32);
    out.extend_from_slice(&body);
    Ok(out)
}

/// The type and the length of the body of a header.
pub fn header(bytes: &[u8; HEADER]) -> Result<(i32, usize), WireError> {
    let word = |i: usize| [bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]];
    let magic = u32::from_be_bytes(word(0));
    if magic != MAGIC {
        return Err(WireError::Magic(magic));
    }
    let len = i32::from_be_bytes(word(8));
    if !(0..=BODY_MAX as i32).contains(&len) {
        return Err(WireError::Length(i64::from(len)));
    }
    Ok((i32::from_be_bytes(word(4)), len as usize))
}

/// A reader of the fields of a body.
struct Body<'a> {
    bytes: &'a [u8],
}

impl<'a> Body<'a> {
    fn u32(&mut self, field: &'static str) -> Result<u32, WireError> {
        let (head, rest) = self.bytes.split_first_chunk::<4>().ok_or(WireError::Short(field))?;
        self.bytes = rest;
        Ok(u32::from_be_bytes(*head))
    }

    fn opaque(&mut self, field: &'static str, max: usize) -> Result<Vec<u8>, WireError> {
        let len = self.u32(field)? as usize;
        if len > max {
            return Err(WireError::Long { field, len, max });
        }
        let padded = len + (4 - len % 4) % 4;
        if self.bytes.len() < padded {
            return Err(WireError::Short(field));
        }
        let value = self.bytes[..len].to_vec();
        self.bytes = &self.bytes[padded..];
        Ok(value)
    }

    fn text(&mut self, field: &'static str) -> Result<String, WireError> {
        String::from_utf8(self.opaque(field, BODY_MAX)?).map_err(|_| WireError::Value(field))
    }

    fn end(self) -> Result<(), WireError> {
        if self.bytes.is_empty() { Ok(()) } else { Err(WireError::Trailing(self.bytes.len())) }
    }
}

/// The message of type `kind` with `body`.
pub fn decode(kind: i32, body: &[u8]) -> Result<Message, WireError> {
    let mut b = Body { bytes: body };
    let message = match kind {
        kind::PING => Message::Ping,
        kind::PONG => Message::Pong,
        kind::RELAY_FULL => Message::RelayFull,
        // A device of an older version sends no token: an empty body.
        kind::JOIN_RELAY_REQUEST if body.is_empty() => Message::JoinRelayRequest { token: String::new() },
        kind::JOIN_RELAY_REQUEST => Message::JoinRelayRequest { token: b.text("token")? },
        kind::JOIN_SESSION_REQUEST => Message::JoinSessionRequest { key: b.opaque("key", OPAQUE_MAX)? },
        kind::RESPONSE => Message::Response { code: b.u32("code")? as i32, message: b.text("message")? },
        kind::CONNECT_REQUEST => Message::ConnectRequest { id: b.opaque("id", OPAQUE_MAX)? },
        kind::SESSION_INVITATION => {
            let from = b.opaque("from", OPAQUE_MAX)?;
            let key = b.opaque("key", OPAQUE_MAX)?;
            let address = b.opaque("address", OPAQUE_MAX)?;
            let port = u16::try_from(b.u32("port")?).map_err(|_| WireError::Value("port"))?;
            let server_socket = b.u32("server_socket")? != 0;
            Message::SessionInvitation { from, key, address, port, server_socket }
        }
        other => return Err(WireError::Kind(other)),
    };
    b.end()?;
    Ok(message)
}

/// The message of `bytes`: one header and its whole body.
pub fn decode_frame(bytes: &[u8]) -> Result<Message, WireError> {
    let (head, body) = bytes.split_first_chunk::<HEADER>().ok_or(WireError::Short("header"))?;
    let (kind, len) = header(head)?;
    if body.len() < len {
        return Err(WireError::Short("body"));
    }
    if body.len() > len {
        return Err(WireError::Trailing(body.len() - len));
    }
    decode(kind, body)
}

fn invalid(e: WireError) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, e)
}

/// Read one message. The header comes first, so no body over
/// [`BODY_MAX`] is read.
pub async fn read<R: AsyncRead + Unpin>(io: &mut R) -> std::io::Result<Message> {
    let mut head = [0u8; HEADER];
    io.read_exact(&mut head).await?;
    let (kind, len) = header(&head).map_err(invalid)?;
    let mut body = vec![0u8; len];
    io.read_exact(&mut body).await?;
    decode(kind, &body).map_err(invalid)
}

/// Write one message and flush.
pub async fn write<W: AsyncWrite + Unpin>(io: &mut W, message: &Message) -> std::io::Result<()> {
    io.write_all(&encode(message).map_err(invalid)?).await?;
    io.flush().await
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
