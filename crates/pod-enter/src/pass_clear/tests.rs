use pod_hostprobe::sys::{self, CBuf};

use super::*;
use crate::{Fds, Names};

fn plan(pass: Vec<(i64, i64)>) -> Plan {
    Plan {
        argv: vec!["/bin/true".into()],
        env: Vec::new(),
        working_dir: "/".to_string(),
        fds: Fds { pass, ctty: None },
        banner: String::new(),
        path_dirs: vec!["/bin".into()],
        names: Names::DEFAULT,
        limits: Vec::new(),
        no_new_privs: false,
        die_with_parent: false,
        confine: None,
        hostname: None,
        volumes: Vec::new(),
        userns_ids: None,
        userns_range: None,
        pid_namespace: false,
        proc: Default::default(),
        proc_required: false,
        tmpfs: Vec::new(),
        relay_title: None,
        read_only_root: false,
        qemu: None,
        pts: crate::PtsSource::New,
        umask: None,
        caps: None,
        net: crate::Net::Host,
        ipc: false,
        seccomp: None,
    }
}

fn open_dir() -> i64 {
    let tmp = CBuf::new(std::env::temp_dir().to_str().unwrap()).unwrap();
    sys::open(&tmp, sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC, 0).unwrap()
}

/// The device and inode that `fd` names, where it is open.
fn ident(fd: i64) -> Option<(u64, u64)> {
    sys::fstatat(fd, &sys::cempty(), sys::AT_EMPTY_PATH).ok().map(|s| (s.st_dev, s.st_ino))
}

/// A new directory of this test alone, opened: no other thread of the test
/// binary opens it, so its identity tells the copy from a reused number.
fn open_own_dir(name: &str) -> (i64, std::path::PathBuf) {
    let d = std::env::temp_dir().join(format!("pod-enter-pass-clear-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let c = CBuf::new(d.to_str().unwrap()).unwrap();
    (sys::open(&c, sys::O_RDONLY | sys::O_DIRECTORY | sys::O_CLOEXEC, 0).unwrap(), d)
}

/// A root descriptor on a passed number moves above each passed number;
/// the caller keeps its own; the copy closes with `Moved`.
#[test]
fn a_root_on_a_passed_number_moves_above_each_passed_number() {
    let (root, dir) = open_own_dir("moves");
    let p = plan(vec![(root, 0), (root + 3, 0)]);
    let mut moved = Moved::default();
    let copy = keep(&p, root, "the root file system", &mut moved).unwrap();
    assert!(copy > root + 3, "{copy} is not above {}", root + 3);
    let own = ident(root);
    assert!(own.is_some() && ident(copy) == own);
    drop(moved);
    // Another thread can take the number of the copy once it is closed; it
    // cannot open the directory of this test.
    assert_ne!(ident(copy), own, "the copy stayed open");
    assert_eq!(ident(root), own, "the caller's descriptor closed");
    let _ = sys::close(root);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A descriptor on no passed number stays, and no copy is made.
#[test]
fn a_descriptor_on_no_passed_number_stays() {
    let root = open_dir();
    let p = plan(vec![(root + 1, 0)]);
    let mut moved = Moved::default();
    assert_eq!(keep(&p, root, "the root file system", &mut moved).unwrap(), root);
    assert!(moved.0.is_empty());
    let _ = sys::close(root);
}

/// The kind of the file names what holds the number in a refusal.
#[test]
fn the_kind_names_a_directory_and_a_pipe() {
    let root = open_dir();
    assert_eq!(kind(root), "a directory");
    let mut pipe = [0i32; 2];
    sys::pipe2(&mut pipe, sys::O_CLOEXEC).unwrap();
    assert_eq!(kind(i64::from(pipe[0])), "a pipe");
    // A closed number far over the low numbers: another test thread that
    // opens a file takes the lowest free number, never this one.
    let high = sys::fcntl(root, sys::F_DUPFD_CLOEXEC, 900).unwrap();
    for fd in [root, high, i64::from(pipe[0]), i64::from(pipe[1])] {
        let _ = sys::close(fd);
    }
    assert_eq!(kind(high), "a descriptor that fstat cannot read");
}

/// The kept numbers: each passed number and the terminal from 3 up, and
/// the descriptors of the entry, in order, once each.
#[test]
fn the_kept_numbers_are_the_passes_the_terminal_and_the_entry() {
    let mut p = plan(vec![(9, 20), (1, 21), (4, 22)]);
    p.fds.ctty = Some(9);
    let kept = Kept::of(&p, &[7, -1, 4]);
    assert_eq!(kept.numbers, [4, 7, 9]);
    assert!(kept.ceiling >= 65_536, "{}", kept.ceiling);
}

/// In a fork, `close_others` closes a descriptor with no close-on-exec
/// flag that the plan does not pass, and keeps a passed one; also where a
/// filter refuses `close_range` (the close of each number). 0 where both
/// hold, 1 where the other stayed open, 2 where the kept one closed, 3
/// where the filter was refused.
fn close_in_a_fork(refuse_close_range: bool) -> i32 {
    let (other, kept_fd) = (open_dir(), open_dir());
    // No close-on-exec flag: as a descriptor that a caller inherited.
    let _ = (sys::fcntl(other, sys::F_SETFD, 0), sys::fcntl(kept_fd, sys::F_SETFD, 0));
    let kept = Kept::of(&plan(vec![(kept_fd, kept_fd)]), &[]);
    let deny = [pod_confine::Deny::call("close_range", sys::SYS_CLOSE_RANGE, 1)];
    let filter = pod_confine::deny::program(&deny).unwrap();
    // SAFETY: the child allocates nothing; it ends with `exit_group`.
    let code = match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            if refuse_close_range && sys::set_no_new_privs().and_then(|_| sys::seccomp_set_filter(&filter, 0)).is_err()
            {
                sys::exit_group(3);
            }
            kept.close_others();
            let open = |fd| sys::fcntl(fd, sys::F_GETFD, 0).is_ok();
            sys::exit_group(match (open(other), open(kept_fd)) {
                (true, _) => 1,
                (false, true) => 0,
                (false, false) => 2,
            })
        }
        Ok(pid) => {
            let mut st = 0i32;
            let _ = sys::wait4(pid, &mut st);
            (st >> 8) & 0xff
        }
        Err(e) => panic!("fork: {e:?}"),
    };
    let _ = (sys::close(other), sys::close(kept_fd));
    code
}

#[test]
fn the_child_closes_each_descriptor_that_it_does_not_keep() {
    assert_eq!(close_in_a_fork(false), 0);
    assert_eq!(close_in_a_fork(true), 0, "with close_range refused");
}
