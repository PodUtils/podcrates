//! The private directory of the scratch files of one probe, and the report
//! of a scratch file that stays (PodUtils/podvm#762).
//!
//! A probe makes its device nodes and files in a new directory `pod-hostprobe-RANDOM`
//! (mode 0700) of the base directory, never in the base directory itself. Two
//! runs at once do not share a name. The directory goes on each path out,
//! also a panic (`Drop`). A failed unlink is a note in the row. The directory
//! with the file that stays is renamed `pod-hostprobe-stale-RANDOM`, and the
//! next probe of the same user finds it, names it, and makes no new node.

use super::*;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

/// The variable through which a probe child learns the base directory of
/// [`crate::Settings::scratch`]. The parent sets it from the settings alone.
pub const SCRATCH_VARIABLE: &str = "POD_HOSTPROBE_SCRATCH";

/// The base directory when the caller gives none.
const DEFAULT_BASE: &str = "/tmp";
const LIVE: &str = "pod-hostprobe";
const STALE: &str = "pod-hostprobe-stale";

pub(super) struct Scratch {
    dir: PathBuf,
    kept: bool,
}

impl Scratch {
    /// A new private directory in the base directory, or the skip that says
    /// why there is none: a stale directory of this user, a base that no
    /// child can read, or a directory that cannot be made.
    pub(super) fn new() -> Result<Scratch, Outcome> {
        let base = base()?;
        if let Some(old) = stale_in(&base, pod_core::files::euid()) {
            return Err(Outcome::skip(
                Some(sys::EEXIST),
                format!("{} stays from an earlier probe whose unlink failed; remove it and re-run", old.display()),
            ));
        }
        match pod_core::files::new_temp_dir(&base, LIVE) {
            Ok(dir) => Ok(Scratch { dir, kept: false }),
            Err(e) => {
                let errno = Errno(e.raw_os_error().unwrap_or(sys::EINVAL.0));
                Err(precondition(&format!("creating a directory in {}", base.display()), errno))
            }
        }
    }

    /// The path of the file `name` in this directory.
    pub(super) fn path(&self, name: &str) -> String {
        self.dir.join(name).to_string_lossy().into_owned()
    }

    /// Remove `path`. A failed unlink is a note in `out`, and the directory
    /// stays under a name that the next probe finds.
    pub(super) fn finish(&mut self, out: Outcome, path: &str) -> Outcome {
        self.finish_with(out, path, unscratch)
    }

    pub(super) fn finish_with(
        &mut self,
        out: Outcome,
        path: &str,
        unlink: impl FnOnce(&str) -> Result<(), Errno>,
    ) -> Outcome {
        let Err(e) = unlink(path) else { return out };
        let shown = match self.keep() {
            Some(stale) => stale.join(Path::new(path).file_name().unwrap_or_default()).to_string_lossy().into_owned(),
            None => path.to_string(),
        };
        with_note(out, stays(&shown, e))
    }

    /// Rename the directory to a stale name. `None` when it cannot move.
    fn keep(&mut self) -> Option<PathBuf> {
        let parent = self.dir.parent()?.to_path_buf();
        let (stale, ()) =
            pod_core::files::new_temp_with(&parent, STALE, "", |to| std::fs::rename(&self.dir, to)).ok()?;
        self.dir = stale.clone();
        self.kept = true;
        Some(stale)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        if !self.kept && std::fs::remove_dir(&self.dir).is_err() && self.dir.exists() {
            self.keep();
        }
    }
}

fn base() -> Result<PathBuf, Outcome> {
    match std::env::var_os(SCRATCH_VARIABLE) {
        None => Ok(PathBuf::from(DEFAULT_BASE)),
        Some(v) => match v.into_string() {
            Ok(p) if p.starts_with('/') => Ok(PathBuf::from(p)),
            _ => Err(Outcome::skip(
                None,
                "Settings::scratch is not an absolute path that a child can read, so the scratch file was not made",
            )),
        },
    }
}

/// A stale directory of the user `euid` in `base`.
pub(super) fn stale_in(base: &Path, euid: u32) -> Option<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(base)
        .ok()?
        .filter_map(Result::ok)
        .filter(|e| e.file_name().to_string_lossy().starts_with(&format!("{STALE}-")))
        .filter(|e| std::fs::symlink_metadata(e.path()).is_ok_and(|m| m.is_dir() && m.uid() == euid))
        .map(|e| e.path())
        .collect();
    found.sort();
    found.into_iter().next()
}

/// Unlink `path`. A path that is gone already is not a fault.
pub(super) fn unscratch(path: &str) -> Result<(), Errno> {
    match sys::unlink(&c(path)) {
        Ok(_) | Err(sys::ENOENT) => Ok(()),
        Err(e) => Err(e),
    }
}

/// The words for a scratch file that an unlink did not remove.
pub(super) fn stays(path: &str, e: Errno) -> String {
    format!("{path} stays: unlink failed with {} ({})", e.name(), e.0)
}

/// `out` with `note` added to its reason. The verdict does not change: the
/// probe measured its call, and the file that stays is a second fact.
pub(super) fn with_note(mut out: Outcome, note: String) -> Outcome {
    if out.reason.is_empty() {
        out.reason = note;
    } else {
        out.reason = format!("{}; {note}", out.reason);
    }
    out
}

/// `out` after the unlink of `path`, with the note of a failed unlink.
pub(super) fn finish_path(out: Outcome, path: &str) -> Outcome {
    match unscratch(path) {
        Ok(()) => out,
        Err(e) => with_note(out, stays(path, e)),
    }
}

#[cfg(test)]
mod tests;
