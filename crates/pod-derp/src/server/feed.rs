//! The rules of a feed of the node keys from a URL (the ts Worker's
//! `/v1/middleware/derp-keys`), sans-IO: the caller fetches, keeps the copy
//! on disk and gives the copy's age; this state says what each answer does
//! to the copy, what to say, and when to ask again.
//!
//! - A 200 is the list, in the format of a file of keys, also with no key:
//!   the Worker's allowlist is missing or malformed, and DERP refuses every
//!   node, as the Worker does. That case is a warning that names the
//!   `X-Allowlist-State`. The copy is written whole.
//! - A 304 to the ETag of the last 200 keeps the copy, and makes it fresh.
//! - Any other answer (503 when the Worker cannot read its list, 401, 403,
//!   429), a list that does not parse, or a failed fetch keeps the copy as
//!   it is; a `Retry-After` delays the next ask.
//! - The mtime of the copy is the time of the last good answer; DERP takes
//!   the copy for its grace after it ([`super::keys::Admission::Fetched`]),
//!   and admits nobody before the first answer.
//! - The bearer is read again for each ask, and never said.
//!
//! A line is said at the first answer, at each change of the count or the
//! state, at the first failure of a run of them, and at the end of the run.

use std::path::Path;
use std::time::Duration;

use pod_core::Event;
use zeroize::Zeroizing;

use super::event;
use super::keys::parse_keys;

/// How often the list is asked for.
pub const EVERY: Duration = Duration::from_secs(60);
/// How long DERP takes the copy after its last good answer: the Worker's
/// own grace.
pub const STALE: Duration = Duration::from_secs(30 * 86_400);
/// The largest list read: 64 KiB is about 900 keys.
pub const MOST: usize = 1 << 20;
/// The bound of one ask, its TLS and its answer.
pub const ASK_WAIT: Duration = Duration::from_secs(20);
/// The longest wait that a `Retry-After` asks for which is taken.
pub const RETRY_MOST: Duration = Duration::from_secs(600);
/// The longest ETag that is kept.
const TAG_MOST: usize = 256;

/// What one ask sends, beyond its bearer: the ETag of the copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    pub if_none_match: Option<String>,
}

impl Ask {
    /// The headers of the ask with `bearer`: a GET with no redirect, of
    /// [`MOST`] bytes at most, within [`ASK_WAIT`].
    pub fn headers(&self, bearer: &str) -> Vec<(&'static str, String)> {
        let mut out = vec![("Authorization", format!("Bearer {bearer}")), ("Accept", "text/plain".into())];
        if let Some(tag) = &self.if_none_match {
            out.push(("If-None-Match", tag.clone()));
        }
        out
    }
}

/// An answer of the URL, as the caller's client read it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Answer {
    pub status: u16,
    pub reason: String,
    /// Names in any case.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Answer {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }
}

/// What the caller does to the copy.
#[derive(Debug, PartialEq, Eq)]
pub enum Store<'a> {
    /// Write the list whole over the copy.
    Write(&'a [u8]),
    /// Set the copy's mtime to now: it is fresh.
    Touch,
}

/// What an answer gave: the line to say, if any, and the wait before the
/// next ask.
#[derive(Debug, PartialEq, Eq)]
pub struct Step {
    pub say: Option<Event>,
    pub wait: Duration,
}

enum Asked {
    Listed(usize, String),
    Same,
}

struct Failed {
    why: String,
    retry: Option<Duration>,
}

impl From<String> for Failed {
    fn from(why: String) -> Failed {
        Failed { why, retry: None }
    }
}

/// The state of a feed between its asks.
#[derive(Debug, Clone)]
pub struct Feed {
    /// The URL as the lines name it: its host alone, never its path.
    shown: String,
    stale: Duration,
    etag: Option<String>,
    /// The count and the state of the last list.
    held: Option<(usize, String)>,
    failing: bool,
}

impl Feed {
    /// A feed of the URL that lines name `shown`, whose copy DERP takes for
    /// `stale` ([`STALE`]).
    pub fn new(shown: impl Into<String>, stale: Duration) -> Feed {
        Feed { shown: shown.into(), stale, etag: None, held: None, failing: false }
    }

    /// The next ask: the ETag of the last 200 where the copy is there.
    pub fn ask(&self, copy_there: bool) -> Ask {
        Ask { if_none_match: self.etag.clone().filter(|_| copy_there) }
    }

    /// The answer of an ask (`Err`: the fetch failed, in words that name
    /// no path and no bearer), with the copy's age before it; `store` does
    /// what the answer asks of the copy.
    pub fn answer(
        &mut self,
        got: Result<Answer, String>,
        copy_age: Option<Duration>,
        store: &mut dyn FnMut(Store<'_>) -> Result<(), String>,
    ) -> Step {
        let mut step = Step { say: None, wait: EVERY };
        match self.take(got, store) {
            Ok(Asked::Listed(n, state)) => {
                let now = Some((n, state.clone()));
                if self.held != now || self.failing {
                    step.say = Some(self.listed_line(n, &state));
                }
                (self.held, self.failing) = (now, false);
            }
            Ok(Asked::Same) => {
                if self.failing {
                    let text = format!("DERP: the list of {} is the copy's again, kept fresh", self.shown);
                    step.say = Some(Event::info(event::LIST, text));
                }
                self.failing = false;
            }
            Err(failed) => {
                if !self.failing {
                    let text = format!("DERP: the list of {}: {}; {}", self.shown, failed.why, self.kept(copy_age));
                    step.say = Some(Event::warn(event::LIST, text));
                }
                self.failing = true;
                step.wait = failed.retry.map_or(EVERY, |asked| asked.clamp(EVERY, RETRY_MOST));
            }
        }
        step
    }

    fn take(
        &mut self,
        got: Result<Answer, String>,
        store: &mut dyn FnMut(Store<'_>) -> Result<(), String>,
    ) -> Result<Asked, Failed> {
        let answer = got?;
        match answer.status {
            200 => {}
            304 => {
                store(Store::Touch)?;
                return Ok(Asked::Same);
            }
            status => {
                let retry = answer.header("retry-after").and_then(|s| s.trim().parse().ok()).map(Duration::from_secs);
                let why = format!("HTTP {status} {}", pod_core::text::one_line(&answer.reason));
                return Err(Failed { why, retry });
            }
        }
        let state = state_of(answer.header("x-allowlist-state"));
        let etag = answer.header("etag").map(str::to_string).filter(|tag| tag.len() <= TAG_MOST);
        let text = std::str::from_utf8(&answer.body).map_err(|_| "the answer is not UTF-8".to_string())?;
        let keys = parse_keys(text).map_err(|why| format!("the answer: {why}"))?;
        store(Store::Write(text.as_bytes()))?;
        self.etag = etag;
        Ok(Asked::Listed(keys.len(), state))
    }

    /// What DERP reads while the URL fails: the copy, or nobody.
    fn kept(&self, copy_age: Option<Duration>) -> String {
        match copy_age {
            Some(age) if age <= self.stale => format!("the copy of {} min ago stays", age.as_secs() / 60),
            Some(_) => "the copy is past its grace, and DERP admits nobody".into(),
            None => "no copy yet, and DERP admits nobody".into(),
        }
    }

    /// The line of a list written: a warning where it holds no key, as DERP
    /// then refuses every node.
    fn listed_line(&self, n: usize, state: &str) -> Event {
        let shown = &self.shown;
        match n {
            0 => Event::warn(
                event::LIST,
                format!(
                    "DERP: warning: the list of {shown} holds no key (allowlist {state}): DERP refuses every \
                     node, as the deployment does"
                ),
            ),
            n => Event::info(event::LIST, format!("DERP: {n} node keys from {shown} (allowlist {state})")),
        }
    }

    /// `/health`'s `derp_list`: the state of the last list and its keys
    /// (`copy` and none before a list of this run), and the copy's age.
    pub fn health(&self, copy_age: Option<Duration>) -> serde_json::Value {
        let (state, keys) = match &self.held {
            Some((keys, state)) => (state.as_str(), Some(*keys)),
            None => ("copy", None),
        };
        serde_json::json!({ "state": state, "keys": keys, "age_s": copy_age.map(|a| a.as_secs()) })
    }
}

/// The state of a list as the Worker names it (`ok`, `missing`,
/// `malformed`): a short word of letters, else `unknown`; `ok` where the
/// answer names none.
pub fn state_of(header: Option<&str>) -> String {
    match header.map(str::trim) {
        None => "ok".into(),
        Some(word) if (1..=32).contains(&word.len()) && word.bytes().all(|b| b.is_ascii_alphabetic()) => {
            word.to_ascii_lowercase()
        }
        Some(_) => "unknown".into(),
    }
}

/// The bearer of `text` (a file's): its first line, trimmed.
pub fn bearer(text: &str) -> Result<Zeroizing<String>, String> {
    let token = Zeroizing::new(text.lines().next().unwrap_or_default().trim().to_string());
    if token.is_empty() || token.bytes().any(|b| b <= b' ' || b >= 0x7f) {
        return Err("no token, or a token with a space or a byte past ASCII".into());
    }
    Ok(token)
}

/// The largest file of a bearer.
const BEARER_MOST: u64 = 4096;

/// The bearer in the file at `path`, read now: a secret file, which only
/// its owner reads.
pub fn read_bearer(path: &Path) -> Result<Zeroizing<String>, String> {
    let bytes = Zeroizing::new(pod_core::files::read_secret(path, BEARER_MOST)?);
    let text = std::str::from_utf8(&bytes).map_err(|_| format!("{}: not UTF-8", path.display()))?;
    bearer(text).map_err(|why| format!("{}: {why}", path.display()))
}

#[cfg(test)]
#[path = "feed_tests.rs"]
mod tests;
