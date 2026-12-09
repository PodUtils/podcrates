//! The role's side of the HTTP road's sessions, sans-IO: the bounds that
//! `/relays.json` names in `limits.http`, the answer of an open, the id and
//! the key of a session, and the state of a session beside its window up
//! ([`Flow`]): the target's bytes that no request acknowledged, the end, the
//! bytes that the cap lets through, and what the limits say. The window up
//! is `pod-relay`'s (`http_road::window::Up`), which the client's crate
//! reads too, so that both sides keep the invariants 6 to 10 of the wire in
//! one place. The caller gives each time as milliseconds of its own
//! monotonic clock.

use std::collections::VecDeque;

use base64::Engine as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::routes::path;

/// The batches up that the role holds for a target that has not taken them.
pub const WINDOW: usize = 8;
/// The target's bytes that the role holds until a request acknowledges
/// them; the target is read no further until one does.
pub const DOWN_WINDOW: usize = 2 << 20;
/// How long a batch waits for room in the window before its refusal `full`.
pub const HOLD_MS: u64 = 10_000;
/// A session with no request for this long ends: its client is gone.
pub const ABSENT_MS: u64 = 60_000;
/// How long an ended session still answers with its end.
pub const KEPT_ENDED_MS: u64 = 60_000;
/// The sessions of the road at once, of each form; past them, `503`.
pub const MOST: usize = 256;
/// The bytes of a session's id and of its key, drawn by the caller.
pub const DRAWN: usize = 16 + 32;

/// The bounds of the wire that the client's crate holds: the largest batch
/// up that the role takes, the largest answer down, and the longest wait of
/// a request down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Wire {
    pub batch_max: usize,
    pub down_max: usize,
    pub wait_max_ms: u64,
}

/// `limits.http` of `/relays.json`: the road's paths and forms, the bounds
/// of the open's answer, and the role's windows and waits, which a client
/// otherwise learns only by meeting them (a `503 full`, a `1001 client
/// gone`).
pub fn limits(wire: &Wire) -> Value {
    json!({
        "paths": [path::HTTP_OPEN, path::HTTP_SESSION, path::HTTP_ONE],
        "forms": ["split", "serial", "one"],
        // A link of the resumable layer in each form, where a way refuses
        // the upgrade of `/v1/layer/`.
        "layer_paths": [path::HTTP_OPEN_LAYER, path::HTTP_ONE_LAYER],
        "batch_max_bytes": wire.batch_max,
        "window_batches": WINDOW,
        "hold_ms": HOLD_MS,
        "down_window_bytes": DOWN_WINDOW,
        "down_max_bytes": wire.down_max,
        "wait_max_ms": wire.wait_max_ms,
        "absent_ms": ABSENT_MS,
        "kept_ended_ms": KEPT_ENDED_MS,
        "sessions_max": MOST,
    })
}

/// The answer of an open: the session's id, its key, and the bounds of the
/// split and serial forms.
pub fn opened(id: &str, key: &str, wire: &Wire) -> Value {
    json!({
        "session": id,
        "key": key,
        "batch_max": wire.batch_max,
        "wait_max_ms": wire.wait_max_ms,
        "down_max": wire.down_max,
        "forms": ["split", "serial"],
    })
}

/// The id (32 hex digits) and the key (43 bytes of URL-safe base64) of a
/// new session, from [`DRAWN`] random bytes of the caller.
pub fn drawn(random: &[u8; DRAWN]) -> (String, String) {
    let id = random[..16].iter().map(|b| format!("{b:02x}")).collect();
    let key = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&random[16..]);
    (id, key)
}

/// The digest of a key, which the role keeps in place of the key.
pub fn digest(key: &str) -> [u8; 32] {
    Sha256::digest(key.as_bytes()).into()
}

/// Equal in constant time: a digest's first bytes are not given away.
pub fn same(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The total of a request's last batch: none for another batch, and `Err`
/// with the words of the refusal for a last batch that names none
/// (invariant 9).
pub fn total_of(fin: bool, total: Option<u64>) -> Result<Option<u64>, &'static str> {
    match (fin, total) {
        (false, _) => Ok(None),
        (true, Some(total)) => Ok(Some(total)),
        (true, None) => Err("http: a last batch takes total=BYTES"),
    }
}

/// One chunk of a body in chunks: its size in hex, its bytes, CRLF.
pub fn chunk(bytes: &[u8]) -> Vec<u8> {
    let mut out = format!("{:x}\r\n", bytes.len()).into_bytes();
    out.extend_from_slice(bytes);
    out.extend_from_slice(b"\r\n");
    out
}

/// The size of a chunk from its line, its extensions cut off.
pub fn chunk_size(line: &str) -> Result<u64, String> {
    let hex = line.split(';').next().unwrap_or_default().trim();
    u64::from_str_radix(hex, 16).map_err(|_| format!("a chunk's size {hex:?}"))
}

/// The limits of a session of the road: the forward road's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bounds {
    /// No payload either way for this long ends a session.
    pub idle_ms: u64,
    pub session_ms: u64,
    /// Payload bytes, both ways together.
    pub bytes: u64,
}

/// Whether the bytes from an offset are there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ready {
    Bytes,
    /// None within the wait, or a newer answer took over.
    Nothing,
    /// The target ended, and each of its bytes is before the offset.
    Done,
    Ended,
}

/// What the limits say of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Watch {
    Go,
    /// The session ends with this code and reason.
    End(u16, &'static str),
    /// The session ended long enough ago: the table forgets it.
    Forget,
}

/// A session's state beside its window up.
#[derive(Debug, Clone)]
pub struct Flow {
    /// The batches that the target took: `X-Ack`.
    pub written: u64,
    /// The offset of the first byte of `down`.
    base: u64,
    down: VecDeque<u8>,
    /// The target's stream ended.
    pub target_ended: bool,
    ended: Option<(u16, String)>,
    ended_ms: Option<u64>,
    /// An answer told the client of the end (`410`).
    told: bool,
    /// Payload bytes, both ways together.
    moved: u64,
    /// The last payload either way, and the last request.
    heard_ms: u64,
    asked_ms: u64,
    /// The newest answer down: an older one ends.
    generation: u64,
}

impl Flow {
    /// A new session at `now_ms`.
    pub fn new(now_ms: u64) -> Flow {
        Flow {
            written: 0,
            base: 0,
            down: VecDeque::new(),
            target_ended: false,
            ended: None,
            ended_ms: None,
            told: false,
            moved: 0,
            heard_ms: now_ms,
            asked_ms: now_ms,
            generation: 0,
        }
    }

    /// End the session with `code` and `why` at `now_ms`: true when it ended
    /// now, false when it had ended before.
    pub fn end(&mut self, code: u16, why: String, now_ms: u64) -> bool {
        if self.ended.is_some() {
            return false;
        }
        self.ended = Some((code, why));
        self.ended_ms = Some(now_ms);
        true
    }

    pub fn ended(&self) -> Option<&(u16, String)> {
        self.ended.as_ref()
    }

    /// An answer tells the client of the end, once the session ended.
    pub fn tell(&mut self) {
        self.told = self.ended.is_some();
    }

    /// Whether an answer told the client of the end: a planned stop waits
    /// for it.
    pub fn told(&self) -> bool {
        self.told
    }

    /// The target's bytes that the role took for the client: `X-Total` at a
    /// clean end, which the client holds to the bytes that came.
    pub fn down_total(&self) -> u64 {
        self.base + self.down.len() as u64
    }

    /// An answer down begins: the newest, which ends each older one.
    pub fn newest(&mut self) -> u64 {
        self.generation += 1;
        self.generation
    }

    /// The client asked at `now_ms`: its bytes down go on.
    pub fn asked(&mut self, now_ms: u64) {
        self.asked_ms = now_ms;
    }

    /// Each byte before `at` came: they are forgotten, and the target may
    /// send more. `Err` for an offset that the role never sent, or one
    /// before what the client said it had.
    pub fn ack(&mut self, at: u64) -> Result<(), String> {
        let end = self.down_total();
        if at < self.base {
            return Err(format!("http: the offset {at} is before {}, which came", self.base));
        }
        if at > end {
            return Err(format!("http: the offset {at} is past {end}, the bytes sent"));
        }
        self.down.drain(..(at - self.base) as usize);
        self.base = at;
        Ok(())
    }

    /// A copy of `most` bytes at most from the offset `from`: none when no
    /// byte is there yet.
    pub fn take_from(&self, from: u64, most: usize) -> Vec<u8> {
        if from < self.base || from >= self.down_total() {
            return Vec::new();
        }
        copy_out(&self.down, (from - self.base) as usize, most)
    }

    /// What an answer of `generation` finds from the offset `from` now;
    /// `None`: nothing yet, so it waits. Bytes that the client is due go
    /// before the session's end: the byte cap ends a session at once, and
    /// the bytes under the cap are still the client's.
    pub fn ready(&self, from: u64, generation: Option<u64>) -> Option<Ready> {
        if generation.is_some_and(|g| g != self.generation) {
            Some(Ready::Nothing)
        } else if self.down_total() > from {
            Some(Ready::Bytes)
        } else if self.ended.is_some() {
            Some(Ready::Ended)
        } else if self.target_ended {
            Some(Ready::Done)
        } else {
            None
        }
    }

    /// Whether the target may be read: the session goes on and its bytes
    /// down fit the window. `None` once it ended.
    pub fn room(&self) -> Option<bool> {
        self.ended.is_none().then_some(self.down.len() < DOWN_WINDOW)
    }

    /// Of `n` bytes moved either way at `now_ms`, the ones that the cap
    /// `cap` still lets through, counted.
    pub fn charge(&mut self, n: usize, cap: u64, now_ms: u64) -> usize {
        let take = (n as u64).min(cap.saturating_sub(self.moved)) as usize;
        self.moved += take as u64;
        if n > 0 {
            self.heard_ms = now_ms;
        }
        take
    }

    /// The target's `bytes`, counted by [`Flow::charge`] before, for the
    /// client.
    pub fn push_down(&mut self, bytes: &[u8]) {
        self.down.extend(bytes);
    }

    /// What the limits `bounds` say at `now_ms` of a session that started
    /// at `started_ms`: its idle time, its time, its bytes, its client's
    /// absence; once it ended and said so for [`KEPT_ENDED_MS`], the table
    /// forgets it.
    pub fn watch(&self, now_ms: u64, started_ms: u64, bounds: &Bounds) -> Watch {
        let since = |at: u64| now_ms.saturating_sub(at);
        match self.ended_ms {
            Some(at) if since(at) >= KEPT_ENDED_MS => Watch::Forget,
            Some(_) => Watch::Go,
            None if since(self.heard_ms) >= bounds.idle_ms => Watch::End(1001, "idle timeout"),
            None if since(started_ms) >= bounds.session_ms => Watch::End(1001, "session time cap"),
            None if self.moved >= bounds.bytes => Watch::End(1009, "session byte cap"),
            None if since(self.asked_ms) >= ABSENT_MS => Watch::End(1001, "client gone"),
            None => Watch::Go,
        }
    }
}

/// `most` bytes at most of `down` from `from`, which is inside it.
fn copy_out(down: &VecDeque<u8>, from: usize, most: usize) -> Vec<u8> {
    let (a, b) = down.as_slices();
    let end = from.saturating_add(most).min(down.len());
    let mut out = Vec::with_capacity(end.saturating_sub(from));
    if from < a.len() {
        out.extend_from_slice(&a[from..end.min(a.len())]);
    }
    if end > a.len() {
        out.extend_from_slice(&b[from.saturating_sub(a.len())..end - a.len()]);
    }
    out
}

#[cfg(test)]
#[path = "http_road_tests.rs"]
mod tests;
