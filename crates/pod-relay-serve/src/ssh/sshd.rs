//! The owner's sshd on the TLS listener's port (podssh T-644, GitHub #142):
//! with `podrelay serve --sshd ADDR:PORT`, a connection whose first four
//! bytes are `SSH-` goes to that sshd with its bytes untouched, copied both
//! ways; each other start goes on as before, to TLS or to the cleartext
//! road. So an owner whose host lets one port in serves the relay and a
//! shell on it. The bytes are peeked (`pod_relay_core::ssh::sshd::judge`),
//! so the sshd reads the client's line whole.
//!
//! The sshd is the owner's own service: no token, no policy of targets
//! (which refuses the loopback) and no limit of the contract stands before
//! it, only its own authentication. It is dialed by the road's way out, so
//! the loopback, and what `NO_PROXY` names, go directly.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_relay_core::ssh::sshd::{NO_SSHD, START, judge};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::time::Instant;

use super::Ssh;
use super::egress::{self, Plan};

/// How long a peek that saw part of the start waits before it looks again:
/// the bytes stay in the socket, so a peek at once would see the same.
const PEEK_AGAIN: Duration = Duration::from_millis(20);
/// How long, and how many bytes, a client that no sshd answers is read
/// after [`NO_SSHD`], for a close that is no reset.
const DRAIN_WAIT: Duration = Duration::from_secs(5);
const DRAIN_MOST: usize = 64 * 1024;

/// Whether `tcp` opens SSH, by its first four bytes, peeked until
/// `deadline`: a start that stops short of four bytes, an end and an error
/// are no SSH. Each byte stays in the socket, for the sshd or for the road
/// that takes the connection instead.
pub async fn opens(tcp: &TcpStream, deadline: Instant) -> bool {
    // The four bytes of `START`, no more: what comes after is the sshd's.
    let mut buf = [0u8; START.len()];
    let look = async {
        loop {
            let n = match tcp.peek(&mut buf).await {
                Ok(n) => n,
                Err(_) => return false,
            };
            if n == 0 {
                return false;
            }
            match judge(&buf[..n]) {
                Some(verdict) => return verdict,
                None => tokio::time::sleep(PEEK_AGAIN).await,
            }
        }
    };
    tokio::time::timeout_at(deadline, look).await.unwrap_or(false)
}

/// Serve `client` with the sshd at `sshd`: dialed by the road's way out
/// within the dial's limit, then each byte copied both ways until each side
/// ended, its version line first. The owner's lines name the client's
/// address and the road's own end of the dial, which the sshd's log names
/// in the client's place.
pub async fn serve(mut client: TcpStream, sshd: SocketAddr, ssh: Arc<Ssh>) {
    let peer = client.peer_addr().map(|a| a.to_string()).unwrap_or_else(|_| "a client".into());
    let host = sshd.ip().to_string();
    // The owner's own service: its address as named, never the policy of
    // targets, which refuses the loopback.
    let plan = Plan::Addresses(vec![sshd]);
    let mut far = match egress::dial(&host, &plan, &ssh.egress, &ssh.ipv6, ssh.limits.connect).await {
        Ok((far, _)) => far,
        Err(missed) => {
            let why = missed.line.unwrap_or(missed.said);
            ssh.event(&format!("sshd from {peer}: the sshd at {sshd} did not answer: {why}"));
            return no_sshd(client).await;
        }
    };
    // Each keystroke goes on at once, as OpenSSH sends it on its own socket.
    let _ = (client.set_nodelay(true), far.set_nodelay(true));
    let via = far.local_addr().map(|a| a.to_string()).unwrap_or_else(|_| "an address of this host".into());
    ssh.event(&format!("sshd from {peer}, at the sshd as {via}"));
    let started = Instant::now();
    let ended = match tokio::io::copy_bidirectional(&mut client, &mut far).await {
        Ok((up, down)) => format!("{up} bytes up and {down} down"),
        Err(e) => format!("cut: {e}"),
    };
    ssh.event(&format!("sshd from {peer} ended after {} s, {ended}", started.elapsed().as_secs()));
}

/// Tell `client` that no sshd answers, in [`NO_SSHD`], then read what it
/// sent until its end, bounded: a byte of it left unread would make the
/// road's close a reset, which can lose the line.
async fn no_sshd(mut client: TcpStream) {
    let _ = client.write_all(NO_SSHD).await;
    let _ = client.shutdown().await;
    let mut sink = [0u8; 4096];
    let drain = async {
        let mut left = DRAIN_MOST;
        while left > 0 {
            match client.read(&mut sink).await {
                Ok(n) if n > 0 => left = left.saturating_sub(n),
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(DRAIN_WAIT, drain).await;
}
