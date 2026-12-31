//! The new binary in place of the running one: written beside it, in its
//! directory, so that a rename moves it; its mode copied; run once there
//! ([`crate::trial`]), so that a file that does not start on this host
//! never takes the old one's place; checked again after its run, so that a
//! file that another process put at its name in the meantime is not
//! installed; then renamed over the running file, which keeps running from
//! the old inode, while the old file stays as `NAME.prev`
//! ([`crate::keep`]). Windows refuses to write over a running program and
//! allows its rename, so there the running file is renamed to
//! `NAME.prev.exe` first, else to `NAME.exe.old`, which a later run removes
//! ([`remove_aside`]). A failure at any step leaves the old binary as it
//! was, and removes what this step wrote.
//!
//! No other user can write the new binary or the kept one, also where the
//! old one or its directory lets others write: on Unix the mode says it, on
//! Windows the access list.
//!
//! The base is podssh's `update/replace.rs`; the check of the file after
//! its trial run is podnet's `same_file` (its issue 236).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::keep;

/// The path of the running binary, through its links: the file that an
/// update replaces. Linux names the file of a binary that an update
/// replaced while it ran `PATH (deleted)`: its path is still the file.
pub fn running() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|e| format!("the path of this binary: {e}"))?;
    fs::canonicalize(&exe).or_else(|e| {
        let text = exe.to_string_lossy();
        match text.strip_suffix(" (deleted)") {
            Some(path) => fs::canonicalize(path).map_err(|e| format!("{path}: {e}")),
            None => Err(format!("{}: {e}", exe.display())),
        }
    })
}

/// `path` as a user reads it: on Windows without the `\\?\` that the
/// canonical form of a path on a drive begins with.
pub fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => rest.to_string(),
        _ => text,
    }
}

/// Where a running binary is moved on Windows when its kept place refuses
/// it: `NAME.exe.old`.
pub fn aside(exe: &Path) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(".old");
    PathBuf::from(name)
}

/// The old binary that an update on Windows moved aside, removed once it
/// runs no more: a consumer calls this at the start of each run. Elsewhere
/// there is never one. The kept one, `NAME.prev.exe`, stays.
pub fn remove_aside(exe: &Path) {
    if cfg!(windows) {
        let _ = fs::remove_file(aside(exe));
    }
}

/// A temporary name beside `exe` for the step `what`, which no other run
/// takes: `.NAME.WHAT-RANDOM`, and `.exe` after it where `exe` has it, so
/// that Windows runs it as a program.
pub fn beside(exe: &Path, what: &str) -> Result<PathBuf, String> {
    let dir = exe.parent().ok_or_else(|| format!("{} has no directory", exe.display()))?;
    let (stem, ext) = name_parts(exe);
    Ok(dir.join(format!(".{stem}.{what}-{:016x}{ext}", rand::random::<u64>())))
}

/// `exe`'s name without `.exe`, and `.exe` when it has it: a dot in another
/// name, as in `podssh-1.0.0`, is no extension of a program.
pub fn name_parts(exe: &Path) -> (String, &'static str) {
    let name = exe.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "binary".into());
    let is_exe = exe.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    match (is_exe, exe.file_stem()) {
        (true, Some(stem)) => (stem.to_string_lossy().into_owned(), ".exe"),
        _ => (name, ""),
    }
}

/// `bytes` in a new file at `path`, in the place of the binary `old`, on the
/// disk before this returns; the identity of the file. From its first byte
/// only this user can write it.
fn write_new(path: &Path, bytes: &[u8], old: &Path) -> std::io::Result<Written> {
    let mut file = create_new(path, old)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    Written::of(path, &file)
}

/// On Unix the caller gives the file the mode of `old` after the write.
#[cfg(unix)]
fn create_new(path: &Path, _old: &Path) -> std::io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new().write(true).create_new(true).mode(0o700).open(path)
}

/// On Windows a new file takes the access list of its directory. Where that
/// one lets others write, the file gets the list of `old` with no such right.
#[cfg(windows)]
fn create_new(path: &Path, old: &Path) -> std::io::Result<fs::File> {
    let file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    if closed(path, &file).is_ok() {
        return Ok(file);
    }
    drop(file);
    fs::remove_file(path)?;
    pod_core::files::create_new_like(path, &fs::File::open(old)?)
}

#[cfg(not(any(unix, windows)))]
fn create_new(path: &Path, _old: &Path) -> std::io::Result<fs::File> {
    fs::OpenOptions::new().write(true).create_new(true).open(path)
}

/// The identity of a file before its trial run: its device and its inode; on
/// Windows its number on the volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Written {
    #[cfg(unix)]
    id: (u64, u64),
    #[cfg(windows)]
    id: u64,
    /// The file system keeps who may write a file: one with no access lists
    /// (FAT) lets each user write each file, also the binary in place.
    #[cfg(windows)]
    listed: bool,
}

impl Written {
    /// The identity of the file at `path`, not of a symlink's target.
    #[cfg(not(windows))]
    pub(crate) fn at(path: &Path) -> Result<Written, String> {
        let meta = fs::symlink_metadata(path).map_err(|e| format!("{}: {e}", shown(path)))?;
        Ok(Written::of_meta(&meta))
    }

    /// The identity of the file at `path`, once it is [`only_ours`].
    #[cfg(windows)]
    pub(crate) fn at(path: &Path) -> Result<Written, String> {
        let id = pod_core::files::file_index(&ours(path)?).map_err(|e| format!("{}: {e}", shown(path)))?;
        Ok(Written { id, listed: true })
    }

    /// The identity of `file`, which this process made at `path`.
    fn of(path: &Path, file: &fs::File) -> std::io::Result<Written> {
        #[cfg(windows)]
        {
            Ok(Written { id: pod_core::files::file_index(file)?, listed: closed(path, file).is_ok() })
        }
        #[cfg(not(windows))]
        {
            let _ = path;
            file.metadata().map(|meta| Written::of_meta(&meta))
        }
    }

    #[cfg(unix)]
    fn of_meta(meta: &fs::Metadata) -> Written {
        use std::os::unix::fs::MetadataExt;
        Written { id: (meta.dev(), meta.ino()) }
    }

    #[cfg(not(any(unix, windows)))]
    fn of_meta(_meta: &fs::Metadata) -> Written {
        Written {}
    }

    /// `path` is still the file of the trial, and [`only_ours`]. A check by the
    /// path leaves a short window before the rename; a process that can
    /// write the directory can also rename its own file over the binary, so
    /// the check is for a file of this user in a shared directory.
    pub(crate) fn still(&self, path: &Path) -> Result<(), String> {
        #[cfg(windows)]
        let same = file_at(path).and_then(|f| pod_core::files::file_index(&f)).is_ok_and(|id| id == self.id);
        #[cfg(not(windows))]
        let same = Written::at(path)? == *self;
        if !same {
            return Err(format!("{} changed after its trial run", shown(path)));
        }
        #[cfg(windows)]
        if !self.listed {
            return Ok(());
        }
        only_ours(path)
    }
}

/// `path` is a regular file (not a symlink) of this user that no other user can
/// write; else why not.
#[cfg(unix)]
pub(crate) fn only_ours(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let name = shown(path);
    let meta = fs::symlink_metadata(path).map_err(|e| format!("{name}: {e}"))?;
    // SAFETY: geteuid takes no argument and cannot fail.
    let uid = unsafe { libc::geteuid() };
    if !meta.file_type().is_file() {
        return Err(format!("{name} is not a regular file"));
    }
    if meta.uid() != uid {
        return Err(format!("{name} is a file of another user (uid {})", meta.uid()));
    }
    if meta.mode() & OTHERS_WRITE != 0 {
        let mode = meta.mode() & 0o777;
        return Err(format!("other users can write {name} (mode {mode:o}); if you trust it, run: chmod go-w {name}"));
    }
    Ok(())
}

/// On Windows the owner and the access list say it: the file is of this user,
/// SYSTEM, the Administrators or TrustedInstaller, and nobody else may write it.
#[cfg(windows)]
pub(crate) fn only_ours(path: &Path) -> Result<(), String> {
    ours(path).map(drop)
}

#[cfg(windows)]
fn ours(path: &Path) -> Result<fs::File, String> {
    pod_core::files::open_closed(Path::new(&shown(path)), pod_core::files::Others::Read)
}

/// The regular file at `path`, open for reading, with no link followed.
#[cfg(windows)]
fn file_at(path: &Path) -> std::io::Result<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let file = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)?;
    match file.metadata()?.file_type().is_file() {
        true => Ok(file),
        false => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "it is not a regular file")),
    }
}

/// Nobody but this user and the host may write `file`, open at `path`.
#[cfg(windows)]
fn closed(path: &Path, file: &fs::File) -> Result<(), String> {
    pod_core::files::closed(Path::new(&shown(path)), file, pod_core::files::Others::Read)
}

#[cfg(not(any(unix, windows)))]
pub(crate) fn only_ours(_path: &Path) -> Result<(), String> {
    Ok(())
}

/// The write bits of the group and of others.
#[cfg(unix)]
const OTHERS_WRITE: u32 = 0o022;

/// A second file at `to` with the bytes of `file`, for the kept binary: a hard
/// link, which costs no space and no write, else a copy with its mode. A file that others can write,
/// as each one that a user makes with the umask 0002, gets a copy with no such
/// write: [`only_ours`] refuses the other one, and a link has the mode of `file`.
/// On Windows the same holds for the access list.
pub(crate) fn second(file: &Path, to: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(file)?.permissions().mode();
        if mode & OTHERS_WRITE != 0 {
            write_new(to, &fs::read(file)?, file)?;
            return fs::set_permissions(to, fs::Permissions::from_mode(mode & 0o755));
        }
    }
    #[cfg(windows)]
    {
        if only_ours(file).is_ok() && fs::hard_link(file, to).is_ok() {
            return Ok(());
        }
        write_new(to, &fs::read(file)?, file).map(drop)
    }
    #[cfg(not(windows))]
    fs::hard_link(file, to).or_else(|_| fs::copy(file, to).map(|_| ()))
}

/// What a replacement did.
#[derive(Debug)]
pub struct Replaced {
    /// What the new binary said when it ran here.
    pub said: String,
    /// Where the binary before it is kept, or why it is not.
    pub prev: Result<PathBuf, String>,
}

/// Why a replacement stopped, the old binary as it was.
#[derive(Debug)]
pub enum Stopped {
    /// The new file did not run here, named another version, or changed
    /// after its run.
    Trial(String),
    /// A step of the disk failed.
    Disk(String),
}

/// The file at `exe` becomes `bytes`, with `exe`'s mode, once `trial`
/// passed on the new file; the file before it is kept beside it.
pub fn replace(exe: &Path, bytes: &[u8], trial: &dyn Fn(&Path) -> Result<String, String>) -> Result<Replaced, Stopped> {
    let old = fs::metadata(exe).map_err(|e| Stopped::Disk(format!("{}: {e}", shown(exe))))?;
    let temp = beside(exe, "update").map_err(Stopped::Disk)?;
    let dir = temp.parent().map(Path::to_path_buf).unwrap_or_default();
    let written = write_new(&temp, bytes, exe).map_err(|e| {
        let _ = fs::remove_file(&temp);
        Stopped::Disk(format!("a new file in {}: {e}", shown(&dir)))
    })?;
    let undo = |why: String| {
        let _ = fs::remove_file(&temp);
        why
    };
    #[cfg(unix)]
    {
        // The mode of the old file, with no write for the group or others
        // (a binary that others can change is not installed) and no
        // set-user-ID or set-group-ID bit.
        use std::os::unix::fs::PermissionsExt;
        let mode = old.permissions().mode() & 0o755;
        fs::set_permissions(&temp, fs::Permissions::from_mode(mode))
            .map_err(|e| Stopped::Disk(undo(format!("the mode of {}: {e}", shown(&temp)))))?;
    }
    #[cfg(not(unix))]
    let _ = old;
    // Run where it will run, before anything of the old one moves.
    let said = trial(&temp).map_err(|why| Stopped::Trial(undo(why)))?;
    written.still(&temp).map_err(|why| Stopped::Trial(undo(why)))?;
    let prev = keep::prev_of(exe);
    let kept = if cfg!(windows) && only_ours(exe).is_err() {
        // Others can write the old file: the kept one is a copy that they
        // cannot write. The old file goes aside, as it runs now.
        let kept = keep::keep(exe, &prev);
        let moved = aside(exe);
        let _ = fs::remove_file(&moved);
        fs::rename(exe, &moved).map_err(|e| Stopped::Disk(undo(format!("{} aside: {e}", shown(exe)))))?;
        if let Err(e) = fs::rename(&temp, exe) {
            let _ = fs::rename(&moved, exe);
            return Err(Stopped::Disk(undo(format!("{}: {e}", shown(exe)))));
        }
        remove_aside(exe);
        kept
    } else if cfg!(windows) {
        let _ = fs::remove_file(&prev);
        let (moved, kept) = match fs::rename(exe, &prev) {
            Ok(()) => (prev.clone(), Ok(prev.clone())),
            // A kept binary that runs, as a supervisor may start one, stays.
            Err(e) => {
                let moved = aside(exe);
                let _ = fs::remove_file(&moved);
                fs::rename(exe, &moved).map_err(|e| Stopped::Disk(undo(format!("{} aside: {e}", shown(exe)))))?;
                (moved, Err(format!("{}: {e}", shown(&prev))))
            }
        };
        if let Err(e) = fs::rename(&temp, exe) {
            let _ = fs::rename(&moved, exe);
            return Err(Stopped::Disk(undo(format!("{}: {e}", shown(exe)))));
        }
        kept
    } else {
        // Before the rename, which unlinks the old file.
        let kept = keep::keep(exe, &prev);
        fs::rename(&temp, exe).map_err(|e| Stopped::Disk(undo(format!("{}: {e}", shown(exe)))))?;
        kept
    };
    keep::sync_dir(exe);
    Ok(Replaced { said, prev: kept })
}

#[cfg(test)]
mod tests;
