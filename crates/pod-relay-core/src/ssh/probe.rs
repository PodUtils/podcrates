//! The probes of a stream, sans-IO: what a path does to a stream, which a
//! doctor of a client asks. `GET /v1/probe/drip` is an answer whose bytes go
//! out at timed moments; `POST /v1/probe/anything` is a body read as it
//! comes, answered with when each part of it came. Their paths and queries
//! are go-httpbin's `/drip` and `/anything` under `/v1/probe`, so that a
//! doctor asks either server alike (`go-httpbin -prefix /v1/probe`). Their
//! limits are in `/relays.json` ([`limits`]), so that a client tells a cut of
//! the path from the server's own.
//!
//! This module reads the query, holds the parts of a body and counts the
//! probes that run; the server writes the bytes at their moments.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use serde_json::{Value, json};

/// The paths, under this prefix; `routes::probe_serves` matches them.
pub const PREFIX: &str = "/v1/probe";
pub const DRIP: &str = "/v1/probe/drip";
pub const ANYTHING: &str = "/v1/probe/anything";
/// The longest drip: its delay and its bytes' times together.
pub const DRIP_MAX: Duration = Duration::from_secs(600);
/// The most bytes of a drip.
pub const DRIP_MAX_BYTES: u64 = 64 * 1024;
/// The largest body that `/anything` takes; a larger one gets `413`.
pub const BODY_MAX: u64 = 8 << 20;
/// How long the next bytes of a body may take.
pub const BODY_WAIT: Duration = Duration::from_secs(60);
/// The probes that run together; past them, `503`.
pub const MOST_AT_ONCE: usize = 16;
/// A read within this of the one before is the same part of a body.
pub const SAME_PART: Duration = Duration::from_millis(50);
/// The parts that an answer names, at most; later reads join the last.
pub const PARTS_SHOWN: usize = 64;
/// How long a refused body is read and dropped: an answer written before
/// the body ended is lost to a reset when the rest of it stays unread.
pub const DRAIN_WAIT: Duration = Duration::from_secs(5);
/// What a drip sends, as go-httpbin's does.
pub const DRIP_BYTE: &[u8] = b"*";

/// The limits of the probes, for `/relays.json`: what the server does
/// itself, so that what a client meets below them is the path's.
pub fn limits() -> Value {
    let drip_ms = DRIP_MAX.as_millis() as u64;
    json!({
        "paths": [DRIP, ANYTHING],
        "drip_max_ms": drip_ms,
        "drip_max_bytes": DRIP_MAX_BYTES,
        "body_max_bytes": BODY_MAX,
        // A body is read as it comes, and each part's time is said.
        "body": "streamed",
        "quiet_max_ms": drip_ms,
        "at_once": MOST_AT_ONCE,
    })
}

/// One of the probes that run, given back to its count when it is dropped.
#[derive(Debug)]
pub struct Turn(&'static AtomicUsize);

impl Turn {
    /// A turn of `count`, unless `most` run already.
    pub fn take(count: &'static AtomicUsize, most: usize) -> Option<Turn> {
        let mut now = count.load(Ordering::Relaxed);
        loop {
            if now >= most {
                return None;
            }
            match count.compare_exchange_weak(now, now + 1, Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => return Some(Turn(count)),
                Err(seen) => now = seen,
            }
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// What a request of a probe asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// `GET /v1/probe/drip`.
    Drip,
    /// `POST` or `PUT` of `/v1/probe/anything`.
    Anything,
    /// Another method: `405` with the method of [`Asked::Wrong::allow`].
    Wrong { allow: &'static str },
}

/// The probe of `method` at `path`.
pub fn asked(method: &str, path: &str) -> Asked {
    match (method, path) {
        ("GET", DRIP) => Asked::Drip,
        ("POST" | "PUT", ANYTHING) => Asked::Anything,
        (_, path) => Asked::Wrong { allow: if path.ends_with("/drip") { "GET" } else { "POST" } },
    }
}

/// What a drip asks: go-httpbin's query of `/drip`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Drip {
    /// From the first byte to the last.
    pub duration: Duration,
    /// Before the head.
    pub delay: Duration,
    pub bytes: u64,
    pub code: u16,
}

/// The drip of a request's target: `duration` (2 s), `delay` (2 s),
/// `numbytes` (10) and `code` (200), go-httpbin's names and defaults; `Err`
/// says which value is wrong.
pub fn drip_of(target: &str) -> Result<Drip, String> {
    let time = |key: &str, default: Duration| match query(target, key) {
        None => Ok(default),
        Some(text) => parse_duration(text)
            .ok_or_else(|| format!("{key}={text}: a number of seconds, or a time such as 2s or 500ms")),
    };
    let duration = time("duration", Duration::from_secs(2))?;
    let delay = time("delay", Duration::from_secs(2))?;
    let both = duration.checked_add(delay).filter(|both| *both <= DRIP_MAX);
    if both.is_none() {
        return Err(format!("duration and delay take {} s at most together", DRIP_MAX.as_secs()));
    }
    let bytes = match query(target, "numbytes") {
        None => 10,
        Some(text) => text
            .parse::<u64>()
            .ok()
            .filter(|n| (1..=DRIP_MAX_BYTES).contains(n))
            .ok_or_else(|| format!("numbytes={text}: 1 to {DRIP_MAX_BYTES}"))?,
    };
    let code = match query(target, "code") {
        None => 200,
        Some(text) => text
            .parse::<u16>()
            .ok()
            .filter(|c| (200..=599).contains(c))
            .ok_or_else(|| format!("code={text}: a status from 200 to 599"))?,
    };
    Ok(Drip { duration, delay, bytes, code })
}

/// The value of `key` in the query of `target`.
fn query<'a>(target: &'a str, key: &str) -> Option<&'a str> {
    let (_, query) = target.split_once('?')?;
    query.split('&').find_map(|pair| pair.strip_prefix(key)?.strip_prefix('='))
}

/// A time as go-httpbin reads one: a number of seconds (`2.5`), or Go's
/// form (`1500ms`, `2s`, `1m30s`).
pub fn parse_duration(text: &str) -> Option<Duration> {
    // Past this, a time is no probe's, and `from_secs_f64` would panic.
    const MOST: f64 = 1e9;
    if let Ok(secs) = text.parse::<f64>() {
        return (secs.is_finite() && (0.0..=MOST).contains(&secs)).then(|| Duration::from_secs_f64(secs));
    }
    let (mut rest, mut total) = (text, Duration::ZERO);
    if rest.is_empty() {
        return None;
    }
    while !rest.is_empty() {
        let digits = rest.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(rest.len());
        let (number, after) = rest.split_at(digits);
        let value: f64 = number.parse().ok()?;
        let unit = after.find(|c: char| c.is_ascii_digit() || c == '.').unwrap_or(after.len());
        let (unit, next) = after.split_at(unit);
        let scale = match unit {
            "ns" => 1e-9,
            "us" | "\u{b5}s" | "\u{3bc}s" => 1e-6,
            "ms" => 1e-3,
            "s" => 1.0,
            "m" => 60.0,
            "h" => 3600.0,
            _ => return None,
        };
        let secs = value * scale;
        if !secs.is_finite() || !(0.0..=MOST).contains(&secs) {
            return None;
        }
        total = total.checked_add(Duration::from_secs_f64(secs))?;
        rest = next;
    }
    Some(total)
}

/// The pause after each byte but the last, as go-httpbin's: the duration
/// over the gaps, rounded up, so that the last byte goes at its end.
pub fn pause_of(duration: Duration, bytes: u64) -> Duration {
    if bytes <= 1 {
        return duration;
    }
    let nanos = duration.as_nanos().div_ceil(u128::from(bytes - 1));
    Duration::from_nanos(u64::try_from(nanos).unwrap_or(u64::MAX))
}

/// The moment of the byte `n` of a drip of `pause`, from its first byte:
/// each byte at its own moment, so that a late write does not move the
/// ones after it.
pub fn moment(pause: Duration, n: u64, duration: Duration) -> Duration {
    u32::try_from(n).ok().and_then(|n| pause.checked_mul(n)).unwrap_or(duration)
}

/// The head of a drip's answer of `code` with `bytes` of body. `reason` is
/// the phrase of the status.
pub fn drip_head(drip: &Drip, reason: &str) -> String {
    format!(
        "HTTP/1.1 {} {reason}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\
         Cache-Control: no-store\r\nConnection: close\r\n\r\n",
        drip.code, drip.bytes
    )
}

/// The parts of a body as they came: reads less than [`SAME_PART`] apart
/// are one part.
#[derive(Debug, Default)]
pub struct Parts(Vec<Part>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Part {
    /// When its first read and its last came, from the request's head.
    pub from: Duration,
    pub to: Duration,
    pub bytes: u64,
}

impl Parts {
    pub fn add(&mut self, at: Duration, bytes: u64) {
        let full = self.0.len() >= PARTS_SHOWN;
        if let Some(last) = self.0.last_mut()
            && (full || at.saturating_sub(last.to) <= SAME_PART)
        {
            last.to = at;
            last.bytes += bytes;
            return;
        }
        self.0.push(Part { from: at, to: at, bytes });
    }

    pub fn parts(&self) -> &[Part] {
        &self.0
    }

    pub fn json(&self) -> Value {
        let ms = |d: Duration| d.as_millis() as u64;
        let parts: Vec<Value> =
            self.0.iter().map(|p| json!({ "from_ms": ms(p.from), "to_ms": ms(p.to), "bytes": p.bytes })).collect();
        Value::Array(parts)
    }
}

/// The length of the body of `/anything`, from its `Content-Length` and
/// its `Transfer-Encoding`: `Err` holds the status and the words of the
/// refusal (`411` with no length, `413` past [`BODY_MAX`]).
pub fn body_length(length: Option<&str>, transfer_encoding: bool) -> Result<u64, (u16, String)> {
    let length = length.and_then(|l| l.trim().parse::<u64>().ok());
    let Some(length) = length.filter(|_| !transfer_encoding) else {
        return Err((411, format!("{ANYTHING}: a body with its Content-Length")));
    };
    if length > BODY_MAX {
        return Err((413, format!("{ANYTHING}: a body of {BODY_MAX} bytes at most")));
    }
    Ok(length)
}

/// The answer of `/anything`: `{"bytes": N, "parts": [{"from_ms", "to_ms",
/// "bytes"}, ...]}`, the times from the end of the head.
pub fn answered(bytes: u64, parts: &Parts) -> Value {
    json!({ "bytes": bytes, "parts": parts.json() })
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
