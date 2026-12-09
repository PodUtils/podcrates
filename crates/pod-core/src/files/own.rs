//! A private file that the user names, or that a program keeps for good, such
//! as a key: read with each refusal's reason, where the cache ignores a file
//! that it can make again; and made whole, never over another file.

use std::io::Write;
use std::path::{Path, PathBuf};

use super::secret::{open_no_follow, regular, too_large};
use super::temp::{new_named, random_part};
use super::{MAX_FILE, closed, create_new_private, make_private_dir};

/// What users other than the owner may do with a file that [`read_own`]
/// reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Others {
    /// Nothing: the file holds a secret, such as a key.
    NoAccess,
    /// Read it, and not change it: the file holds nothing secret, such as an
    /// allowlist of public keys, as sshd reads `authorized_keys`.
    Read,
}

/// The hint at the end of the refusal of a link or a pipe.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Hint {
    /// Say that a process substitution, `<(...)`, gives a link or a pipe. The
    /// text of [`read_own`] and [`read_own_bytes`].
    #[default]
    ProcessSubstitution,
    /// Say the cause alone. For a caller that reads the file again, so that
    /// a process substitution is no way out for its user.
    None,
}

/// A file of this user, read with no symbolic link followed: `Ok(None)` when
/// there is none. A symbolic link, a file that is not a regular one or is
/// too large, another user's file, and one open to others beyond `others`
/// are refused with the reason. On Unix the checks are made on the opened
/// file, so a link swapped in between the check and the read cannot be
/// followed.
pub fn read_own(path: &Path, others: Others) -> Result<Option<String>, String> {
    read_own_with(path, others, Hint::default())
}

/// [`read_own`] with the `hint` that ends the refusal of a link or a pipe.
pub fn read_own_with(path: &Path, others: Others, hint: Hint) -> Result<Option<String>, String> {
    let Some(file) = open_own(path, others, MAX_FILE, hint)? else { return Ok(None) };
    let mut text = String::new();
    std::io::Read::read_to_string(&mut &file, &mut text)
        .map_err(|e| format!("{}: {}", path.display(), crate::text::io_words(&e)))?;
    Ok(Some(text))
}

/// [`read_own`] of a file of at most `most` bytes that need not be text,
/// such as a binary key revocation list of `ssh-keygen -k`. A file that
/// grows past `most` while it is read is refused too.
pub fn read_own_bytes(path: &Path, others: Others, most: u64) -> Result<Option<Vec<u8>>, String> {
    read_own_bytes_with(path, others, most, Hint::default())
}

/// [`read_own_bytes`] with the `hint` that ends the refusal of a link or a
/// pipe.
pub fn read_own_bytes_with(path: &Path, others: Others, most: u64, hint: Hint) -> Result<Option<Vec<u8>>, String> {
    let Some(file) = open_own(path, others, most, hint)? else { return Ok(None) };
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(&file, most.saturating_add(1)), &mut bytes)
        .map_err(|e| format!("{}: {}", path.display(), crate::text::io_words(&e)))?;
    if bytes.len() as u64 > most {
        return Err(too_large(path, most));
    }
    Ok(Some(bytes))
}

/// The file of [`read_own`], opened and checked, of at most `most` bytes.
fn open_own(path: &Path, others: Others, most: u64, hint: Hint) -> Result<Option<std::fs::File>, String> {
    let shown = path.display();
    match std::fs::symlink_metadata(path) {
        // None, and none can be where a part of the path is not a directory
        // (Linux says so; Windows says that the path is not found).
        Err(e) if matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory) => {
            return Ok(None);
        }
        Err(e) => return Err(format!("{shown}: {}", crate::text::io_words(&e))),
        // A process substitution, as `--allow <(...)`, gives such a link
        // (`/dev/fd/63` on Linux), which a user finds only by trial.
        Ok(meta) if meta.file_type().is_symlink() => {
            let tail = match hint {
                Hint::ProcessSubstitution => " (a process substitution, <(...), gives a link)",
                Hint::None => "",
            };
            return Err(format!("{shown} is a symbolic link, which is not followed here: name a regular file{tail}"));
        }
        Ok(_) => {}
    }
    // The open does not wait: a FIFO with no writer is refused at once.
    let file = open_no_follow(path).map_err(|e| format!("{shown}: {}", crate::text::io_words(&e)))?;
    let meta = regular(path, &file, hint)?;
    if meta.len() > most {
        return Err(too_large(path, most));
    }
    closed(path, &file, others)?;
    Ok(Some(file))
}

/// Save `body` as the new private file `path`, whole or not at all, and never
/// over a file or a link that is there: `Ok(false)` then. The body goes to a
/// private temporary file first, which a hard link then names, so a reader
/// never sees half of it, and of two callers at once one makes the file.
/// Where the file system has no hard links, the file is made in place. The
/// directory must exist; its mode is not changed.
pub fn create_private(path: &Path, body: &[u8]) -> std::io::Result<bool> {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, "not the path of a file"));
    };
    // A new name for each call (T-1343): a name from the pid is not new in
    // a PID namespace, and a file at the name is another call's.
    let prefix = format!(".{}", name.to_string_lossy());
    let (tmp, mut file) = new_named(dir, &prefix, ".tmp", &mut random_part, &mut create_new_private)?;
    let written = file.write_all(body).and_then(|()| file.sync_all());
    drop(file);
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let linked = std::fs::hard_link(&tmp, path);
    let _ = std::fs::remove_file(&tmp);
    match linked {
        Ok(()) => {
            // The name on disk too (T-192); a failed sync of the directory
            // leaves a file that is in place.
            #[cfg(unix)]
            let _ = std::fs::File::open(dir).and_then(|d| d.sync_all());
            Ok(true)
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(_) => create_in_place(path, body),
    }
}

/// [`create_private`] with no hard link: a reader could see the file half
/// written for a moment, and a write that fails takes the file away again.
fn create_in_place(path: &Path, body: &[u8]) -> std::io::Result<bool> {
    let mut file = match create_new_private(path) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
        Err(e) => return Err(e),
    };
    let written = file.write_all(body).and_then(|()| file.sync_all());
    if let Err(e) = written {
        drop(file);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(true)
}

/// Make the private file `name` in the first of `dirs` that takes it, never
/// over a file that is there: its path, and whether this call made it
/// (`false`: a file of the name was there first). When none takes it, each
/// directory's reason.
pub fn create_file_in_first(dirs: &[PathBuf], name: &str, body: &[u8]) -> Result<(PathBuf, bool), String> {
    let mut reasons = Vec::new();
    for dir in dirs {
        let path = dir.join(name);
        match make_private_dir(dir).and_then(|()| create_private(&path, body)) {
            Ok(made) => return Ok((path, made)),
            Err(e) => reasons.push(format!("{}: {}", dir.display(), crate::text::io_words(&e))),
        }
    }
    Err(format!("no directory would take {name} ({})", reasons.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T-1343: a file at the name that a temporary file of this process had
    /// before (the pid and a counter) is another process's, of the same pid
    /// in another PID namespace: it is not removed.
    #[test]
    fn a_file_at_a_name_of_the_pid_stays() {
        let dir = super::super::new_temp_dir(&std::env::temp_dir(), "pod-core-own-pid").unwrap();
        let pid = std::process::id();
        let theirs: Vec<PathBuf> = (0..256).map(|n| dir.join(format!(".key.{pid}.{n}.tmp"))).collect();
        theirs.iter().for_each(|p| std::fs::write(p, b"theirs").unwrap());
        assert!(create_private(&dir.join("key"), b"ours").unwrap());
        assert!(!create_private(&dir.join("key"), b"again").unwrap(), "a file there is not replaced");
        assert_eq!(std::fs::read(dir.join("key")).unwrap(), b"ours");
        for p in &theirs {
            assert_eq!(std::fs::read(p).unwrap(), b"theirs", "{} stays", p.display());
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 257, "no temporary file stays");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A read that the system refuses, and a directory that takes no file,
    /// each say the words of the system with no code of Rust
    /// (" (os error N)"), after the path.
    #[cfg(unix)]
    #[test]
    fn a_refused_read_or_directory_says_the_words_of_the_system_alone() {
        // A name past NAME_MAX: ENAMETOOLONG, which is not "none there".
        let long = std::env::temp_dir().join("n".repeat(300));
        let e = read_own(&long, Others::Read).unwrap_err();
        assert!(e.starts_with(&long.display().to_string()) && !e.contains("os error"), "{e}");
        let dir = super::super::new_temp_dir(&std::env::temp_dir(), "pod-core-own-words").unwrap();
        let file = dir.join("file");
        std::fs::write(&file, b"a file, not a directory").unwrap();
        let e = create_file_in_first(&[file.join("sub")], "key", b"k").unwrap_err();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(e.contains(&file.join("sub").display().to_string()) && !e.contains("os error"), "{e}");
    }
}
