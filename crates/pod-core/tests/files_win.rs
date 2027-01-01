//! Whose a directory is on Windows, and what a replace gives to others. A
//! test that gives a directory to another user needs an administrator, as the
//! jobs of Windows in nightly.yml have.

#![cfg(windows)]

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

use pod_core::files::{
    Mode, Others, Whose, dir_owner, file_owner, new_temp_dir, open_closed, own_dir, private_dir, read_own, replace,
};

/// LocalService: an account that is not this user, and that owns no host.
const OTHER: &str = "S-1-5-19";
const ADMINISTRATORS: &str = "S-1-5-32-544";

fn icacls(file: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("icacls").arg(file).args(args).output().expect("icacls runs");
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    if out.status.success() { Ok(text) } else { Err(text) }
}

fn scratch(tag: &str) -> PathBuf {
    new_temp_dir(&std::env::temp_dir(), &format!("pod-core-win-{tag}")).unwrap()
}

/// The directory `dir`, with `list` granted and the owner `owner`; false,
/// with a line, where this user cannot give a directory to another one.
fn given(dir: &Path, grants: &[&str], owner: &str) -> bool {
    std::fs::create_dir(dir).unwrap();
    for grant in grants {
        icacls(dir, &["/grant", grant]).unwrap();
    }
    let given = icacls(dir, &["/setowner", &format!("*{owner}")]);
    if let Err(why) = &given {
        eprintln!("skipped: only an administrator gives a directory to another user: {}", why.trim());
    }
    given.is_ok()
}

/// A directory of another user is refused, and its owner and its list stay,
/// also when an administrator asks.
#[test]
fn a_directory_of_another_user_is_refused_and_keeps_its_list() {
    let top = scratch("theirs");
    let dir = top.join("dir");
    if given(&dir, &["*S-1-5-32-545:(OI)(CI)(RX)", "*S-1-5-18:(OI)(CI)(F)"], OTHER) {
        // The list of the scratch directory names this user: only the grants stay.
        icacls(&dir, &["/inheritance:r"]).unwrap();
        let before = icacls(&dir, &[]).unwrap();
        for make in [private_dir, own_dir] {
            let e = make(&dir).unwrap_err();
            assert_eq!(e.kind(), std::io::ErrorKind::PermissionDenied);
            assert!(e.to_string().contains("another user (S-1-5-19)"), "{e}");
        }
        assert_eq!(icacls(&dir, &[]).unwrap(), before, "the list is as it was");
        assert_eq!(dir_owner(&dir).unwrap(), Whose::Theirs(OTHER.into()), "the owner is as it was");
    }
    // The directory above lets this user delete it.
    std::fs::remove_dir(&dir).unwrap();
    std::fs::remove_dir_all(&top).unwrap();
}

/// A directory of the administrators that names no account can be taken.
/// `private_dir` closes it, and `own_dir` also makes this user its owner.
#[test]
fn a_directory_that_names_nobody_is_taken() {
    let top = scratch("nobody");
    for make in [private_dir, own_dir] {
        let dir = top.join("dir");
        if !given(&dir, &["*S-1-5-32-545:(OI)(CI)(RX)", "*S-1-5-32-544:(OI)(CI)(F)"], ADMINISTRATORS) {
            break;
        }
        icacls(&dir, &["/inheritance:r"]).unwrap();
        assert_eq!(dir_owner(&dir).unwrap(), Whose::Nobody);
        make(&dir).unwrap();
        assert_eq!(dir_owner(&dir).unwrap(), Whose::Ours);
        std::fs::write(dir.join("file"), "x").unwrap();
        open_closed(&dir.join("file"), Others::NoAccess).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::remove_dir_all(&top).unwrap();
}

/// Run each command of a remedy, in the shell of Windows that `shell` starts.
fn run(remedy: &str, shell: &str) {
    for command in remedy.split(", then ") {
        let mut cmd = Command::new(shell);
        match shell {
            "cmd" => cmd.raw_arg(format!("/D /S /C \"{command}\"")),
            _ => cmd.args(["-NoProfile", "-NonInteractive", "-Command"]).arg(format!("{command}; exit $LASTEXITCODE")),
        };
        let ran = cmd.output().unwrap();
        assert!(ran.status.success(), "{shell}: {command}: {}", String::from_utf8_lossy(&ran.stderr));
    }
}

/// The remedy of a file that others may read takes the right to write from
/// those who have it, and nobody loses the right to read and run it.
#[test]
fn the_remedy_of_a_file_that_others_may_read_keeps_the_readers() {
    let top = scratch("readers");
    let dir = top.join("dir");
    std::fs::create_dir(&dir).unwrap();
    icacls(&dir, &["/grant", "*S-1-5-32-545:(OI)(CI)(M)", "*S-1-5-32-546:(OI)(CI)(RX)"]).unwrap();
    for shell in ["cmd", "powershell"] {
        let file = dir.join(format!("a file of {shell}"));
        std::fs::write(&file, "x").unwrap();
        icacls(&file, &["/grant", "*S-1-1-0:(W)"]).unwrap();
        let why = open_closed(&file, Others::Read).unwrap_err();
        let (_, remedy) = why.split_once("let them read it alone: ").unwrap();
        run(remedy, shell);
        open_closed(&file, Others::Read).unwrap();
        for reader in ["S-1-5-32-545", "S-1-5-32-546", "S-1-5-18"] {
            let found = icacls(&file, &["/findsid", &format!("*{reader}")]).unwrap();
            assert!(found.contains("SID Found"), "{reader} can read the file: {found}");
        }
    }
    std::fs::remove_dir_all(&top).unwrap();
}

/// The remedy that a refusal names closes the file, also where an entry of
/// the file itself opens it; the refusal of another user's file names none.
#[test]
fn the_remedy_of_a_refusal_works() {
    let top = scratch("remedy");
    let file = top.join("a file");
    std::fs::write(&file, "x").unwrap();
    for (grant, shell) in [("*S-1-5-32-545:(R)", "cmd"), ("*S-1-1-0:(F)", "powershell")] {
        icacls(&file, &["/grant", grant]).unwrap();
        let why = open_closed(&file, Others::NoAccess).unwrap_err();
        let (_, remedy) = why.split_once("make it private: ").unwrap();
        run(remedy, shell);
        open_closed(&file, Others::NoAccess).unwrap();
        assert_eq!(std::fs::read(&file).unwrap(), b"x");
    }
    if icacls(&file, &["/setowner", &format!("*{OTHER}")]).is_ok() {
        let why = open_closed(&file, Others::NoAccess).unwrap_err();
        assert!(why.contains("another user's") && !why.contains("icacls"), "{why}");
        assert_eq!(file_owner(&std::fs::File::open(&file).unwrap()).unwrap(), Whose::Theirs(OTHER.into()));
    }
    std::fs::remove_dir_all(&top).unwrap();
}

/// A replace that keeps who may read the file opens it to nobody else: here
/// the group Guests alone could read it.
#[test]
fn mode_keep_opens_a_file_to_nobody_new() {
    let top = scratch("keep");
    let file = top.join("config");
    std::fs::write(&file, "old").unwrap();
    icacls(&file, &["/grant", "*S-1-5-32-546:(M)"]).unwrap();
    replace(&file, b"new", Mode::Keep).unwrap();
    let list = icacls(&file, &["/findsid", "*S-1-1-0"]).unwrap();
    assert!(!list.contains("SID Found"), "Everyone may not read it: {list}");
    assert_eq!(read_own(&file, Others::Read).unwrap().as_deref(), Some("new"), "nobody else may change it");
    let why = read_own(&file, Others::NoAccess).unwrap_err();
    assert!(why.contains("others can read it: the group Guests"), "who could read it still can: {why}");
    std::fs::remove_dir_all(&top).unwrap();
}

/// `open_closed` takes a plain file of this user alone.
#[test]
fn open_closed_refuses_a_directory() {
    let top = scratch("open");
    assert!(open_closed(&top, Others::Read).is_err());
    std::fs::remove_dir_all(&top).unwrap();
}
