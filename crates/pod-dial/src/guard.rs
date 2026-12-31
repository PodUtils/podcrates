//! Whether another user of the host can change what a dial trusts: the program
//! of the command, and the file of a certificate authority. The config and the
//! secrets are private files, which `pod_core::files::read_secret` checks.

use std::path::Path;

use crate::Error;

/// Refused where each user of the host can change the file or the directory
/// `path`, or put another file in its place. It is looked at before each use, as
/// the file can be another one than before.
#[cfg(unix)]
pub(crate) fn guarded(path: &Path) -> Result<(), Error> {
    use std::os::unix::fs::MetadataExt as _;
    const ALL_WRITE: u32 = 0o002;
    /// In such a directory (`/tmp`), each file is changed by its owner alone.
    const STICKY: u32 = 0o1000;
    let above = path.parent().filter(|above| !above.as_os_str().is_empty());
    for path in [Some(path), above].into_iter().flatten() {
        // What is not there is the error of its use.
        let Ok(meta) = std::fs::metadata(path) else { continue };
        let open = meta.mode() & ALL_WRITE != 0 && !(meta.is_dir() && meta.mode() & STICKY != 0);
        if open {
            let words = format!("{}: each user of this host can change it; chmod o-w", path.display());
            return Err(Error::config(words));
        }
    }
    Ok(())
}

/// Windows: the access list of a file that is not secret is not read.
#[cfg(not(unix))]
pub(crate) fn guarded(_path: &Path) -> Result<(), Error> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt as _;

    use super::*;
    use crate::testing::Dir;

    #[test]
    fn what_each_user_can_change_is_refused() {
        let dir = Dir::new("guard");
        let file = dir.file("ca.pem", "x");
        let mode = |path: &Path, mode| std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
        guarded(&file).unwrap();
        guarded(&dir.0.join("none")).unwrap();
        for (path, open, good) in [(&file, 0o646, 0o664), (&dir.0, 0o777, 0o1777)] {
            mode(path, open);
            let e = guarded(&file).unwrap_err();
            assert_eq!((e.word(), e.exit_code()), ("config", 78), "{e}");
            mode(path, good);
            guarded(&file).unwrap();
        }
    }
}
