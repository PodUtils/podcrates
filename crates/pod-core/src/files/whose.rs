//! Whose a directory or an open file is. On Unix the uid of the owner says
//! it. On Windows what an administrator makes is owned by the group
//! Administrators, which stands for each of them: there the one account that
//! the access list lets write says it.

use std::fs::File;
use std::io;
use std::path::Path;

/// Whose a directory or a file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whose {
    Ours,
    /// Windows: the host owns it, and its list names no account that may
    /// change it.
    Nobody,
    /// Windows: the host owns it, and its list names this account.
    Unclear(String),
    /// Another user owns it: its SID, or its uid.
    Theirs(String),
}

impl Whose {
    /// The error of a caller that does not use the directory `dir`, where it
    /// is not this user's: whose it is, and how this user takes it.
    pub fn refusal(&self, dir: &Path) -> io::Error {
        let take =
            format!("if it is yours, take it as an administrator: icacls \"{}\" /setowner \"{}\"", dir.display(), me());
        let why = match self {
            Whose::Ours => "the directory belongs to this user".to_string(),
            Whose::Theirs(who) => format!("the directory belongs to another user ({who})"),
            Whose::Unclear(who) => {
                format!("the directory belongs to the administrators, and its access list names {who}; {take}")
            }
            Whose::Nobody => {
                format!("the directory belongs to the administrators, and its access list names no user; {take}")
            }
        };
        io::Error::new(io::ErrorKind::PermissionDenied, why)
    }
}

/// This user as `icacls` takes it: by the SID, as the name can be of two
/// accounts, and that of SYSTEM is not in `%USERNAME%`.
fn me() -> String {
    #[cfg(windows)]
    if let Ok(sid) = super::closed_win::user_sid() {
        return format!("*{sid}");
    }
    "%USERNAME%".into()
}

/// `dir` made, or found, as a directory of this user alone, for what gives
/// orders to processes of this user (the home of a daemon). It differs from
/// [`super::private_dir`] on Windows, where that one lets the group
/// Administrators in: here two administrators are two users. Ask
/// [`dir_owner`] first whether one that names nobody may be taken.
pub fn own_dir(dir: &Path) -> io::Result<()> {
    #[cfg(windows)]
    {
        super::dir_win::make_own_dir(dir)
    }
    #[cfg(not(windows))]
    {
        super::make_private_dir(dir)
    }
}

/// Whose the directory `dir` is; a link at its end is followed, and nothing
/// is changed.
pub fn dir_owner(dir: &Path) -> io::Result<Whose> {
    #[cfg(windows)]
    {
        super::dir_win::dir_owner(dir)
    }
    #[cfg(unix)]
    {
        Ok(of_uid(&std::fs::metadata(dir)?))
    }
    #[cfg(not(any(unix, windows)))]
    {
        std::fs::metadata(dir).map(|_| Whose::Ours)
    }
}

/// Whose the open file `file` is.
pub fn file_owner(file: &File) -> io::Result<Whose> {
    #[cfg(windows)]
    {
        super::closed_win::file_owner(file)
    }
    #[cfg(unix)]
    {
        Ok(of_uid(&file.metadata()?))
    }
    #[cfg(not(any(unix, windows)))]
    {
        file.metadata().map(|_| Whose::Ours)
    }
}

#[cfg(unix)]
fn of_uid(meta: &std::fs::Metadata) -> Whose {
    let uid = std::os::unix::fs::MetadataExt::uid(meta);
    if uid == super::euid() { Whose::Ours } else { Whose::Theirs(format!("uid {uid}")) }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// The directory and the file that this test makes are this user's, and
    /// the root directory is root's.
    #[test]
    fn the_uid_says_whose_a_directory_and_a_file_are() {
        let dir = crate::files::new_temp_dir(&std::env::temp_dir(), "pod-core-whose").unwrap();
        own_dir(&dir.join("own")).unwrap();
        assert_eq!(dir_owner(&dir.join("own")).unwrap(), Whose::Ours);
        std::fs::write(dir.join("file"), "x").unwrap();
        assert_eq!(file_owner(&File::open(dir.join("file")).unwrap()).unwrap(), Whose::Ours);
        std::fs::remove_dir_all(&dir).unwrap();
        let root = match std::os::unix::fs::MetadataExt::uid(&std::fs::metadata("/").unwrap()) {
            uid if uid == crate::files::euid() => Whose::Ours,
            uid => Whose::Theirs(format!("uid {uid}")),
        };
        assert_eq!(dir_owner(Path::new("/")).unwrap(), root);
    }
}
