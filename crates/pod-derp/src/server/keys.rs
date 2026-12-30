//! The node keys that DERP admits: a list, one key a line (a DERP key, or
//! the Ed25519 key of a member of the net), from a file that
//! its owner edits or from a copy that a feed keeps ([`super::feed`]). The
//! list is read again at each login, so a key added goes in with no
//! restart. A copy of a feed admits nobody until the first good answer, and
//! nobody when its last good answer is older than its grace: the mtime of
//! the copy is the time of that answer.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::frame::KEY;
use crate::key::Key;

/// What the server admits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// Each node key, as derper with no `--verify-clients`.
    Open,
    /// The keys of a file that its owner edits.
    File(PathBuf),
    /// The keys of a copy that a feed writes, for `stale` after its last
    /// good answer.
    Fetched { file: PathBuf, stale: Duration },
}

impl Admission {
    /// Whether it admits `key` at `now`, the file read now; `Err` with why
    /// it admits nobody (a file that cannot be read, a stale copy).
    pub fn admits(&self, key: &Key, now: SystemTime) -> Result<bool, String> {
        match self {
            Admission::Open => Ok(true),
            Admission::File(file) => Ok(read_keys(file)?.contains(key)),
            Admission::Fetched { file, stale } => {
                fresh(file, copy_age(file, now), *stale)?;
                Ok(read_keys(file)?.contains(key))
            }
        }
    }

    /// Whether it admits a key at `now` at all (`/health`'s `roads.derp`).
    pub fn ready(&self, now: SystemTime) -> bool {
        match self {
            Admission::Open => true,
            Admission::File(file) => read_keys(file).is_ok(),
            Admission::Fetched { file, stale } => {
                fresh(file, copy_age(file, now), *stale).is_ok() && read_keys(file).is_ok()
            }
        }
    }

    /// The file of the list, in words.
    pub fn file(&self) -> String {
        match self {
            Admission::Open => "no list".into(),
            Admission::File(file) | Admission::Fetched { file, .. } => file.display().to_string(),
        }
    }
}

/// The age of the copy at `file` at `now`: none where it is not there.
pub fn copy_age(file: &Path, now: SystemTime) -> Option<Duration> {
    let written = std::fs::metadata(file).and_then(|m| m.modified()).ok()?;
    Some(now.duration_since(written).unwrap_or_default())
}

/// `Err` where a copy of `age` admits nobody: none yet, or past `stale`.
pub fn fresh(file: &Path, age: Option<Duration>, stale: Duration) -> Result<(), String> {
    let Some(age) = age else {
        return Err(format!("{}: no list of node keys was fetched yet", file.display()));
    };
    if age > stale {
        let days = |d: Duration| d.as_secs() / 86_400;
        return Err(format!(
            "{}: the list of node keys was fetched {} days ago, past its {} days",
            file.display(),
            days(age),
            days(stale)
        ));
    }
    Ok(())
}

/// The keys of a list: one a line, `nodekey:HEX` as `tailscale status`
/// writes one, the 64 hex digits alone, or a member's Ed25519 key as
/// OpenSSH's public line (`ssh-ed25519 BASE64`, then an optional comment),
/// which admits the DERP key of that member's node ([`Key::of_member`]); a
/// blank line and a line that starts with `#` are none. A line that is no
/// key is an error that names it, so that a typing slip admits nobody
/// silently.
pub fn parse_keys(text: &str) -> Result<Vec<Key>, String> {
    let mut keys = Vec::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if line.starts_with(pod_identity::OPENSSH_TYPE) {
            let member = pod_identity::PublicKey::from_openssh(line).and_then(|k| Key::of_member(&k));
            keys.push(member.ok_or_else(|| format!("line {}: not an Ed25519 key of a member", n + 1))?);
            continue;
        }
        let hex = line.strip_prefix("nodekey:").unwrap_or(line);
        keys.push(key_of(hex).ok_or_else(|| {
            format!("line {}: not a node key (nodekey: and 64 hex digits, or ssh-ed25519 and a key)", n + 1)
        })?);
    }
    Ok(keys)
}

fn key_of(hex: &str) -> Option<Key> {
    if hex.len() != 2 * KEY || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut raw = [0u8; KEY];
    for (i, byte) in raw.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(Key(raw))
}

/// Read a regular file of node keys up to 4 MiB.
pub fn read_keys(path: &Path) -> Result<Vec<Key>, String> {
    let text = pod_core::files::read_public_text(path, 4 << 20)
        .map_err(|e| format!("{}: {}", path.display(), pod_core::text::file_words(path, &e)))?;
    parse_keys(&text).map_err(|why| format!("{}: {why}", path.display()))
}

/// Write `bytes` to `file` whole: a new file beside it, synced and
/// renamed over it, so that a login never reads half a list.
pub fn write_whole(file: &Path, bytes: &[u8]) -> Result<(), String> {
    pod_core::files::replace(file, bytes, pod_core::files::Mode::Keep).map(drop).map_err(|e| e.to_string())
}

/// The copy's time of the last good answer, now: a 304 says it holds.
pub fn touch(file: &Path) -> Result<(), String> {
    let said = |e: std::io::Error| format!("{}: {e}", file.display());
    let opened = std::fs::OpenOptions::new().write(true).open(file).map_err(said)?;
    opened.set_modified(SystemTime::now()).map_err(said)
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
