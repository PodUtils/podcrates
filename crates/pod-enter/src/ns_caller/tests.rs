use std::path::{Path, PathBuf};

use super::*;

/// A fresh directory of this test.
pub(crate) fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pod-enter-ns-caller-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn cbuf(p: &Path) -> CBuf {
    CBuf::new(p.to_str().unwrap()).unwrap()
}

/// Run `body` in a thread of its own in a private mount namespace: the
/// binds of the test do not reach the host. `false`, with a skip line,
/// where the kernel refuses the namespace (a caller with no
/// `CAP_SYS_ADMIN`).
pub(crate) fn in_own_mounts(body: impl FnOnce() + Send + 'static) -> bool {
    let run = std::thread::spawn(move || {
        if let Err(e) = sys::unshare(sys::CLONE_NEWNS) {
            pod_testkit::host::skip_line(&format!("no mount namespace for this caller: {}", e.name()));
            return false;
        }
        let (empty, slash) = (sys::cempty(), CBuf::new("/").unwrap());
        sys::mount(&empty, &slash, &empty, sys::MS_REC | sys::MS_PRIVATE).expect("a private /");
        body();
        true
    });
    run.join().unwrap_or_else(|p| std::panic::resume_unwind(p))
}

/// A bind of `from` on `onto`, in the mount namespace of this thread.
pub(crate) fn bind(from: &Path, onto: &Path) {
    sys::mount(&cbuf(from), &cbuf(onto), &sys::cempty(), sys::MS_BIND).expect("a bind of the test");
}

/// The names in the directory `dir`, in order.
pub(crate) fn names_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    out.sort();
    out
}

fn open_dir(p: &Path) -> i64 {
    sys::open(&cbuf(p), sys::O_PATH | sys::O_DIRECTORY | sys::O_CLOEXEC, 0).unwrap()
}

/// The depth from which a mount of the entry holds a guest path: the
/// shortest such mount at or above the path; none gives `usize::MAX`.
#[test]
fn the_depth_from_which_a_mount_of_the_entry_holds_a_guest_path() {
    let mounts: Vec<Vec<&str>> = vec![vec!["tmp"], vec!["data"], vec!["data", "x"], vec!["dev", "shm"]];
    for (guest, want) in [
        (&["tmp", "a", "b"][..], 1),
        (&["tmp"][..], 1),
        (&["data", "x", "y"][..], 1),
        (&["dev", "shm", "a"][..], 2),
        (&["dev", "pts"][..], usize::MAX),
        (&["dev"][..], usize::MAX),
        (&["tm"][..], usize::MAX),
        (&["srv", "tmp"][..], usize::MAX),
    ] {
        assert_eq!(free_from(guest, &mounts), want, "{guest:?}");
    }
    assert_eq!(free_from(&["a"], &Vec::<Vec<String>>::new()), usize::MAX);
}

/// The mounts of the rung: `/tmp`, and `/dev` of a read-only root.
#[test]
fn the_mounts_of_the_rung() {
    let mut plan = crate::ns_volume::tests::plan(Vec::new());
    assert_eq!(rung_mounts(&plan), vec![vec!["tmp"]]);
    plan.read_only_root = true;
    assert_eq!(rung_mounts(&plan), vec![vec!["tmp"], vec!["dev"]]);
}

/// A directory and its subdirectory are on one mount; `/` and `/proc` are
/// not, where `/proc` is a proc.
#[test]
fn the_mount_of_a_file() {
    let d = scratch("key");
    std::fs::create_dir_all(d.join("sub")).unwrap();
    let (top, sub) = (open_dir(&d), open_dir(&d.join("sub")));
    assert!(matches!(mount_of(top), Ok(MountKey::Id(_))), "Linux 5.8 or later gives the mount id");
    assert_eq!(same_mount(top, sub), Ok(true));
    assert_eq!(may_make(top, sub, 1, usize::MAX), Ok(()));
    if std::fs::metadata("/proc/self").is_ok() {
        let (slash, proc) = (open_dir(Path::new("/")), open_dir(Path::new("/proc")));
        // qemu-user gives no mount id and no device number of its own to
        // `statx(2)`: the two keys are equal. A kernel runs this half in
        // the job `test` of ci.
        if pod_testkit::host::emulated() && same_mount(slash, proc) == Ok(true) {
            pod_testkit::host::skip_line("qemu-user gives one mount key to / and /proc");
        } else {
            assert_eq!(same_mount(slash, proc), Ok(false));
            assert_eq!(may_make(slash, proc, 1, usize::MAX), Err(sys::EXDEV));
            assert_eq!(may_make(slash, proc, 1, 1), Ok(()), "a mount of the entry");
            assert_eq!(may_make(slash, slash, 0, usize::MAX), Ok(()), "the root");
        }
        for fd in [slash, proc] {
            let _ = sys::close(fd);
        }
    }
    assert_eq!(mount_of(-1), Err(sys::EBADF));
    for fd in [top, sub] {
        let _ = sys::close(fd);
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// A bind of a directory on a path of the tree is another mount than the
/// tree, as root in a private mount namespace.
#[test]
fn a_bind_of_the_caller_is_another_mount() {
    let d = scratch("bind");
    for p in ["tree/dev", "mine"] {
        std::fs::create_dir_all(d.join(p)).unwrap();
    }
    let dd = d.clone();
    in_own_mounts(move || {
        bind(&dd.join("mine"), &dd.join("tree/dev"));
        let (tree, dev) = (open_dir(&dd.join("tree")), open_dir(&dd.join("tree/dev")));
        assert_eq!(same_mount(tree, dev), Ok(false));
        assert_eq!(may_make(tree, dev, 1, usize::MAX), Err(sys::EXDEV));
        for fd in [tree, dev] {
            let _ = sys::close(fd);
        }
    });
    let _ = std::fs::remove_dir_all(&d);
}
