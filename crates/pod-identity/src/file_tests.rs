use super::*;
use pod_core::entropy::OsEntropy;
use std::io::{Error, ErrorKind};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-identity-file-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A stat that is refused for the paths under `shut`, as a directory that
/// this user may not search refuses it.
fn shut(shut: PathBuf) -> impl Fn(&Path) -> std::io::Result<()> {
    move |p| {
        if p.starts_with(&shut) {
            Err(Error::from(ErrorKind::PermissionDenied))
        } else {
            std::fs::symlink_metadata(p).map(|_| ())
        }
    }
}

#[test]
fn a_place_that_this_user_may_not_enter_is_passed_over() {
    let root = scratch("denied");
    let (closed, open) = (root.join("closed"), root.join("open"));
    std::fs::create_dir_all(&closed).unwrap();
    std::fs::create_dir_all(&open).unwrap();
    let place = node_place("lab");
    // The cache's first place is the writable one: a place of the read list
    // that is shut comes before it.
    let (dirs, kept) = ([open.clone()], [closed.clone(), open.clone()]);
    let key = load_probed(&kept, &dirs, &place, &mut OsEntropy, &shut(closed.clone())).unwrap();
    assert!(key.made);
    assert_eq!(key.path, Some(open.join(node_file("lab"))), "the key is made in the first place that takes it");
    // The key is read from the next place that this user may enter.
    let again = load_probed(&kept, &dirs, &place, &mut OsEntropy, &shut(closed)).unwrap();
    assert!(!again.made);
    assert_eq!(again.identity.public(), key.identity.public());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_file_that_is_there_and_refused_still_ends_the_search() {
    let root = scratch("refused");
    let (first, second) = (root.join("first"), root.join("second"));
    std::fs::create_dir_all(&first).unwrap();
    std::fs::create_dir_all(&second).unwrap();
    std::fs::write(first.join(node_file("lab")), "not a key\n").unwrap();
    let dirs = [first.clone(), second.clone()];
    let refused =
        load_probed(&dirs, &dirs, &node_place("lab"), &mut OsEntropy, &|p| std::fs::symlink_metadata(p).map(|_| ()));
    assert!(refused.is_err(), "a file that is not a key is an error");
    assert!(!second.join(node_file("lab")).exists(), "no new key is made");
    let _ = std::fs::remove_dir_all(&root);
}
