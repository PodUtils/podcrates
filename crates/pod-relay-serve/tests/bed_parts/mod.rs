//! The test bed of the three relays (T-3111, GitHub #312): one TCP target,
//! and the pairs that reach it through one relay alone. A stock
//! `tailscaled` pair goes through DERP region 900 alone ([`tailnet`]), an
//! iroh 1.6 endpoint pair through the iroh relay alone ([`iroh`]), and a
//! session of the ssh contract through the ssh relay. The same parts run
//! against the daemon on the loopback and against the operator's relays.

// Each test binary uses a part of it.
#![allow(dead_code)]

pub mod iroh;
pub mod tailnet;

use std::net::SocketAddr;

use pod_relay_serve::conform::Verdict;
use tokio::io::AsyncWriteExt;

/// The line that the TCP target sends first: the ssh relay's conformance
/// reads the first bytes of a target, as of an sshd.
pub const GREETING: &[u8] = b"SSH-2.0-pod-bed\r\n";

/// The bytes that each pair sends to the target and reads back.
pub const ECHO_BYTES: usize = 64 * 1024;

/// The TCP target on 127.0.0.1: it sends [`GREETING`], then sends back each
/// byte that it reads.
pub async fn target() -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let at = listener.local_addr().expect("the address of the target");
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = tcp.into_split();
                if w.write_all(GREETING).await.is_err() {
                    return;
                }
                let _ = tokio::io::copy(&mut r, &mut w).await;
                let _ = w.shutdown().await;
            });
        }
    });
    at
}

/// Bytes of a known pattern, so that a mix-up of two streams shows.
pub fn pattern(len: usize, seed: u8) -> Vec<u8> {
    (0..len).map(|n| (n as u8).wrapping_mul(31).wrapping_add(seed)).collect()
}

/// The line of a part that a run of the bed prints: `bed: PART: VERDICT`,
/// with the words of a failure or of a part not seen.
pub fn say(part: &str, verdict: &Verdict) -> String {
    let line = match verdict {
        Verdict::Pass => format!("bed: {part}: pass"),
        Verdict::Fail(why) => format!("bed: {part}: fail: {why}"),
        Verdict::NotSeen(why) => format!("bed: {part}: not seen: {why}"),
    };
    eprintln!("{line}");
    line
}
