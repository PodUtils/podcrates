//! An advisory lock of a file, held for the life of a value, on each system
//! of PodUtils: `flock(2)` on Linux and the BSDs, `LockFileEx` on Windows
//! (through `std::fs::File::lock`). One shared lock in place of the copies
//! of the consumers (the owner's ruling "Shared code").
//!
//! The rules of each lock:
//!
//! * The file opens with no link at its last component (`O_NOFOLLOW` on
//!   Unix): a link there never sends the lock to another file.
//! * The descriptor is close-on-exec: a child holds no copy after its exec.
//! * A drop unlocks before the close. A spawn of another thread copies the
//!   descriptor into its child until the exec, and a close releases a lock
//!   of `flock(2)` only when no copy is open; an unlock releases it for
//!   each copy.
//! * A lock held by another process is a refusal that names the file and
//!   says that another process holds it; a wait has a bound, or ends when
//!   the caller says stop (a flag that a signal handler sets).
//! * A lock file that exists and that the caller cannot write opens read
//!   only: `flock(2)` takes a read descriptor for each mode (a lock file of
//!   another user).
//! * On Linux a lock of `flock(2)` belongs to the open file: two values of
//!   one process on one file exclude each other as two processes do.
//! * A lock of a file that other programs read and that the caller
//!   rewrites (`known_hosts` of OpenSSH) refuses no reader
//!   ([`FileLock::try_lock_open_to_readers`]): on Windows it covers one
//!   byte past any end of the file, not the bytes of the file.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::failure::{Class, Failure, Stage};

/// The pause between two tries of a bounded wait.
const PAUSE: Duration = Duration::from_millis(20);

/// Exclusive or shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Exclusive,
    Shared,
}

/// A lock of a file. Dropping it releases the lock.
#[derive(Debug)]
pub struct FileLock {
    file: File,
    path: PathBuf,
    mode: Mode,
    /// The lock covers the byte past any end of the file (Windows).
    #[cfg_attr(not(windows), allow(dead_code))]
    open_to_readers: bool,
}

impl FileLock {
    /// The lock of `path` in `mode`, made where it is absent; `Ok(None)`
    /// where another process holds a lock that excludes it.
    pub fn try_lock(path: &Path, mode: Mode) -> Result<Option<FileLock>, Failure> {
        let file = open_with(path, true)?;
        FileLock::try_file(file, path, mode)
    }

    /// The lock of `path` in `mode`, waiting at most `bound` for another
    /// process to release it. At the bound, a refusal of class
    /// `Unavailable` that names the file.
    pub fn lock_within(path: &Path, mode: Mode, bound: Duration) -> Result<FileLock, Failure> {
        wait_within(path, bound, || FileLock::try_lock(path, mode))
    }

    /// The lock of `path` in `mode`, waiting with no bound for another
    /// process to release it, until `stop` gives true. `stop` is read
    /// between two tries: give it a flag that a signal handler sets (a
    /// SIGTERM of a newer run, a Ctrl-C). At a stop, a refusal of class
    /// `TempFail` that names the file.
    pub fn lock_until(path: &Path, mode: Mode, stop: impl Fn() -> bool) -> Result<FileLock, Failure> {
        loop {
            if let Some(lock) = FileLock::try_lock(path, mode)? {
                return Ok(lock);
            }
            if stop() {
                return Err(Failure::new(
                    Stage::Host,
                    Class::TempFail,
                    format!("{}: another process holds its lock, and the wait for it was stopped", path.display()),
                ));
            }
            std::thread::sleep(PAUSE);
        }
    }

    /// [`FileLock::try_lock`] of a file that exists: no file is made. A
    /// missing file is a refusal of class `NotFound`. For a probe of a lock
    /// that must leave no file behind.
    pub fn try_lock_existing(path: &Path, mode: Mode) -> Result<Option<FileLock>, Failure> {
        let file = open_with(path, false)?;
        FileLock::try_file(file, path, mode)
    }

    /// [`FileLock::try_lock_existing`] of a file that other programs read
    /// and that the caller rewrites (`known_hosts` of OpenSSH): no file is
    /// made, and no read of the file is refused while the lock is held. On
    /// Windows the lock covers one byte at `u64::MAX - 1`, past any end of
    /// the file (`LockFileEx`), as a lock of the bytes of the file refuses
    /// each read of them; on Unix it is `flock(2)`, which no reader meets.
    /// Two locks of this kind exclude each other as the other locks do; on
    /// Windows a lock of another kind of the same file does not see one of
    /// this kind.
    pub fn try_lock_open_to_readers(path: &Path, mode: Mode) -> Result<Option<FileLock>, Failure> {
        let file = open_with(path, false)?;
        #[cfg(windows)]
        {
            match far::try_lock(&file, mode) {
                Ok(true) => Ok(Some(FileLock { file, path: path.to_path_buf(), mode, open_to_readers: true })),
                Ok(false) => Ok(None),
                Err(e) => Err(io(path, "taking the lock of", e)),
            }
        }
        #[cfg(not(windows))]
        FileLock::try_file(file, path, mode)
    }

    /// [`FileLock::try_lock_open_to_readers`], waiting at most `bound` for
    /// another process to release it, as [`FileLock::lock_within`] waits.
    pub fn lock_open_to_readers_within(path: &Path, mode: Mode, bound: Duration) -> Result<FileLock, Failure> {
        wait_within(path, bound, || FileLock::try_lock_open_to_readers(path, mode))
    }

    fn try_file(file: File, path: &Path, mode: Mode) -> Result<Option<FileLock>, Failure> {
        let got = match mode {
            Mode::Exclusive => file.try_lock(),
            Mode::Shared => file.try_lock_shared(),
        };
        match got {
            Ok(()) => Ok(Some(FileLock { file, path: path.to_path_buf(), mode, open_to_readers: false })),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(io(path, "taking the lock of", e)),
        }
    }

    /// The path of the locked file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The mode of the lock.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// The open file, for a caller that writes into it (a pid, a state). A
    /// lock file of another user is open read only.
    pub fn file(&self) -> &File {
        &self.file
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // A copy of the descriptor in a child before its exec keeps a lock
        // that only a close releases. The close follows, so an error here
        // changes nothing.
        #[cfg(windows)]
        if self.open_to_readers {
            far::unlock(&self.file);
            return;
        }
        let _ = self.file.unlock();
    }
}

/// Each `try_once` until it gives a lock, at most `bound`; at the bound, a
/// refusal of class `Unavailable` that names the file.
fn wait_within(
    path: &Path,
    bound: Duration,
    try_once: impl Fn() -> Result<Option<FileLock>, Failure>,
) -> Result<FileLock, Failure> {
    let deadline = Instant::now() + bound;
    loop {
        if let Some(lock) = try_once()? {
            return Ok(lock);
        }
        if Instant::now() >= deadline {
            return Err(Failure::new(
                Stage::Host,
                Class::Unavailable,
                format!(
                    "{}: another process holds its lock, and it was not released within {} ms",
                    path.display(),
                    bound.as_millis()
                ),
            ));
        }
        std::thread::sleep(PAUSE.min(deadline.saturating_duration_since(Instant::now())));
    }
}

/// The lock of one byte at `u64::MAX - 1` of a file on Windows: past any
/// end of the file, so no read of the file meets it.
#[cfg(windows)]
mod far {
    use std::fs::File;
    use std::os::windows::io::AsRawHandle;

    use windows_sys::Win32::Foundation::{ERROR_LOCK_VIOLATION, GetLastError};
    use windows_sys::Win32::Storage::FileSystem::{
        LOCKFILE_EXCLUSIVE_LOCK, LOCKFILE_FAIL_IMMEDIATELY, LockFileEx, UnlockFileEx,
    };
    use windows_sys::Win32::System::IO::OVERLAPPED;

    use super::Mode;

    fn at() -> OVERLAPPED {
        let mut at = OVERLAPPED::default();
        at.Anonymous.Anonymous.Offset = u32::MAX - 1;
        at.Anonymous.Anonymous.OffsetHigh = u32::MAX;
        at
    }

    /// One try: `Ok(true)` held, `Ok(false)` another handle holds it.
    pub fn try_lock(file: &File, mode: Mode) -> std::io::Result<bool> {
        let exclusive = if mode == Mode::Exclusive { LOCKFILE_EXCLUSIVE_LOCK } else { 0 };
        let mut at = at();
        // SAFETY: the handle is open while `file` lives, and `at` outlives
        // the call, which returns at once instead of waiting.
        let ok = unsafe { LockFileEx(file.as_raw_handle(), exclusive | LOCKFILE_FAIL_IMMEDIATELY, 0, 1, 0, &mut at) };
        if ok != 0 {
            return Ok(true);
        }
        // SAFETY: GetLastError has no precondition.
        match unsafe { GetLastError() } {
            ERROR_LOCK_VIOLATION => Ok(false),
            error => Err(std::io::Error::from_raw_os_error(error as i32)),
        }
    }

    /// The release of the byte; the close of the handle follows.
    pub fn unlock(file: &File) {
        let mut at = at();
        // SAFETY: as in `try_lock`.
        unsafe { UnlockFileEx(file.as_raw_handle(), 0, 1, 0, &mut at) };
    }
}

/// The file of a lock: read and write, made where absent when `create`,
/// mode 0600 on Unix, no link at the last component, close-on-exec (the
/// default of `std`). A file that exists and that the caller cannot write
/// opens read only, with the same flags.
fn open_with(path: &Path, create: bool) -> Result<File, Failure> {
    let options = |write: bool| {
        let mut options = OpenOptions::new();
        options.read(true).write(write).create(write && create).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600).custom_flags(libc::O_NOFOLLOW);
        }
        options
    };
    match options(true).open(path) {
        Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => {
            options(false).open(path).map_err(|e| io(path, "opening the lock file", e))
        }
        opened => opened.map_err(|e| io(path, "opening the lock file", e)),
    }
}

fn io(path: &Path, what: &str, e: std::io::Error) -> Failure {
    let class = Class::of_io(e.kind());
    Failure::caused(Stage::Host, class, format!("{what} {}: {e}", path.display()), e)
}

#[cfg(test)]
#[path = "lock_tests.rs"]
mod tests;
