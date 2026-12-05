//! A file that a user names and that holds nothing secret, such as a
//! config, a grant or a deny list: read with no wait at the open and with
//! its checks on the open file, as [`super::read_secret`] reads a secret,
//! but with no check of the owner or the mode.

use std::fs::{File, Metadata};
use std::io::{Error, ErrorKind, Read, Result};
use std::path::Path;

use super::secret::{blocking, holds_more, open_follow};

/// The bytes of the file `path`, of at most `most` bytes. A symbolic link
/// is followed. The open does not wait, so a FIFO with no writer or a device
/// is refused at once (`InvalidInput`), as each file that is not a regular
/// one. A file over `most` is `FileTooLarge`, also when it grows during the
/// read. The error of an open (`NotFound`, `PermissionDenied`) stays as the
/// system gives it, so that the caller can tell a file that is not there.
/// No error text names the path: the caller puts it before the text.
pub fn read_public(path: &Path, most: u64) -> Result<Vec<u8>> {
    let (file, meta) = open_public(path)?;
    read_up_to(&file, &meta, most)
}

/// The open file `path` and its metadata, for a caller that checks more on
/// the open file (an owner, a mode) before it reads: opened as
/// [`read_public`] opens it, with no wait, and refused when it is not a
/// regular file. The file blocks again for the read.
pub fn open_public(path: &Path) -> Result<(File, Metadata)> {
    let file = open_follow(path)?;
    let meta = file.metadata()?;
    if !meta.is_file() {
        return Err(Error::new(
            ErrorKind::InvalidInput,
            "not a regular file: name one (a process substitution, <(...), gives a pipe)",
        ));
    }
    blocking(&file)?;
    Ok((file, meta))
}

/// The bytes of `file`, which [`open_public`] gave with `meta`, of at most
/// `most` bytes: `FileTooLarge` past it, also when it grows during the read.
pub fn read_up_to(file: &File, meta: &Metadata, most: u64) -> Result<Vec<u8>> {
    let large = || Error::new(ErrorKind::FileTooLarge, holds_more(most));
    if meta.len() > most {
        return Err(large());
    }
    let mut bytes = Vec::new();
    file.take(most.saturating_add(1)).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(large());
    }
    Ok(bytes)
}

/// [`read_public`] of a text file: bytes that are not UTF-8 are
/// `InvalidData`.
pub fn read_public_text(path: &Path, most: u64) -> Result<String> {
    String::from_utf8(read_public(path, most)?).map_err(|_| Error::new(ErrorKind::InvalidData, "not text (UTF-8)"))
}
