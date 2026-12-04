//! A join by a descriptor of the mount namespace of a run
//! (`spawn_joined_mount_ns`, PodUtils/podvm#742). podvm, as root, joins
//! the user namespace of a run before the join of its mounts. The init of
//! the run is not dumpable and its memory belongs to the host's user
//! namespace, so after that join the kernel refuses
//! `setns(pidfd, CLONE_NEWNS)` with `EPERM`. The test makes such a
//! process: a fork of this test with no exec, in a user namespace (`0 0 1`)
//! and a mount namespace of its own, with a marked directory bound on
//! `/mark` of the image, and not dumpable. As root, the test opens the
//! mount namespace of that process (`mount_ns`), then starts this test
//! again in the user namespace of the process with the pidfd and the
//! descriptor. There a join by the pidfd alone is refused with `EPERM` and
//! falls back, and a join by the descriptor sees the bind and the `/tmp` of
//! the image. Only root traces such a process: as another user the test
//! says so and passes (`scripts/ci/root-enter-confine-tests.sh` runs it as
//! root).

use std::os::fd::{AsRawFd, BorrowedFd};
use std::os::unix::process::CommandExt;

use pod_enter::{Root, mount_ns, spawn_joined_mount_ns};
use pod_hostprobe::sys::CBuf;

use super::*;

/// The pidfd, the descriptor and the image of the test that starts again.
const JOINED: &str = "POD_ENTER_USERNS_MNT_JOINED";

const SCRIPT: &str = "test -e /mark/of-the-run || exit 3; test -e /tmp/of-the-image || exit 4";

pub fn by_a_descriptor(test: &str) {
    if let Ok(v) = std::env::var(JOINED) {
        return joined(&v);
    }
    if !nobody::is_root() {
        return println!("not seen here: only root traces a process that is not dumpable");
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let root = image(&bb, "mnt-ns");
    fs::create_dir(root.join("mark")).unwrap();
    let mark = std::env::temp_dir().join(format!("pod-enter-userns-mnt-ns-mark-{}", std::process::id()));
    fs::create_dir_all(&mark).unwrap();
    fs::write(mark.join("of-the-run"), "x").unwrap();
    let pid = start(&mark, &root.join("mark"));
    let pidfd = sys::pidfd_open(pid).unwrap();
    let mnt = mount_ns(pidfd).expect("root opens the mount namespace of the process");
    let m = i64::from(mnt.as_raw_fd());
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command.args([test, "--exact", "--nocapture", "--test-threads=1"]);
    command.env(JOINED, format!("{pidfd},{m},{}", root.display()));
    // SAFETY: the fork of `Command` has one thread, so it can join a user
    // namespace; the closure makes system calls alone.
    unsafe {
        command.pre_exec(move || {
            let io = |e: sys::Errno| std::io::Error::from_raw_os_error(e.0);
            sys::setns(pidfd, sys::CLONE_NEWUSER).map_err(io)?;
            sys::fcntl(pidfd, sys::F_SETFD, 0).map_err(io)?;
            sys::fcntl(m, sys::F_SETFD, 0).map(drop).map_err(io)
        })
    };
    let status = command.status();
    let _ = sys::kill(pid, 9);
    let _ = sys::wait4(pid, &mut 0);
    let _ = sys::close(pidfd);
    let _ = (fs::remove_dir_all(&root), fs::remove_dir_all(&mark));
    assert_eq!(status.map(|s| s.code()).map_err(|e| e.to_string()), Ok(Some(0)), "the test in the user namespace");
}

/// The process of the run: its pid, after its setup.
fn start(mark: &Path, point: &Path) -> i64 {
    let c = |s: &str| CBuf::new(s).unwrap();
    let (setgroups, uid_map, gid_map) = (c("/proc/self/setgroups"), c("/proc/self/uid_map"), c("/proc/self/gid_map"));
    let (none, slash, src, dst) = (c("none"), c("/"), c(mark.to_str().unwrap()), c(point.to_str().unwrap()));
    let (mut ready, mut hold) = ([0i32; 2], [0i32; 2]);
    sys::pipe2(&mut ready, sys::O_CLOEXEC).unwrap();
    sys::pipe2(&mut hold, sys::O_CLOEXEC).unwrap();
    let write = |path: &CBuf, text: &[u8]| {
        let fd = sys::open(path, sys::O_WRONLY | sys::O_CLOEXEC, 0)?;
        let r = sys::write(fd, text);
        let _ = sys::close(fd);
        r.map(drop)
    };
    // SAFETY: the child makes system calls alone, on buffers made before.
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            let setup = sys::unshare(sys::CLONE_NEWUSER)
                .and_then(|_| write(&setgroups, b"deny"))
                .and_then(|()| write(&uid_map, b"0 0 1"))
                .and_then(|()| write(&gid_map, b"0 0 1"))
                .and_then(|()| sys::unshare(sys::CLONE_NEWNS))
                .and_then(|_| sys::mount(&none, &slash, &none, sys::MS_REC | sys::MS_PRIVATE))
                .and_then(|_| sys::mount(&src, &dst, &none, sys::MS_BIND))
                .and_then(|_| sys::set_dumpable(false));
            let _ = sys::write(i64::from(ready[1]), &[u8::from(setup.is_err())]);
            let _ = sys::read(i64::from(hold[0]), &mut [0u8; 1]);
            sys::exit_group(0)
        }
        Ok(pid) => {
            let _ = sys::close(i64::from(ready[1]));
            let mut byte = [9u8; 1];
            let _ = sys::read(i64::from(ready[0]), &mut byte);
            // The child holds its own write end of `hold`: its read waits
            // for its end.
            for fd in [ready[0], hold[0], hold[1]] {
                let _ = sys::close(i64::from(fd));
            }
            assert_eq!(byte, [0], "the setup of the process of the run");
            pid
        }
        Err(e) => panic!("fork: {e:?}"),
    }
}

/// In the user namespace of the run: the pidfd alone is refused, the
/// descriptor joins.
fn joined(v: &str) {
    let mut words = v.splitn(3, ',');
    let pidfd: i64 = words.next().unwrap().parse().unwrap();
    let mnt: i32 = words.next().unwrap().parse().unwrap();
    let dir = RootDir::open(words.next().unwrap()).unwrap();
    let mut err = Vec::new();
    let _ = spawn_joined(&dir, &plan(SCRIPT, None), pidfd, &mut err).and_then(|c| c.wait());
    let err = String::from_utf8_lossy(&err);
    assert!(err.contains("does not share the mounts") && err.contains("EPERM"), "the pidfd alone: {err}");
    // SAFETY: the parent passed the descriptor open, and it stays open.
    let mnt = unsafe { BorrowedFd::borrow_raw(mnt) };
    let mut err = Vec::new();
    let child = spawn_joined_mount_ns(Root::Tree(&dir), &plan(SCRIPT, None), pidfd, Some(mnt), &mut err);
    let code = child.and_then(|c| c.wait());
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the join by the descriptor: {err}");
    assert!(!err.contains("does not share the mounts"), "{err}");
}
