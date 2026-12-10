//! The cleartext road at the daemon's TLS listener: a connection whose first
//! byte begins no TLS handshake, from a client whose proxy tunnels CONNECT
//! but cuts TLS that it does not know. Each hop reads what crosses it, so
//! this serves what a session needs with a token of one session and no
//! more: `GET /health` (the caller's answer); the mint of such a token,
//! `POST /v1/mint?once=1`, under the same brake; and `/connect/` with such a
//! token in its header, which its upgrade spends. A token of 72 h, the
//! reverse road, the documents and the probes are refused here (`403`): they
//! go over TLS.

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::ssh::brake::{self, Who};
use pod_relay_core::ssh::target::TOKEN_HEADER;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

use super::mint::{BODY_MOST, mint, once_asked};
use super::request::{answer, body, slow_down, strike};
use super::{Ssh, forward, now_ms};

/// The first byte of TLS's record of a handshake, which a ClientHello
/// begins with (RFC 8446, section 5.1); an HTTP request begins with a letter
/// of its method.
pub const HANDSHAKE: u8 = 0x16;

/// The refusal of a token that is not of one session, in cleartext.
const NOT_ONCE: &str = "forward: in cleartext, a token of one session alone (POST /v1/mint?once=1); another \
     token goes over TLS";

/// Whether `first` begins TLS.
pub fn is_tls(first: u8) -> bool {
    first == HANDSHAKE
}

/// The first byte that `tcp` holds, left in it for TLS or HTTP to read;
/// none at its end, on an error, or after `wait`.
pub async fn first_byte(tcp: &TcpStream, wait: Duration) -> Option<u8> {
    let mut byte = [0u8; 1];
    match tokio::time::timeout(wait, tcp.peek(&mut byte)).await {
        Ok(Ok(1)) => Some(byte[0]),
        _ => None,
    }
}

/// Serve the one request `head` of a connection in cleartext from `from`,
/// by whom the brake counts, as over TLS; `/health` is the caller's.
pub async fn serve<S>(mut stream: S, head: Request, pending: Vec<u8>, ssh: Arc<Ssh>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    if let Err(braked) = strike(&ssh, &head, &path, from) {
        return slow_down(&mut stream, &head, pending, &path, braked, &ssh).await;
    }
    if brake::braked(&head.method, &path)
        && let Err(braked) = ssh.brake.take(Who::of(from))
    {
        return slow_down(&mut stream, &head, pending, &path, braked, &ssh).await;
    }
    match (head.method.as_str(), path.as_str()) {
        ("POST", "/v1/mint") if once_asked(&head.target) => {
            ssh.event("cleartext POST /v1/mint");
            // No TLS: no name that a key's signed mint must name.
            mint(&mut stream, &head, pending, &ssh, None, from).await
        }
        ("POST", "/v1/mint") => {
            ssh.event("cleartext refused POST /v1/mint");
            // The body first, as for each answer: a byte left unread makes
            // the end a reset, which can lose the answer.
            let _ = body(&mut stream, &head, pending, BODY_MOST, &path).await;
            let why = "/v1/mint: in cleartext, a token of one session alone: POST /v1/mint?once=1";
            answer(&mut stream, refusal(403, why, &[])).await
        }
        ("GET", p) if p.starts_with("/connect/") => {
            let once = head.header(TOKEN_HEADER).is_some_and(|t| ssh.once.is_once(t, now_ms()));
            if !once {
                ssh.event("cleartext refused GET /connect/");
                return answer(&mut stream, refusal(403, NOT_ONCE, &[])).await;
            }
            ssh.event("cleartext GET /connect/");
            // The upgrade spends the token.
            forward::connect(stream, head, pending, ssh, from).await
        }
        (_, p) => {
            ssh.event("cleartext refused");
            let why = format!("{p}: not served in cleartext; ask over TLS");
            let _ = body(&mut stream, &head, pending, BODY_MOST, p).await;
            answer(&mut stream, refusal(403, &why, &[])).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_byte_of_tls_is_its_handshake_record() {
        assert!(is_tls(0x16) && !is_tls(b'G') && !is_tls(b'P'));
    }
}
