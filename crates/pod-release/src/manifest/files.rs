//! The checks of the files of a manifest: the members of an archive, and
//! a file by its descriptor.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use sha2::Digest;

use super::{Entry, Role};
use crate::{Error, hex};

/// The members of `entry`: a list for the role `binary` alone, not empty,
/// sorted with no name twice, each a relative path (after one `./`) of
/// plain parts.
pub(super) fn check_members(entry: &Entry) -> Result<(), String> {
    let name = &entry.asset;
    let Some(members) = &entry.members else {
        if entry.role == Role::Binary {
            return Err(format!("the binary {name} has no members"));
        }
        return Ok(());
    };
    if entry.role != Role::Binary {
        return Err(format!("{name} has members, but its role is not binary"));
    }
    if members.is_empty() {
        return Err(format!("the binary {name} has no members"));
    }
    if let Some(bad) = members.iter().find(|m| !crate::plain_path(m.strip_prefix("./").unwrap_or(m))) {
        return Err(format!("the member {bad:?} of {name} is not a relative path"));
    }
    if members.windows(2).any(|w| w[0] >= w[1]) {
        return Err(format!("the members of {name} are not sorted, or name a file twice"));
    }
    Ok(())
}

/// The file of `entry` in `dir`: no link, a regular file of its size.
pub(super) fn open_entry(dir: &Path, entry: &Entry) -> Result<File, Error> {
    let file = open_plain(&dir.join(&entry.asset), &entry.asset)?;
    let len = file.metadata().map_err(|e| Error::Unavailable(format!("{}: {e}", entry.asset)))?.len();
    if len != entry.size {
        return Err(Error::Refused(format!("{} has {len} bytes, not the {} of the manifest", entry.asset, entry.size)));
    }
    Ok(file)
}

/// `path` opened for reading: no link at its last part, and a regular file.
/// It does not wait for the writer of a FIFO.
pub(super) fn open_plain(path: &Path, shown: &str) -> Result<File, Error> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    #[cfg(not(unix))]
    if std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink()) {
        return Err(Error::Refused(format!("{shown} is a link")));
    }
    let file = options.open(path).map_err(|e| {
        #[cfg(unix)]
        if e.raw_os_error() == Some(libc::ELOOP) {
            return Error::Refused(format!("{shown} is a link"));
        }
        let why = format!("{shown}: {e}");
        if e.kind() == std::io::ErrorKind::NotFound { Error::NotFound(why) } else { Error::Unavailable(why) }
    })?;
    let meta = file.metadata().map_err(|e| Error::Unavailable(format!("{shown}: {e}")))?;
    if !meta.is_file() {
        return Err(Error::Refused(format!("{shown} is not a regular file")));
    }
    Ok(file)
}

/// The bytes of `from`, at most the size of `entry` and one byte more,
/// hashed (and written to `to`): the size and the SHA-256 of `entry`.
pub(super) fn stream(from: &mut File, mut to: Option<&mut File>, entry: &Entry) -> Result<(), Error> {
    let name = &entry.asset;
    let mut hash = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    let mut seen = 0u64;
    let mut limited = from.take(entry.size.saturating_add(1));
    loop {
        let n = match limited.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(Error::Unavailable(format!("{name}: {e}"))),
        };
        seen += n as u64;
        if seen > entry.size {
            return Err(Error::Refused(format!("{name} is longer than the {} bytes of the manifest", entry.size)));
        }
        hash.update(&buf[..n]);
        if let Some(to) = to.as_deref_mut() {
            to.write_all(&buf[..n]).map_err(|e| Error::CantWrite(format!("the copy of {name}: {e}")))?;
        }
    }
    if seen != entry.size {
        return Err(Error::Refused(format!("{name} has {seen} bytes, not the {} of the manifest", entry.size)));
    }
    let got = hex(&hash.finalize());
    if got != entry.sha256 {
        return Err(Error::Refused(format!("the SHA-256 of {name} is {got}, not {}", entry.sha256)));
    }
    Ok(())
}
