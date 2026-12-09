use super::*;
use crate::verdict::Verdict;

fn temp_base(tag: &str) -> PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), &format!("hostprobe-{tag}")).expect("a base dir")
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    v.sort();
    v
}

/// Two censuses at once make two directories: no name is shared, and each
/// directory is gone after its probe.
#[test]
fn two_censuses_at_once_do_not_collide() {
    let (first, second) = std::thread::scope(|s| {
        let run = || {
            let mut paths = Vec::new();
            for _ in 0..20 {
                let scratch = Scratch::new().expect("a scratch dir");
                assert!(scratch.dir.is_dir());
                paths.push(scratch.dir.clone());
            }
            paths
        };
        let a = s.spawn(run);
        let b = s.spawn(run);
        (a.join().unwrap(), b.join().unwrap())
    });
    let mut all: Vec<&PathBuf> = first.iter().chain(&second).collect();
    let count = all.len();
    all.sort();
    all.dedup();
    assert_eq!(all.len(), count, "two probes took one directory");
    assert!(all.iter().all(|p| !p.exists()), "a directory stays after its probe");
}

/// The directory goes on a panic too.
#[test]
fn the_directory_goes_on_a_panic() {
    let dir = std::sync::Mutex::new(None);
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let scratch = Scratch::new().expect("a scratch dir");
        *dir.lock().unwrap() = Some(scratch.dir.clone());
        panic!("a probe body panics");
    }));
    assert!(r.is_err());
    let dir = dir.lock().unwrap().take().expect("a path");
    assert!(!dir.exists(), "{}", dir.display());
}

/// A failed unlink is a note of the row, with the path that stays; the
/// verdict of the call does not change. The unlink is injected, so the test
/// holds as root, which no mode refuses.
#[test]
fn a_failed_unlink_is_named_in_the_row() {
    let base = temp_base("unlink");
    let dir = base.join("pod-hostprobe-0123456789abcdef");
    std::fs::create_dir(&dir).unwrap();
    let node = dir.join("nodprobe-1");
    std::fs::write(&node, b"").unwrap();
    let mut scratch = Scratch { dir: dir.clone(), kept: false };
    let out = scratch.finish_with(Outcome::ok(), node.to_str().unwrap(), |_| Err(sys::EBUSY));
    assert_eq!(out.verdict, Verdict::Ok);
    assert!(out.reason.contains("stays: unlink failed with EBUSY"), "{}", out.reason);
    let stale = stale_in(&base, pod_core::files::euid()).expect("the directory is renamed");
    assert!(out.reason.starts_with(&stale.join("nodprobe-1").display().to_string()), "{}", out.reason);
    assert!(stale.join("nodprobe-1").exists());
    drop(scratch);
    assert_eq!(names(&base).len(), 1, "{:?}", names(&base));
    let _ = std::fs::remove_dir_all(&base);
}

/// A real unlink that fails: a path in a directory that does not exist
/// gives ENOENT, which is no fault; a directory at the path gives a fault.
#[test]
fn the_real_unlink_names_a_fault_and_forgives_a_gone_file() {
    let base = temp_base("real");
    assert_eq!(unscratch(base.join("gone").to_str().unwrap()), Ok(()));
    let sub = base.join("sub");
    std::fs::create_dir(&sub).unwrap();
    let out = finish_path(Outcome::denied(sys::EPERM), sub.to_str().unwrap());
    assert_eq!(out.verdict, Verdict::Denied);
    assert!(out.reason.contains(&format!("{} stays", sub.display())), "{}", out.reason);
    let _ = std::fs::remove_dir_all(&base);
}

/// A stale directory of this user is found, one of another user is not,
/// and a plain file of the name is not a directory.
#[test]
fn a_stale_directory_of_the_user_is_found() {
    let base = temp_base("stale");
    let me = pod_core::files::euid();
    assert_eq!(stale_in(&base, me), None);
    std::fs::write(base.join("pod-hostprobe-stale-file"), b"").unwrap();
    assert_eq!(stale_in(&base, me), None);
    let dir = base.join("pod-hostprobe-stale-0123456789abcdef");
    std::fs::create_dir(&dir).unwrap();
    assert_eq!(stale_in(&base, me), Some(dir));
    assert_eq!(stale_in(&base, me.wrapping_add(1)), None);
    let _ = std::fs::remove_dir_all(&base);
}
