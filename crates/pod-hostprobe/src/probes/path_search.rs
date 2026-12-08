use std::ffi::OsStr;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// The search path of `execvp` when `PATH` is not set.
const DEFAULT_PATH: &str = "/bin:/usr/bin";

/// What `stat` of one candidate gave: a file with its mode, or the error.
pub(super) type Stat = io::Result<(bool, u32)>;

/// The result of a search of `PATH` for one program name.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Search {
    /// The path to spawn. A file with no execute bit is returned only when
    /// no directory holds an executable one, so the spawn gives the denial.
    Found(PathBuf),
    /// No file of the name. Each directory that refused the search (`EACCES`
    /// of `stat`) is listed: it can hold the file.
    Absent { refused: Vec<PathBuf> },
}

/// Search `path` for `name` like `execvp`, with the real file system.
pub(super) fn search(name: &str, path: Option<&OsStr>) -> Search {
    search_with(name, path, |p| std::fs::metadata(p).map(|m| (m.is_file(), m.permissions().mode())))
}

/// [`search`] with `stat` given by the caller, so a test needs no directory
/// that refuses the search (root is never refused).
pub(super) fn search_with(name: &str, path: Option<&OsStr>, stat: impl Fn(&Path) -> Stat) -> Search {
    let list = path.map_or_else(|| DEFAULT_PATH.into(), OsStr::to_os_string);
    let mut refused: Vec<PathBuf> = Vec::new();
    let mut plain: Option<PathBuf> = None;
    for dir in std::env::split_paths(&list) {
        // An empty entry is the working directory.
        let dir = if dir.as_os_str().is_empty() { PathBuf::from(".") } else { dir };
        let file = dir.join(name);
        match stat(&file) {
            Ok((true, mode)) if mode & 0o111 != 0 => return Search::Found(file),
            Ok((true, _)) => {
                plain.get_or_insert(file);
            }
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => refused.push(dir),
            _ => {}
        }
    }
    match plain {
        Some(file) => Search::Found(file),
        None => Search::Absent { refused },
    }
}

#[cfg(test)]
mod tests;
