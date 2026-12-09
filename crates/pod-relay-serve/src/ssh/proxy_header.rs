//! The PROXY protocol's header at the TLS listener (podssh T-807): a TCP
//! balancer of the owner's (haproxy, nginx's stream module) writes it before
//! the client's first byte. `podrelay serve --proxy-protocol RANGES` names
//! the balancers: a connection from one of them must begin with the header,
//! whose source is then the client, by whom the caps, the brake and the
//! lines count; one from elsewhere that begins with a header is closed, as
//! anyone could write one and pass for any address. The parse is
//! `pod_relay_core::ssh::proxy_header`'s; this module reads the socket,
//! byte by byte up to the header's end and never past it, so that the
//! client's first bytes stay in the socket for the peeks of the listener.

use std::net::IpAddr;
use std::time::Duration;

use pod_relay_core::ssh::proxy_header::{Read, Said, Trusted, begins, wanted};
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::net::TcpStream;

/// The address of a connection of `peer`: from its header when `peer` is a
/// trusted balancer, else `peer` itself when it sent none. `Err` says why
/// the connection is closed. Each read waits `wait` at most in all.
pub async fn client_of(tcp: &mut TcpStream, peer: IpAddr, trusted: &Trusted, wait: Duration) -> Result<IpAddr, String> {
    if trusted.is_empty() {
        return Ok(peer);
    }
    if trusted.holds(peer) {
        let read = tokio::time::timeout(wait, read(tcp)).await.map_err(|_| "no PROXY header in time".to_string())?;
        return match read? {
            Said::Client(client) => Ok(client.to_canonical()),
            Said::Own => Ok(peer),
        };
    }
    if begins_header(tcp, wait).await {
        return Err(format!("a PROXY header from {peer}, which --proxy-protocol does not name"));
    }
    Ok(peer)
}

/// Whether the first bytes of `tcp` begin a header of either version,
/// peeked.
async fn begins_header(tcp: &TcpStream, wait: Duration) -> bool {
    let mut first = [0u8; 6];
    let Ok(Ok(n)) = tokio::time::timeout(wait, tcp.peek(&mut first)).await else { return false };
    begins(&first[..n])
}

/// The header at the start of `from`, read to its last byte and no further.
pub async fn read<R: AsyncRead + Unpin>(from: &mut R) -> Result<Said, String> {
    let mut header = Vec::new();
    loop {
        match wanted(&header)? {
            Read::Done(said) => return Ok(said),
            Read::More(more) => {
                let at = header.len();
                header.resize(at + more, 0);
                from.read_exact(&mut header[at..]).await.map_err(|e| format!("the PROXY header: {e}"))?;
            }
        }
    }
}
