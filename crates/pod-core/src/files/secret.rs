//! The open and the checks that each reader of a private file shares: the
//! open never waits (a FIFO with no writer, or a device, would hold the run),
//! and each check is made on the open file. [`read_secret`] reads a secret
//! that the user names, such as a key or a token, with the strictest checks.

use std::fs::{File, Metadata};
use std::io::Read;
use std::path::Path;

use super::MAX_FILE;
use super::own::Hint;

/// The bytes of the secret file `path`, of at most `most` bytes. A symbolic
/// link, a file that is not a regular one (a FIFO, a device, a directory),
/// another user's file, a file open to other users, a file with more than
/// one name (a hard link), and a file over `most` are refused, each with its
/// own reason and never with a part of the contents. A file that is not there
/// is an error too. The checks are made on the open file, so a file swapped
/// in between a check and the read is not read.
pub fn read_secret(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let shown = path.display();
    let words = |e: std::io::Error| format!("{shown}: {}", crate::text::file_words(path, &e));
    if std::fs::symlink_metadata(path).map_err(words)?.file_type().is_symlink() {
        return Err(format!("{shown} is a symbolic link, which is not followed for a secret: name the file itself"));
    }
    let file = open_no_follow(path).map_err(words)?;
    let meta = regular(path, &file, Hint::default())?;
    secret_checks(path, &file, &meta)?;
    if meta.len() > most {
        return Err(too_large(path, most));
    }
    // Room for the whole file and for the read that finds its end: a buffer that
    // grows leaves a copy of the secret that no caller can wipe.
    let mut bytes = Vec::with_capacity(usize::try_from(meta.len()).unwrap_or(0).saturating_add(64));
    (&file).take(most.saturating_add(1)).read_to_end(&mut bytes).map_err(words)?;
    if bytes.len() as u64 > most {
        return Err(too_large(path, most));
    }
    Ok(bytes)
}

/// The owner, the mode and the count of names of a secret file: each
/// refusal says its own cause and remedy.
#[cfg(unix)]
fn secret_checks(path: &Path, _file: &File, meta: &Metadata) -> Result<(), String> {
    use std::os::unix::fs::MetadataExt;
    let shown = path.display();
    if meta.uid() != super::euid() {
        return Err(format!("{shown} belongs to another user: a secret file must be your own"));
    }
    let mode = meta.mode() & 0o777;
    if mode & 0o077 != 0 {
        return Err(format!("{shown} is open to other users (mode {mode:o}); make it private: chmod 600 {shown}"));
    }
    if meta.nlink() > 1 {
        return Err(format!(
            "{shown} has {} names (hard links), and another name can open it: copy it to a file with one name",
            meta.nlink()
        ));
    }
    Ok(())
}

/// The owner and the access list, as OpenSSH for Windows reads a key; the
/// count of names is not read on Windows.
#[cfg(not(unix))]
fn secret_checks(path: &Path, file: &File, _meta: &Metadata) -> Result<(), String> {
    super::closed(path, file, super::Others::NoAccess)
}

/// The line of a file past `most` bytes: a file of the cache's size, or one
/// of another bound, in KiB when the bound is a whole number of KiB.
pub(super) fn too_large(path: &Path, most: u64) -> String {
    match most {
        MAX_FILE => format!("{} is larger than a file of the cache can be", path.display()),
        _ => format!("{} {}", path.display(), holds_more(most)),
    }
}

/// The words of a file past `most` bytes, with no path.
pub(super) fn holds_more(most: u64) -> String {
    if most.is_multiple_of(1024) {
        format!("holds more than {} KiB", most >> 10)
    } else {
        format!("holds more than {most} bytes")
    }
}

/// The refusal of a path that is not a regular file.
pub(super) fn not_regular(path: &Path, hint: Hint) -> String {
    let tail = match hint {
        Hint::ProcessSubstitution => " (a process substitution, <(...), gives a pipe)",
        Hint::None => "",
    };
    format!("{} is not a regular file: name one{tail}", path.display())
}

/// The metadata of `file`, opened at `path`, when it is a regular file; the
/// file is then made to block again for the read. Anything else is refused.
pub(super) fn regular(path: &Path, file: &File, hint: Hint) -> Result<Metadata, String> {
    let shown = path.display();
    let meta = file.metadata().map_err(|e| format!("{shown}: {}", crate::text::io_words(&e)))?;
    if !meta.is_file() {
        return Err(not_regular(path, hint));
    }
    blocking(file).map_err(|e| format!("{shown}: {}", crate::text::io_words(&e)))?;
    Ok(meta)
}

/// `path` opened for reading, with no symbolic link followed at its last
/// part, and with no wait: an open of a FIFO with no writer returns at once.
#[cfg(unix)]
pub(super) fn open_no_follow(path: &Path) -> std::io::Result<File> {
    open_no_wait(path, libc::O_NOFOLLOW)
}

/// `path` opened for reading with no wait, a symbolic link followed.
#[cfg(unix)]
pub(super) fn open_follow(path: &Path) -> std::io::Result<File> {
    open_no_wait(path, 0)
}

/// An open for reading with `O_NONBLOCK`, so that the open of a FIFO or of a
/// device does not wait, and `O_NOCTTY`, so that a terminal does not become
/// the process's own.
#[cfg(unix)]
fn open_no_wait(path: &Path, flags: libc::c_int) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().read(true).custom_flags(flags | libc::O_NONBLOCK | libc::O_NOCTTY).open(path)
}

/// Clear `O_NONBLOCK` of a regular file that [`open_no_wait`] opened.
#[cfg(unix)]
pub(super) fn blocking(file: &File) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = file.as_raw_fd();
    // SAFETY: fcntl on a descriptor that `file` owns, with plain flags.
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags < 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: as above.
    if unsafe { libc::fcntl(fd, libc::F_SETFL, flags & !libc::O_NONBLOCK) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// `path` opened as the reparse point itself, so that a link is not
/// followed; the check before the open names a link with its own words.
#[cfg(windows)]
pub(super) fn open_no_follow(path: &Path) -> std::io::Result<File> {
    use std::os::windows::fs::OpenOptionsExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "a symlink"));
    }
    std::fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path)
}

#[cfg(not(any(unix, windows)))]
pub(super) fn open_no_follow(path: &Path) -> std::io::Result<File> {
    if std::fs::symlink_metadata(path)?.file_type().is_symlink() {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "a symlink"));
    }
    File::open(path)
}

#[cfg(not(unix))]
pub(super) fn open_follow(path: &Path) -> std::io::Result<File> {
    File::open(path)
}

#[cfg(not(unix))]
pub(super) fn blocking(_file: &File) -> std::io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
#[path = "secret_tests.rs"]
mod tests;
