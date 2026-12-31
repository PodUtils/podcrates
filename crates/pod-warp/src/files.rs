//! The files of a WARP identity: the check of the owner and of the mode,
//! the write of a private file, and the lock of a registration. The crate
//! chooses no path: each path is the caller's.

use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};

/// The consent of the caller to read an identity that another user owns
/// (PodUtils/podnet#413, ask 9; podnet's `PODNET_FOREIGN_IDENTITY=allow`).
/// The caller gives [`Foreign::Allow`] only for a path that the user named:
/// never for a default path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Foreign {
    /// Refuse a file of another user: a `Permission` failure (exit 71).
    #[default]
    Refuse,
    /// Read a file of another user. The check of the mode stays, and the
    /// crate writes nothing to that file.
    Allow,
}

/// The user of this process.
#[cfg(unix)]
pub fn this_uid() -> u32 {
    // SAFETY: geteuid has no precondition and cannot fail.
    unsafe { libc::geteuid() }
}

/// Refuse `path` when it is a directory, when its owner is another user
/// (with no consent), or when its group or other users may read or write
/// it: on Unix by its owner and its mode, on Windows by its owner and its
/// access list. True when the owner is another user and the caller allowed
/// it.
pub fn check_private(path: &Path, foreign: Foreign) -> Result<bool, Failure> {
    #[cfg(unix)]
    {
        check_private_as(path, this_uid(), foreign)
    }
    #[cfg(not(unix))]
    {
        // Windows gives no open of a directory for reading.
        let meta = std::fs::metadata(path).map_err(|e| read_failure(path, e))?;
        if meta.is_dir() {
            return Err(directory(path));
        }
        let file = std::fs::File::open(path).map_err(|e| read_failure(path, e))?;
        check_open(path, &file, &meta, foreign)
    }
}

fn read_failure(path: &Path, e: std::io::Error) -> Failure {
    let text = format!("reading the WARP identity from {}", path.display());
    Failure::caused(Stage::Warp, Class::of_io(e.kind()), text, e)
}

pub(crate) fn directory(path: &Path) -> Failure {
    let text = format!("{} is a directory; give the identity file", path.display());
    Failure::new(Stage::Warp, Class::Usage, text)
}

/// [`check_private`] for the user `uid`. An owner that is another user
/// with no consent, and a mode that lets other users in, are a
/// `Permission` failure (exit 71), as `man exit-status` of podnet says
/// (PodUtils/podnet#800): no registration follows it.
#[cfg(unix)]
pub(crate) fn check_private_as(path: &Path, uid: u32, foreign: Foreign) -> Result<bool, Failure> {
    let meta = std::fs::metadata(path).map_err(|e| read_failure(path, e))?;
    if meta.is_dir() {
        return Err(directory(path));
    }
    check_meta_as(path, &meta, uid, foreign)
}

/// [`check_private`] of a file that is open already, from the open file and
/// its metadata: the check and the read are of one file.
pub(crate) fn check_open(
    path: &Path,
    file: &std::fs::File,
    meta: &std::fs::Metadata,
    foreign: Foreign,
) -> Result<bool, Failure> {
    #[cfg(unix)]
    {
        let _ = file;
        check_meta_as(path, meta, this_uid(), foreign)
    }
    #[cfg(windows)]
    {
        use pod_core::files::{Others, Whose, closed, closed_but_for, file_owner};
        let _ = meta;
        let refused = |why: String| Failure::new(Stage::Warp, Class::Permission, format!("the WARP identity {why}"));
        let Err(why) = closed(path, file, Others::NoAccess) else { return Ok(false) };
        if foreign == Foreign::Allow
            && let Whose::Theirs(owner) | Whose::Unclear(owner) = file_owner(file).map_err(|e| read_failure(path, e))?
        {
            return closed_but_for(path, file, Others::NoAccess, &[&owner]).map(|()| true).map_err(refused);
        }
        Err(refused(why))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (path, file, meta, foreign);
        Ok(false)
    }
}

#[cfg(unix)]
fn check_meta_as(path: &Path, meta: &std::fs::Metadata, uid: u32, foreign: Foreign) -> Result<bool, Failure> {
    use std::os::unix::fs::MetadataExt;
    let other = meta.uid() != uid;
    if other && foreign == Foreign::Refuse {
        let text = format!(
            "{} belongs to user {}, not to this user ({uid}); it is not used. Run as that user, or give an identity file of this user",
            path.display(),
            meta.uid()
        );
        return Err(Failure::new(Stage::Warp, Class::Permission, text));
    }
    let mode = meta.mode() & 0o777;
    if mode & 0o077 != 0 {
        let text = format!(
            "{} has mode {mode:04o}: other users may read the WARP key. Run: chmod 600 {}",
            path.display(),
            path.display()
        );
        return Err(Failure::new(Stage::Warp, Class::Permission, text));
    }
    Ok(other)
}

/// Write `bytes` to `path` with mode 0600: to a new file beside it, then a
/// rename. No other user can read the file at any time, and a reader never
/// sees half a file. A missing parent is made with mode 0700. On Windows an
/// access list of the user, SYSTEM and the Administrators alone takes the
/// place of each mode.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700).create(parent)?;
        #[cfg(not(unix))]
        pod_core::files::make_dirs(parent)?;
    }
    let commit = pod_core::files::replace_private(path, bytes, 0o600, false)?;
    if let Some(e) = commit.unconfirmed() {
        tracing::warn!(path = %path.display(), error = %e, "the file is written; its directory is not synced");
    }
    Ok(())
}

/// The lock file of `path`: `PATH.lock`.
pub fn lock_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".lock");
    PathBuf::from(name)
}

/// A held lock: the lock ends when it is dropped (the file closes).
#[derive(Debug)]
pub struct Held {
    _file: std::fs::File,
}

/// Take the lock of `path` (a file `PATH.lock` of mode 0600 that stays
/// after use), and wait at most `wait` for another process. A lock that
/// stays held is `TempFail` (exit 75).
pub async fn lock(path: &Path, wait: Duration) -> Result<Held, Failure> {
    let file = lock_path(path);
    let end = tokio::time::Instant::now() + wait;
    loop {
        if let Some(held) = try_lock(&file)? {
            return Ok(held);
        }
        if tokio::time::Instant::now() >= end {
            let text = format!("another process is registering a WARP device (the lock {} is held)", file.display());
            return Err(Failure::new(Stage::Warp, Class::TempFail, text));
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

pub(crate) fn try_lock(file: &Path) -> Result<Option<Held>, Failure> {
    let failure = |e: std::io::Error| {
        let text = format!("the lock {}", file.display());
        Failure::caused(Stage::Warp, Class::of_io(e.kind()), text, e)
    };
    if let Some(parent) = file.parent().filter(|p| !p.as_os_str().is_empty()) {
        #[cfg(windows)]
        pod_core::files::make_dirs(parent).map_err(failure)?;
        #[cfg(not(windows))]
        std::fs::create_dir_all(parent).map_err(failure)?;
    }
    let mut open = std::fs::OpenOptions::new();
    open.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let handle = open.open(file).map_err(failure)?;
    match handle.try_lock() {
        Ok(()) => Ok(Some(Held { _file: handle })),
        Err(std::fs::TryLockError::WouldBlock) => Ok(None),
        Err(std::fs::TryLockError::Error(e)) => Err(failure(e)),
    }
}

#[cfg(all(test, unix))]
mod tests;

#[cfg(all(test, windows))]
#[path = "files/win_tests.rs"]
mod win_tests;
