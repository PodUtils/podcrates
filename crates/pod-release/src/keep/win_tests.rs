//! An update and a rollback on Windows, with the `curl.exe` of the system in
//! the place of a binary: it answers `--version` with `curl VERSION`.

use super::*;
use crate::replace::{Stopped, replace};

const USERS: &str = "S-1-5-32-545";

fn expect<'a>() -> Expect<'a> {
    Expect { program: "curl", version: None, limit: trial::LIMIT }
}

fn curl() -> Vec<u8> {
    let root = std::env::var_os("SystemRoot").expect("the directory of Windows");
    fs::read(Path::new(&root).join("System32").join("curl.exe")).expect("the curl of Windows")
}

fn icacls(path: &Path, args: &[&str]) {
    let out = std::process::Command::new("icacls").arg(path).args(args).output().unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stdout));
}

/// A directory that only this user can change, also where the temporary one
/// lets others in.
fn private() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    pod_core::files::private_dir(dir.path()).unwrap();
    dir
}

/// A directory whose list lets the group Users change each file in it, as a
/// new directory at the root of a drive does for the authenticated users.
fn shared() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    icacls(dir.path(), &["/grant", &format!("*{USERS}:(OI)(CI)(M)")]);
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    names
}

/// A kept binary that other users can write does not run and is not put back;
/// the words name who can write it, and a private one goes back.
#[test]
fn a_kept_binary_that_others_can_write_is_refused() {
    let dir = private();
    let path = dir.path().join("curl.exe");
    let prev = prev_of(&path);
    fs::write(&path, b"in place").unwrap();
    fs::write(&prev, curl()).unwrap();
    icacls(&prev, &["/grant", &format!("*{USERS}:(M)")]);
    match rollback(&path, &expect()) {
        Err(Error::Refused(why)) => {
            assert!(why.contains("others can change it: the group Users") && why.contains("icacls"), "{why}");
            assert!(!why.contains("changed after") && !why.contains("does not run"), "{why}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(fallback(&path, &expect()), None, "a supervisor does not start it");
    assert_eq!(fs::read(&path).unwrap(), b"in place");
    // Who may only read it changes nothing.
    icacls(&prev, &["/remove:g", &format!("*{USERS}"), "/grant", &format!("*{USERS}:(RX)")]);
    assert_eq!(fallback(&path, &expect()), Some(prev.clone()));
    assert!(rollback(&path, &expect()).unwrap().said.starts_with("curl "));
    assert_eq!(fs::read(&prev).unwrap(), b"in place");
}

/// In a directory that lets others write each file, an update writes a binary
/// that they cannot write and keeps one that they cannot write, and the way
/// back and the way forward again work. Others can still run both.
#[test]
fn an_update_in_a_shared_directory_goes_back_and_forward() {
    let dir = shared();
    let path = dir.path().join("curl.exe");
    fs::write(&path, curl()).unwrap();
    assert!(only_ours(&path).is_err(), "the directory lets others write a plain file");
    let new = curl();
    let tried = |file: &Path| {
        only_ours(file).expect("nobody else can write the new file before its trial");
        trial::check(file, &expect())
    };
    let replaced = replace(&path, &new, &tried).unwrap();
    assert_eq!(replaced.prev, Ok(prev_of(&path)));
    for _ in 0..2 {
        for file in [&path, &prev_of(&path)] {
            only_ours(file).unwrap();
            let list = std::process::Command::new("icacls").arg(file).output().unwrap();
            let list = String::from_utf8_lossy(&list.stdout).into_owned();
            assert!(list.contains(":(RX)"), "others run it: {list}");
        }
        assert_eq!(names(dir.path()), ["curl.exe", "curl.prev.exe"], "no other file stays");
        rollback(&path, &expect()).unwrap();
    }
}

/// The binary in place that others can write is kept with no such right by a
/// rollback too.
#[test]
fn a_rollback_keeps_a_binary_that_only_this_user_can_write() {
    let dir = private();
    let path = dir.path().join("curl.exe");
    let prev = prev_of(&path);
    fs::write(&path, b"in place").unwrap();
    fs::write(&prev, curl()).unwrap();
    icacls(&path, &["/grant", &format!("*{USERS}:(M)")]);
    assert_eq!(rollback(&path, &expect()).unwrap().kept, Ok(prev.clone()));
    only_ours(&prev).unwrap();
    assert_eq!(fs::read(&prev).unwrap(), b"in place");
    assert_eq!(names(dir.path()), ["curl.exe", "curl.prev.exe"]);
}

/// A file that another process puts at the name of the new one after its trial
/// is not installed, as on Unix.
#[test]
fn a_file_swapped_after_the_trial_is_not_installed() {
    let dir = private();
    let path = dir.path().join("curl.exe");
    fs::write(&path, b"old").unwrap();
    let swaps = |temp: &Path| -> Result<String, String> {
        let other = temp.with_file_name("swapped");
        fs::write(&other, b"swapped").unwrap();
        fs::rename(&other, temp).unwrap();
        Ok("curl 9.9.9".into())
    };
    match replace(&path, b"new", &swaps) {
        Err(Stopped::Trial(why)) => assert!(why.contains("changed after its trial run"), "{why}"),
        other => panic!("refused after its trial, not {other:?}"),
    }
    assert_eq!(fs::read(&path).unwrap(), b"old");
    assert_eq!(names(dir.path()), ["curl.exe"]);
}
