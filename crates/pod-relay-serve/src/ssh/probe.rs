//! The probes of a stream on a socket: `GET /v1/probe/drip` writes its
//! bytes at their moments, and `POST /v1/probe/anything` reads a body as it
//! comes and answers with when each part came. The query, the parts and the
//! limits are `pod_relay_core::ssh::probe`'s.
//!
//! They need no token: they dial nothing and keep nothing of a body. At most
//! [`MOST_AT_ONCE`] run together in a process, and each has a bound on its
//! time.

use std::sync::atomic::AtomicUsize;

use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::ssh::probe::{
    ANYTHING, Asked, BODY_WAIT, DRAIN_WAIT, DRIP, DRIP_BYTE, MOST_AT_ONCE, Parts, Turn, answered, body_length,
    drip_head, drip_of, moment, pause_of,
};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::time::Instant;

use super::docs;

/// The probes that run now.
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// Serve the probe of `head` on `stream`, then end the connection.
pub async fn request<S>(mut stream: S, head: Request, pending: Vec<u8>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    let Some(_turn) = Turn::take(&RUNNING, MOST_AT_ONCE) else {
        let why = format!("{path}: {MOST_AT_ONCE} probes run already; ask again later");
        let reply = refusal(503, &why, &[("Retry-After", "10")]);
        return refuse(&mut stream, &head, pending.len(), reply).await;
    };
    match pod_relay_core::ssh::probe::asked(&head.method, &path) {
        Asked::Drip => drip(&mut stream, &head).await,
        Asked::Anything => anything(&mut stream, &head, pending).await,
        Asked::Wrong { allow } => {
            let reply = refusal(405, &format!("{path}: not {}, but {allow}", head.method), &[("Allow", allow)]);
            refuse(&mut stream, &head, pending.len(), reply).await
        }
    }
}

/// `GET /v1/probe/drip`: after `delay`, the head with the drip's length,
/// then its bytes one at a time, the first at once and the last at
/// `duration`, each written and flushed at its own moment.
async fn drip<S: AsyncWrite + Unpin>(stream: &mut S, head: &Request) {
    let asked = match drip_of(&head.target) {
        Ok(asked) => asked,
        Err(why) => return answer(stream, refusal(400, &format!("{DRIP}: {why}"), &[])).await,
    };
    tokio::time::sleep(asked.delay).await;
    // The phrase of 200 of `reason` is a CONNECT's.
    let phrase = if asked.code == 200 { "OK" } else { pod_core::http1::reason(asked.code) };
    if stream.write_all(drip_head(&asked, phrase).as_bytes()).await.is_err() {
        return;
    }
    let pause = pause_of(asked.duration, asked.bytes);
    let started = Instant::now();
    for n in 0..asked.bytes {
        tokio::time::sleep_until(started + moment(pause, n, asked.duration)).await;
        if stream.write_all(DRIP_BYTE).await.is_err() || stream.flush().await.is_err() {
            return;
        }
    }
    let _ = stream.shutdown().await;
}

/// `POST /v1/probe/anything`: a body of its `Content-Length`, read as it
/// comes and dropped, answered with its length and its parts, the times
/// from the end of the head.
async fn anything<S>(stream: &mut S, head: &Request, pending: Vec<u8>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let came = Instant::now();
    let length = match body_length(head.header("content-length"), head.header("transfer-encoding").is_some()) {
        Ok(length) => length,
        Err((status, why)) => return refuse(stream, head, pending.len(), refusal(status, &why, &[])).await,
    };
    let mut parts = Parts::default();
    let mut got = (pending.len() as u64).min(length);
    if got > 0 {
        parts.add(std::time::Duration::ZERO, got);
    }
    let mut buf = vec![0u8; 64 * 1024];
    while got < length {
        match tokio::time::timeout(BODY_WAIT, stream.read(&mut buf)).await {
            Ok(Ok(n)) if n > 0 => {
                let n = (n as u64).min(length - got);
                got += n;
                parts.add(came.elapsed(), n);
            }
            // The client left: nobody to answer.
            Ok(_) => return,
            Err(_) => {
                let why = format!("{ANYTHING}: no byte of the body for {} s", BODY_WAIT.as_secs());
                return answer(stream, refusal(408, &why, &[])).await;
            }
        }
    }
    answer(stream, docs::json(&answered(got, &parts))).await;
}

/// Write `reply` to a request that may have a body, then read and drop what
/// is left of the body for [`DRAIN_WAIT`] at most, so that the client reads
/// the refusal before the end of the connection.
async fn refuse<S>(stream: &mut S, head: &Request, pending: usize, reply: Vec<u8>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if stream.write_all(&reply).await.is_err() || stream.flush().await.is_err() {
        return;
    }
    let length = head.header("content-length").and_then(|l| l.trim().parse::<u64>().ok()).unwrap_or(0);
    let mut left = length.saturating_sub(pending as u64);
    let mut buf = vec![0u8; 64 * 1024];
    let drain = async {
        while left > 0 {
            match stream.read(&mut buf).await {
                Ok(n) if n > 0 => left = left.saturating_sub(n as u64),
                _ => break,
            }
        }
    };
    let _ = tokio::time::timeout(DRAIN_WAIT, drain).await;
    let _ = stream.shutdown().await;
}

/// Write `reply`, then end the connection.
async fn answer<S: AsyncWrite + Unpin>(stream: &mut S, reply: Vec<u8>) {
    let _ = stream.write_all(&reply).await;
    let _ = stream.shutdown().await;
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
