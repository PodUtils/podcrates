//! The readiness check of RDP: the X.224 Connection Request of an RDP
//! client (MS-RDPBCGR 2.2.1.1) and the read of one reply (2.2.1.2), before
//! a deadline.
//!
//! A TCP accept alone is no sign: the user-mode forward of the emulator
//! accepts also while the guest still boots. A Connection Confirm is a
//! sign that the RDP service of the guest takes a client. A Negotiation
//! Failure in a confirm is a service that answers and refuses the
//! protocols of the request ([`Answer::Refused`]).
//!
//! The check sends no credential. It reads at most [`MAX_REPLY`] bytes,
//! and no step waits past the deadline.

use std::io::{ErrorKind, Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Instant;

/// TPKT (version 3, length 19), the X.224 Connection Request (code 0xE0),
/// and an RDP Negotiation Request (type 1) for TLS and CredSSP (flags 3).
pub const REQUEST: [u8; 19] = [
    0x03, 0x00, 0x00, 0x13, // TPKT
    0x0e, 0xe0, 0x00, 0x00, 0x00, 0x00, 0x00, // X.224 CR
    0x01, 0x00, 0x08, 0x00, 0x03, 0x00, 0x00, 0x00, // RDP_NEG_REQ
];

/// The longest reply that the check reads. A confirm with its negotiation
/// response has 19 bytes.
pub const MAX_REPLY: usize = 64;

/// The protocol that the server selected in its Negotiation Response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    /// Standard RDP security (also a confirm with no negotiation data).
    Standard,
    Tls,
    CredSsp,
    RdsTls,
    /// Another value of `selectedProtocol`.
    Other(u32),
}

/// What the service answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    /// A Connection Confirm: the service takes a client.
    Ready(Protocol),
    /// A Connection Confirm with an RDP Negotiation Failure and its code:
    /// the service answers, and it refuses the protocols of the request.
    Refused(u32),
}

/// The step of the check that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// The TCP connect (refused, no route).
    Connect,
    /// The write of the request.
    Write,
    /// The read of the reply: the peer closed or the read failed.
    Read,
    /// The reply is no TPKT with an X.224 Connection Confirm.
    Parse,
    /// The deadline came before the reply.
    Time,
}

impl Step {
    pub fn word(self) -> &'static str {
        match self {
            Step::Connect => "connect",
            Step::Write => "write",
            Step::Read => "read",
            Step::Parse => "parse",
            Step::Time => "time",
        }
    }
}

/// A check that gave no answer: the step and its cause.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    pub step: Step,
    pub detail: String,
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "rdp {}: {}", self.step.word(), self.detail)
    }
}

impl std::error::Error for Error {}

fn error(step: Step, detail: impl Into<String>) -> Error {
    Error { step, detail: detail.into() }
}

/// The time to `deadline`, or a failure of [`Step::Time`] when it came.
fn left(deadline: Instant, what: &str) -> Result<std::time::Duration, Error> {
    let now = Instant::now();
    if now >= deadline {
        return Err(error(Step::Time, format!("the deadline came before {what}")));
    }
    Ok(deadline - now)
}

/// A timeout of a socket call is the deadline, not a failure of the step.
fn io(step: Step, what: &str, e: std::io::Error) -> Error {
    match e.kind() {
        ErrorKind::TimedOut | ErrorKind::WouldBlock => error(Step::Time, format!("the deadline came before {what}")),
        _ => error(step, format!("{what}: {e}")),
    }
}

/// Fill `buf` from `s`; each read waits at most to `deadline`.
fn fill(s: &mut TcpStream, buf: &mut [u8], deadline: Instant) -> Result<(), Error> {
    let mut at = 0;
    while at < buf.len() {
        let t = left(deadline, "the reply")?;
        s.set_read_timeout(Some(t)).map_err(|e| io(Step::Read, "the reply", e))?;
        match s.read(&mut buf[at..]) {
            Ok(0) => {
                return Err(error(Step::Read, format!("the peer closed after {at} bytes of the reply")));
            }
            Ok(n) => at += n,
            Err(e) if e.kind() == ErrorKind::Interrupted => {}
            Err(e) => return Err(io(Step::Read, "the reply", e)),
        }
    }
    Ok(())
}

/// Send [`REQUEST`] to `addr` and read one TPKT of the reply, each step
/// before `deadline`.
pub fn ready(addr: SocketAddr, deadline: Instant) -> Result<Answer, Error> {
    let t = left(deadline, "the connect")?;
    let mut s = TcpStream::connect_timeout(&addr, t).map_err(|e| io(Step::Connect, &format!("connect {addr}"), e))?;
    let t = left(deadline, "the request")?;
    s.set_write_timeout(Some(t)).map_err(|e| io(Step::Write, "the request", e))?;
    s.write_all(&REQUEST).map_err(|e| io(Step::Write, "the request", e))?;
    let mut head = [0u8; 4];
    fill(&mut s, &mut head, deadline)?;
    let len = usize::from(u16::from_be_bytes([head[2], head[3]]));
    if head[0] != 3 || head[1] != 0 || !(11..=MAX_REPLY).contains(&len) {
        return Err(error(
            Step::Parse,
            format!(
                "the reply is no TPKT of 11 to {MAX_REPLY} bytes (version 0x{:02x}, length {len})",
                head[0]
            ),
        ));
    }
    let mut b = head.to_vec();
    b.resize(len, 0);
    fill(&mut s, &mut b[4..], deadline)?;
    parse(&b)
}

/// What one whole TPKT of a reply says.
pub fn parse(b: &[u8]) -> Result<Answer, Error> {
    let bad = |text: String| Err(error(Step::Parse, text));
    if b.len() < 11 {
        return bad(format!("the reply has {} bytes; an X.224 Connection Confirm has 11 or more", b.len()));
    }
    if b[0] != 3 || b[1] != 0 {
        return bad(format!("the reply is no TPKT (version byte 0x{:02x})", b[0]));
    }
    let len = usize::from(u16::from_be_bytes([b[2], b[3]]));
    if len != b.len() {
        return bad(format!("the TPKT length is {len}, and the reply has {} bytes", b.len()));
    }
    if b[5] & 0xf0 != 0xd0 {
        return bad(format!("the reply is no X.224 Connection Confirm (code 0x{:02x})", b[5]));
    }
    if b.len() < 19 {
        return Ok(Answer::Ready(Protocol::Standard));
    }
    let value = u32::from_le_bytes([b[15], b[16], b[17], b[18]]);
    match b[11] {
        0x02 => Ok(Answer::Ready(match value {
            0 => Protocol::Standard,
            1 => Protocol::Tls,
            2 => Protocol::CredSsp,
            8 => Protocol::RdsTls,
            p => Protocol::Other(p),
        })),
        0x03 => Ok(Answer::Refused(value)),
        t => bad(format!("the confirm has the negotiation type 0x{t:02x}")),
    }
}

#[cfg(test)]
mod tests;
