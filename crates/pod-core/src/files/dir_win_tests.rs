//! The check and the change of an access list on one open handle, and the
//! entries of a list that a tool with no words for them cannot make.

use super::super::closed::judge;
use super::super::closed_win::{create_new_listed, sid_of_account};
use super::super::{Others, closed, new_temp_dir};
use super::*;

fn list_of(dir: &Path) -> Vec<String> {
    let (open, _) = open_dir(dir, &[0]).unwrap();
    acl_of(&open).unwrap().entries.unwrap().into_iter().map(|e| e.sid).collect()
}

/// The directory that was checked gets the list, also when another one has
/// its name by then.
#[test]
fn the_list_goes_to_the_open_directory_and_not_to_its_name() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-handle").unwrap();
    let (name, moved) = (top.join("dir"), top.join("moved"));
    let user = user_sid().unwrap();
    let open_to_users = descriptor(&format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;BU)")).unwrap();
    create(&name, &open_to_users).unwrap();
    let swap = || {
        std::fs::rename(&name, &moved).unwrap();
        create(&name, &open_to_users).unwrap();
    };
    make_private_with(&name, swap).unwrap();
    assert!(!list_of(&moved).iter().any(|sid| sid == "S-1-5-32-545"), "the directory of the check is closed");
    assert!(list_of(&name).iter().any(|sid| sid == "S-1-5-32-545"), "the other one is as it was");
    std::fs::remove_dir_all(&top).unwrap();
}

/// A link at the end of the path is not followed, and what it names keeps its
/// list. A junction needs no privilege.
#[test]
fn a_junction_is_refused_and_its_target_stays() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-link").unwrap();
    let (target, link) = (top.join("target"), top.join("link"));
    let user = user_sid().unwrap();
    create(&target, &descriptor(&format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;BU)")).unwrap()).unwrap();
    let made = std::process::Command::new("cmd").args(["/C", "mklink", "/J"]).arg(&link).arg(&target).output().unwrap();
    assert!(made.status.success(), "{}", String::from_utf8_lossy(&made.stderr));
    for make in [make_private_dir, make_own_dir] {
        let e = make(&link).unwrap_err();
        assert!(e.to_string().contains("a symbolic link"), "{e}");
    }
    assert!(list_of(&target).iter().any(|sid| sid == "S-1-5-32-545"), "the target is as it was");
    std::fs::remove_dir(&link).unwrap();
    std::fs::remove_dir_all(&top).unwrap();
}

/// What another administrator made is owned by their group and names that one:
/// it is refused, and its list stays. One of the group that names nobody can
/// be taken.
#[test]
fn a_directory_that_names_another_administrator_is_refused_and_stays() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-unclear").unwrap();
    let dir = top.join("dir");
    let theirs = "S-1-5-21-1-2-3-1001";
    match create(&dir, &descriptor(&format!("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;{theirs})")).unwrap())
    {
        Ok(()) => {
            assert_eq!(dir_owner(&dir).unwrap(), Whose::Unclear(theirs.into()));
            for make in [make_private_dir, make_own_dir] {
                let e = make(&dir).unwrap_err();
                assert_eq!(e.kind(), io::ErrorKind::PermissionDenied);
                assert!(e.to_string().contains(&format!("its access list names {theirs}")), "{e}");
            }
            assert_eq!(list_of(&dir), ["S-1-5-18", "S-1-5-32-544", theirs]);
        }
        Err(e) => eprintln!("skipped: only an administrator gives a directory to their group: {e}"),
    }
    std::fs::remove_dir_all(&top).unwrap();
}

/// A directory whose list opens its new files alone gets a list of its own;
/// one that names the owner by OWNER RIGHTS, as CPython makes it, stays.
#[test]
fn what_the_children_take_is_of_the_directory() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-children").unwrap();
    let user = user_sid().unwrap();
    let (open, python) = (top.join("open"), top.join("python"));
    create(&open, &descriptor(&format!("D:P(A;OICI;FA;;;{user})(A;OICIIO;GR;;;BU)")).unwrap()).unwrap();
    make_private_dir(&open).unwrap();
    std::fs::write(open.join("file"), "x").unwrap();
    closed(&open.join("file"), &File::open(open.join("file")).unwrap(), Others::NoAccess).unwrap();
    // The owner is this user, where an administrator makes it too.
    create(&python, &descriptor(&format!("O:{user}D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;FA;;;OW)")).unwrap())
        .unwrap();
    make_private_dir(&python).unwrap();
    assert_eq!(list_of(&python), ["S-1-5-18", "S-1-5-32-544", "S-1-3-4"], "its list stays");
    drop(create_new_listed(&python.join("file"), &format!("O:{user}D:(A;;FA;;;OW)")).unwrap());
    closed(&python.join("file"), &File::open(python.join("file")).unwrap(), Others::NoAccess).unwrap();
    std::fs::remove_dir_all(&top).unwrap();
}

/// The directory of the account of a service stays as it is, and the words of
/// the refusal give it to this user.
#[test]
fn a_directory_of_a_service_is_refused_and_the_words_take_it() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-service").unwrap();
    let dir = top.join("dir");
    match create(&dir, &descriptor("O:BAD:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1301bf;;;LS)").unwrap()) {
        Ok(()) => {
            let why = make_private_dir(&dir).unwrap_err().to_string();
            assert!(why.contains("its access list names S-1-5-19"), "{why}");
            assert_eq!(list_of(&dir), ["S-1-5-18", "S-1-5-32-544", "S-1-5-19"]);
            let (_, take) = why.split_once("as an administrator: ").unwrap();
            let take = format!("{take}; exit $LASTEXITCODE");
            let args = ["-NoProfile", "-NonInteractive", "-Command", &take];
            let ran = std::process::Command::new("powershell").args(args).output().unwrap();
            assert!(ran.status.success(), "{take}: {}", String::from_utf8_lossy(&ran.stderr));
            make_private_dir(&dir).unwrap();
            assert_eq!(list_of(&dir), ["S-1-5-18", "S-1-5-32-544", user_sid().unwrap()]);
        }
        Err(e) => eprintln!("skipped: only an administrator gives a directory to their group: {e}"),
    }
    std::fs::remove_dir_all(&top).unwrap();
}

/// Each missing directory is made with its list, so none of them is open to
/// those whom the directory above lets in.
#[test]
fn each_directory_made_is_private() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-dir-made").unwrap();
    let shared = top.join("shared");
    let user = user_sid().unwrap();
    create(&shared, &descriptor(&format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;BU)")).unwrap()).unwrap();
    let private = |dir: &Path| {
        let (open, _) = open_dir(dir, &[0]).unwrap();
        judge(&acl_of(&open).unwrap(), user, Others::NoAccess).unwrap_or_else(|why| panic!("{}: {why}", dir.display()))
    };
    make_private_dir(&shared.join("a").join("b")).unwrap();
    private(&shared.join("a"));
    private(&shared.join("a").join("b"));
    assert_eq!(make_dirs(&shared.join("c").join("d")).unwrap(), [shared.join("c"), shared.join("c").join("d")]);
    private(&shared.join("c"));
    assert_eq!(make_dirs(&shared.join("c")).unwrap(), Vec::<PathBuf>::new());
    make_own_dir(&shared.join("e").join("f")).unwrap();
    private(&shared.join("e"));
    let (own, _) = open_dir(&shared.join("e").join("f"), &[0]).unwrap();
    assert!(alone(&acl_of(&own).unwrap(), user));
    std::fs::remove_dir_all(&top).unwrap();
}

/// An entry with a condition lets its principal in when the condition holds,
/// so the file is not closed.
#[test]
fn an_entry_with_a_condition_opens_a_file() {
    let top = new_temp_dir(&std::env::temp_dir(), "pod-core-condition").unwrap();
    let path = top.join("file");
    let user = user_sid().unwrap();
    let list = format!("D:P(A;;FA;;;{user})(XA;;FA;;;WD;(Member_of {{SID(BU)}}))");
    drop(create_new_listed(&path, &list).unwrap());
    let why = closed(&path, &File::open(&path).unwrap(), Others::Read).unwrap_err();
    assert!(why.contains("S-1-1-0 (under a condition) may write it"), "{why}");
    std::fs::remove_dir_all(&top).unwrap();
}

#[test]
fn an_account_has_its_sid() {
    assert_eq!(sid_of_account("NT AUTHORITY\\SYSTEM").unwrap(), "S-1-5-18");
    assert!(sid_of_account("no-such-domain\\no such account").is_err());
}
