//! A `/dev` of the tree that the caller bound before the entry, as uid 0
//! of a user namespace (podvm's foreground run with `-v DIR:/dev`,
//! PodUtils/podvm#737): the entry makes no file in that directory. Each
//! missing device and `/dev/ptmx` get one line and no bind, and a volume
//! with a missing mount point there is refused.

use std::fs;
use std::path::Path;

use pod_enter::{Names, RootDir, VolumeBind, ns_dev_caller_line, run_namespace};
use pod_hostprobe::sys;
use pod_testkit::nobody;

/// The directory of the caller in the image, which the test binds on
/// `/dev`.
const MINE: &str = "dev-of-the-caller";

/// The `/dev` of the image and the directory of the caller: a regular
/// file at `null`, a link at `zero`, a `pts` directory, a file of the
/// caller, and, as root where the kernel makes it, a node at `random`.
pub fn of_the_image(root: &Path) {
    let mine = root.join(MINE);
    fs::create_dir_all(root.join("dev")).unwrap();
    fs::create_dir_all(mine.join("pts")).unwrap();
    fs::write(mine.join("null"), "").unwrap();
    fs::write(mine.join("mine.txt"), "mine").unwrap();
    std::os::unix::fs::symlink("../zero-of-the-image", mine.join("zero")).unwrap();
    if nobody::is_root() {
        // The user of the test owns the directory, as the caller owns DIR:
        // a write of the entry would land.
        std::os::unix::fs::chown(&mine, Some(nobody::NOBODY), Some(nobody::NOBODY)).unwrap();
        // The kernel refuses the node to root of a range with no filter of
        // the host that makes it: the directory then has no node.
        let node = sys::CBuf::new(mine.join("random").to_str().unwrap()).unwrap();
        let _ = sys::mknodat(sys::AT_FDCWD as i64, &node, sys::S_IFCHR | 0o666, sys::makedev(1, 8));
    }
}

fn names_in(dir: &Path) -> Vec<String> {
    let mut out: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    out.sort();
    out
}

/// The directory of the caller holds no new entry after a run, and after
/// a volume under it; each missing device has its line.
pub fn a_dev_of_the_caller(root: &Path) {
    let initial = pod_testkit::host::initial_userns();
    assert!(nobody::is_root() && !initial, "the test must run as uid 0 of a user namespace");
    let lit = |p: &Path| sys::CBuf::new(p.to_str().unwrap()).unwrap();
    let mine = root.join(MINE);
    if let Err(e) = sys::mount(&lit(&mine), &lit(&root.join("dev")), &sys::cempty(), sys::MS_BIND) {
        return pod_testkit::host::skip_line(&format!("no bind of the caller on /dev: {}", e.name()));
    }
    let before = names_in(&mine);
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let lines = std::env::temp_dir().join(format!("pod-enter-userns-dev-caller-{}", std::process::id()));
    let file = fs::File::create(&lines).unwrap();
    let mut plan = super::plan("exit 0", None);
    plan.fds.pass.push((2, i64::from(std::os::fd::AsRawFd::as_raw_fd(&file))));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &plan, &mut err).map_err(|e| e.to_string());
    let (err, payload) = (String::from_utf8_lossy(&err), fs::read_to_string(&lines).unwrap_or_default());
    let _ = fs::remove_file(&lines);
    assert_eq!(code, Ok(0), "{err}{payload}");
    assert!(!err.contains("entered chroot instead"), "{err}");
    assert_eq!(names_in(&mine), before, "the entry made a file in a /dev of the caller: {payload}");
    for name in ["full", "urandom", "tty", "ptmx"] {
        assert!(payload.contains(&ns_dev_caller_line(&Names::DEFAULT, name)), "{name}: {payload}");
    }
    let host = root.join("bin").to_str().unwrap().to_string();
    let shm = VolumeBind { host, guest: "/dev/shm".to_string(), read_only: true, host_base: None, overlay: None };
    plan.volumes = vec![shm];
    let e = run_namespace(&dir, &plan, &mut Vec::new()).err().map(|e| e.to_string()).unwrap_or_default();
    assert!(e.contains("is missing in a mount of the caller"), "{e}");
    assert_eq!(names_in(&mine), before, "the entry made a file in a /dev of the caller for a volume");
}
