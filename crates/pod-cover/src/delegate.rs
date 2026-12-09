//! The client's side of `POST /v1/delegate` (podssh-ws `delegated.rs`,
//! `request_and_verify`), with no I/O: the request of a credential for a
//! subject key on an authenticated connection, the reading of its one
//! answer from the bytes that came, and the check of the credential that
//! the answer carries. The caller reads and writes the connection, and
//! gives the exporter of its TLS and the time.

use std::fmt;

use ed25519_dalek::VerifyingKey;

use crate::{Credential, CredentialError, wire};

/// The path of the request of a credential.
pub const PATH: &str = "/v1/delegate";

/// The most bytes of an answer: a credential is a few hundred.
pub const MOST_ANSWER: usize = 64 * 1024;

/// Why a client did not get a verified credential.
#[derive(Debug)]
pub enum DelegatedError {
    /// The handshake has no exporter to bind the credential to.
    NoExporter,
    /// The server presented no leaf certificate.
    NoLeaf,
    /// The request or its answer did not cross the connection.
    Io(std::io::Error),
    /// The answer is no HTTP response of one head and one body.
    Http(String),
    /// The server refused the request with `status`.
    Refused { status: u16, body: String },
    /// The answer is not a credential.
    Decode(String),
    /// The credential did not verify against this chain, name, window and
    /// exporter.
    Verify(CredentialError),
}

impl fmt::Display for DelegatedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DelegatedError::NoExporter => f.write_str("the connection has no TLS exporter to bind a credential to"),
            DelegatedError::NoLeaf => f.write_str("the server presented no certificate"),
            DelegatedError::Io(error) => write!(f, "the delegate request: {error}"),
            DelegatedError::Http(why) => write!(f, "the delegate answer: {why}"),
            DelegatedError::Refused { status, body } => {
                write!(f, "the delegate request was refused with {status}: {body}")
            }
            DelegatedError::Decode(why) => f.write_str(why),
            DelegatedError::Verify(why) => f.write_str(&why.to_string()),
        }
    }
}

impl std::error::Error for DelegatedError {}

/// The request of a credential for `subject_key` at the cover `name`, with
/// `token` in `X-Relay-Token` alone. The connection stays open: the
/// credential binds its exporter, so the upgrade that carries it follows on
/// the same connection. A name or a token that breaks a line is refused.
pub fn request(name: &str, token: &str, subject_key: [u8; 32]) -> Result<String, DelegatedError> {
    if [name, token].iter().any(|part| part.bytes().any(|b| matches!(b, b'\r' | b'\n' | 0))) {
        return Err(DelegatedError::Http("a name or a token with a line break".into()));
    }
    let body = wire::subject_body(subject_key);
    Ok(format!(
        "POST {PATH} HTTP/1.1\r\nHost: {name}\r\nX-Relay-Token: {token}\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\nConnection: keep-alive\r\n\r\n{body}",
        body.len()
    ))
}

/// The one answer in `read`, the bytes that came so far: none while it is
/// not whole; its status and its body once it is. Reading stops at the
/// length that its head names, so the connection is left for the caller's
/// next request.
pub fn answer(read: &[u8]) -> Result<Option<(u16, String)>, DelegatedError> {
    let Some(split) = read.windows(4).position(|window| window == b"\r\n\r\n") else {
        if read.len() > MOST_ANSWER {
            return Err(DelegatedError::Http("the head is longer than a credential's answer".into()));
        }
        return Ok(None);
    };
    let head = String::from_utf8_lossy(&read[..split]);
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim().eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
        })
        .ok_or_else(|| DelegatedError::Http("the answer names no length".into()))?;
    if length > MOST_ANSWER {
        return Err(DelegatedError::Http("the body is longer than a credential's answer".into()));
    }
    let Some(body) = read.get(split + 4..split + 4 + length) else { return Ok(None) };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse::<u16>().ok())
        .ok_or_else(|| DelegatedError::Http("no status line".into()))?;
    Ok(Some((status, String::from_utf8_lossy(body).into_owned())))
}

/// The credential of an answer of `status` and `body` to a request with
/// `token`, verified against the issuer key that the answer carries over
/// the authenticated connection, the cover `name`, `now` and the
/// connection's `exporter`; and its issuer key. A refusal's words never
/// hold the token: a broken or hostile server could echo the header.
pub fn verified(
    status: u16,
    body: &str,
    token: &str,
    name: &str,
    exporter: &[u8; 32],
    now: i64,
) -> Result<(Credential, VerifyingKey), DelegatedError> {
    if status != 200 {
        let body = if token.is_empty() { body.to_string() } else { body.replace(token, "<redacted>") };
        return Err(DelegatedError::Refused { status, body });
    }
    let (credential, issuer) = wire::decode_with_issuer(body).map_err(DelegatedError::Decode)?;
    credential.verify(name, now, Some(exporter), &issuer).map_err(DelegatedError::Verify)?;
    Ok((credential, issuer))
}

/// Refused where `credential` names a subject key other than `subject`, the
/// key that the client asked for (podssh-ws `connect_with_cover`): an
/// upgrade carries only a credential of its own key.
pub fn for_subject(credential: &Credential, subject: [u8; 32]) -> Result<(), DelegatedError> {
    if credential.subject_key == subject {
        return Ok(());
    }
    Err(DelegatedError::Decode("the credential's subject key is not the one asked for".into()))
}

#[cfg(test)]
#[path = "delegate_tests.rs"]
mod tests;
