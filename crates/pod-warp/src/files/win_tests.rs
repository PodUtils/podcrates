//! The access list of an identity file on Windows, in the place of the owner
//! and the mode of Unix.

use super::*;

/// LocalService: a user that is not this one.
const OTHER: &str = "*S-1-5-19";

fn icacls(path: &Path, args: &[&str]) -> bool {
    std::process::Command::new("icacls").arg(path).args(args).output().unwrap().status.success()
}

/// A written file is private, with its directory, whatever the directory
/// above lets in; one that others can read is a `Permission` failure.
#[test]
fn an_identity_that_others_can_read_is_a_permission_error() {
    let dir = crate::test_dir("win-loose");
    assert!(icacls(&dir, &["/grant", "*S-1-5-32-545:(OI)(CI)(M)"]));
    let path = dir.join("state").join("warp.json");
    write_private(&path, b"{}").unwrap();
    assert!(!check_private(&path, Foreign::Refuse).unwrap());
    std::fs::write(dir.join("state").join("plain"), b"x").unwrap();
    assert!(!check_private(&dir.join("state").join("plain"), Foreign::Refuse).unwrap(), "its directory is private");
    assert!(icacls(&path, &["/grant", "*S-1-5-32-545:(R)"]));
    for foreign in [Foreign::Refuse, Foreign::Allow] {
        let err = check_private(&path, foreign).unwrap_err();
        assert_eq!(err.class, Class::Permission, "{err}");
        assert!(err.to_string().contains("others can read it: the group Users"), "{err}");
    }
    assert_eq!(check_private(&dir, Foreign::Refuse).unwrap_err().class, Class::Usage);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A file of another user is read with the consent of the caller alone, and
/// not when a third one can read it. An administrator gives a file to another.
#[test]
fn a_foreign_identity_is_read_with_consent() {
    let dir = crate::test_dir("win-foreign");
    let path = dir.join("warp.json");
    write_private(&path, b"{}").unwrap();
    if icacls(&path, &["/grant", &format!("{OTHER}:(F)")]) && icacls(&path, &["/setowner", OTHER]) {
        let err = check_private(&path, Foreign::Refuse).unwrap_err();
        assert_eq!(err.class, Class::Permission, "{err}");
        assert!(err.to_string().contains("another user's"), "{err}");
        assert!(check_private(&path, Foreign::Allow).unwrap(), "a foreign file");
        assert!(icacls(&path, &["/grant", "*S-1-5-32-545:(R)"]));
        assert_eq!(check_private(&path, Foreign::Allow).unwrap_err().class, Class::Permission);
    } else {
        eprintln!("skipped: only an administrator gives a file to another user");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}
