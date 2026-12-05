use super::*;
use crate::ns_setup_step;

/// The pid of a pidfd comes from its `Pid:` line; 0 (a process outside
/// the PID namespace) and -1 (a process that ended) give none.
#[test]
fn the_pid_of_a_pidfd_is_read_from_its_fdinfo() {
    let text = "pos:\t0\nflags:\t02000002\nmnt_id:\t15\nino:\t1057\nPid:\t4242\nNSpid:\t4242\n";
    assert_eq!(fdinfo_pid(text), Some(4242));
    assert_eq!(fdinfo_pid("Pid:\t0\n"), None);
    assert_eq!(fdinfo_pid("Pid:\t-1\n"), None);
    assert_eq!(fdinfo_pid("pos:\t0\n"), None);
    assert_eq!(fdinfo_pid("Pid:\tx\n"), None);
}

/// A join of a payload in another user namespace joins it with the mount
/// namespace, in one call with its own step; a join in the user namespace
/// of the caller joins the mount namespace alone.
#[test]
fn the_join_takes_the_user_namespace_only_where_it_differs() {
    let own = Join { pidfd: 9, overlay: false, user: false, pid: false, owner: None, mnt: None };
    assert_eq!(own.flags(), sys::CLONE_NEWNS);
    assert_eq!(own.step(), NS_JOIN_STEP);
    let other = Join { user: true, ..own };
    assert_eq!(other.flags(), sys::CLONE_NEWUSER | sys::CLONE_NEWNS);
    assert_eq!(other.step(), NS_JOIN_USER_STEP);
    assert_eq!(ns_setup_step(NS_JOIN_USER_STEP), Some("setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)"));
    assert_eq!(ns_setup_step(NS_JOIN_STEP), Some("setns(pidfd, CLONE_NEWNS)"));
}

/// A join of a payload in another PID namespace adds `CLONE_NEWPID` to the
/// one call, with a step of its own.
#[test]
fn the_join_takes_the_pid_namespace_only_where_it_differs() {
    let own = Join { pidfd: 9, overlay: false, user: false, pid: true, owner: None, mnt: None };
    assert_eq!(own.flags(), sys::CLONE_NEWNS | sys::CLONE_NEWPID);
    assert_eq!(own.step(), NS_JOIN_PID_STEP);
    let other = Join { user: true, ..own };
    assert_eq!(other.flags(), sys::CLONE_NEWUSER | sys::CLONE_NEWNS | sys::CLONE_NEWPID);
    assert_eq!(other.step(), NS_JOIN_USER_PID_STEP);
    assert_eq!(ns_setup_step(NS_JOIN_PID_STEP), Some("setns(pidfd, CLONE_NEWNS | CLONE_NEWPID)"));
    assert_eq!(ns_setup_step(NS_JOIN_USER_PID_STEP), Some("setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS | CLONE_NEWPID)"));
}

/// A process in the user namespace of the test is not in another one:
/// the join of a run as root stays `CLONE_NEWNS` alone. A descriptor that
/// is not a pidfd tells nothing, and gives false.
#[test]
fn a_child_in_the_own_user_namespace_is_not_in_another() {
    let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
    let pidfd = match sys::pidfd_open(i64::from(child.id())) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return pod_testkit::host::skip_line(&format!("no pidfd_open on this kernel: {}", e.name()));
        }
    };
    assert!(!other_user_namespace(pidfd));
    assert!(!other_namespace(pidfd, "pid"));
    assert_eq!(Join::of(pidfd, true), Join { pidfd, overlay: true, user: false, pid: false, owner: None, mnt: None });
    let _ = sys::close(pidfd);
    let _ = child.kill();
    let _ = child.wait();
    assert!(!other_user_namespace(0));
}

/// The numbers of a line of `/proc`: the pids of each PID namespace, the
/// parent; a line that is absent, empty or not a number gives none.
#[test]
fn the_ids_of_a_line_of_proc_are_read() {
    let text = "Name:\tsleep\nPid:\t4242\nPPid:\t4241\nNSpid:\t4242\t2\nNSpgid:\t4241\t1\n";
    assert_eq!(ids_of(text, "NSpid"), Some(vec![4242, 2]));
    assert_eq!(ids_of(text, "PPid"), Some(vec![4241]));
    assert_eq!(ids_of(text, "NSpgid"), Some(vec![4241, 1]));
    assert_eq!(ids_of(text, "NSsid"), None);
    assert_eq!(ids_of("NSpid:\t\n", "NSpid"), None);
    assert_eq!(ids_of("NSpid:\t7\tx\n", "NSpid"), None);
    assert_eq!(ids_of("NSpidx:\t7\n", "NSpid"), None);
}

/// A process that is no init of a PID namespace under the one of the test
/// is joined itself: `joinable` gives none, and a descriptor that is not
/// a pidfd gives none.
#[test]
fn a_process_that_is_no_init_is_joined_itself() {
    let mut child = std::process::Command::new("sleep").arg("5").spawn().unwrap();
    let pidfd = match sys::pidfd_open(i64::from(child.id())) {
        Ok(fd) => fd,
        Err(e) => {
            let _ = child.kill();
            let _ = child.wait();
            return pod_testkit::host::skip_line(&format!("no pidfd_open on this kernel: {}", e.name()));
        }
    };
    assert!(joinable(pidfd).is_none());
    let _ = sys::close(pidfd);
    let _ = child.kill();
    let _ = child.wait();
    assert!(joinable(0).is_none());
}

/// The mount namespace of this process belongs to its own user namespace:
/// a join of it enters no owner first, and its step has a name.
#[test]
fn a_join_of_this_process_enters_no_owner_first() {
    let pidfd = sys::pidfd_open(sys::getpid()).expect("pidfd_open of this process");
    assert!(mount_owner(pidfd).is_none());
    let _ = sys::close(pidfd);
    assert!(mount_owner(-1).is_none(), "a descriptor that names no process");
    let step = ns_setup_step(NS_JOIN_OWNER_STEP);
    assert_eq!(step, Some("setns(the owner of the mount namespace of the run, CLONE_NEWUSER)"));
    let with =
        Join { owner: Some(-1), ..Join { pidfd: -1, overlay: false, user: true, pid: false, owner: None, mnt: None } };
    // `enter` makes its process not dumpable: it runs in a child. In the
    // test process, the files of `/proc/self` then belong to root, and a
    // test of a caller that is not root cannot read them.
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => sys::exit_group(i32::from(with.enter() != Err((NS_JOIN_OWNER_STEP, sys::EBADF)))),
        Ok(pid) => {
            let mut st = 0i32;
            sys::wait4(pid, &mut st).unwrap();
            assert_eq!(st, 0, "the owner does not come first: the child ended with the status {st:#x}");
        }
        Err(e) => panic!("fork: {e:?}"),
    }
    let dumpable = unsafe { sys::sys(sys::SYS_PRCTL, [PR_GET_DUMPABLE, 0, 0, 0, 0, 0]) };
    assert_eq!(dumpable, Ok(1), "the test process is not dumpable");
}

/// `prctl(PR_GET_DUMPABLE)`.
const PR_GET_DUMPABLE: u64 = 3;

/// The status of a child that runs `enter` of `j` and exits 0 where it
/// gives `want` (`enter` makes its process not dumpable).
fn enter_gives(j: Join, want: std::result::Result<(), (u8, Errno)>) -> i32 {
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => sys::exit_group(i32::from(j.enter() != want)),
        Ok(pid) => {
            let mut st = 0i32;
            sys::wait4(pid, &mut st).unwrap();
            st
        }
        Err(e) => panic!("fork: {e:?}"),
    }
}

/// A descriptor of the mount namespace of this process, and its steps. With
/// no user namespace to join, the child joins the mounts by the descriptor
/// (a bad one fails at its own step, not at the pidfd); with one, the
/// child joins the user namespace and the mounts in one call by the pidfd.
#[test]
fn a_descriptor_of_the_mounts_joins_where_no_user_namespace_is_to_join() {
    let pidfd = sys::pidfd_open(sys::getpid()).expect("pidfd_open of this process");
    assert!(mount_ns(pidfd).is_some(), "this process opens its own mount namespace");
    let _ = sys::close(pidfd);
    assert!(mount_ns(-1).is_none(), "a descriptor that names no process");
    let step = ns_setup_step(NS_JOIN_MNT_STEP);
    assert_eq!(step, Some("setns(the mount namespace of the run, CLONE_NEWNS)"));
    assert_eq!(ns_setup_step(NS_JOIN_PID_ONLY_STEP), Some("setns(pidfd, CLONE_NEWPID)"));
    let plain = Join { pidfd: -1, overlay: false, user: false, pid: false, owner: None, mnt: Some(-1) };
    assert_eq!(enter_gives(plain, Err((NS_JOIN_MNT_STEP, sys::EBADF))), 0, "the mounts by the descriptor");
    let user = Join { user: true, ..plain };
    assert_eq!(enter_gives(user, Err((NS_JOIN_USER_STEP, sys::EBADF))), 0, "one call with the user namespace");
}

/// A join takes the effective ids of its run from the `Uid:` and `Gid:`
/// lines of its status (T-2400); a line that is missing or does not parse
/// gives none.
#[test]
fn the_ids_of_a_run_are_the_effective_ids_of_its_status() {
    let text = "Name:\tsleep\nUid:\t1001\t1001\t1001\t1001\nGid:\t1002\t1003\t1002\t1002\n";
    assert_eq!(effective_ids(text), Some((1001, 1003)));
    assert_eq!(effective_ids("Uid:\t1001\t1001\t1001\t1001\n"), None);
    assert_eq!(effective_ids("Uid:\t1\tx\t1\t1\nGid:\t1\t1\t1\t1\n"), None);
    assert_eq!(effective_ids("Uid:\t1\nGid:\t1\t1\t1\t1\n"), None);
}

/// A join of uid 0 in a namespace that maps a range changes to the ids of
/// the run (T-2400); uid 0 of the run, no ids, a namespace of one id, a
/// `deny` of `setgroups` and host root keep the ids of the caller.
#[test]
fn a_join_in_a_range_changes_to_the_ids_of_its_run() {
    let files = |uid_map: &'static str, setgroups: &'static str| {
        move |name: &str| match name {
            "uid_map" | "gid_map" => Ok(uid_map.to_string()),
            "setgroups" => Ok(setgroups.to_string()),
            _ => Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        }
    };
    let range = files("         0     100000      65536\n", "allow\n");
    assert_eq!(joined_change(Some((1001, 1002)), 0, &range).unwrap(), Some((1001, 1002)));
    assert_eq!(joined_change(Some((0, 0)), 0, &range).unwrap(), None);
    assert_eq!(joined_change(None, 0, &range).unwrap(), None);
    assert_eq!(joined_change(Some((1001, 1002)), 1001, &range).unwrap(), None);
    let one = files("         0       1000          1\n", "deny\n");
    assert_eq!(joined_change(Some((1001, 1002)), 0, &one).unwrap(), None);
    let deny = files("         0     100000      65536\n", "deny\n");
    assert_eq!(joined_change(Some((1001, 1002)), 0, &deny).unwrap(), None);
    let host = files("         0          0 4294967295\n", "allow\n");
    assert_eq!(joined_change(Some((1001, 1002)), 0, &host).unwrap(), None);
}

/// A join that enters a user namespace of the subordinate range of the
/// rung changes to the ids of its plan, else to the ids of the run inside
/// (T-2761); a run of uid 0 and a namespace of one id keep the ids of the
/// join.
#[test]
fn a_join_into_the_range_of_the_rung_takes_the_ids_of_the_run() {
    let range = "         0      30033          1\n         1     100000      65536\n";
    assert_eq!(entered_change(None, Some((101000, 101000)), range, range), Some((1001, 1001)));
    assert_eq!(entered_change(Some((7, 8)), Some((101000, 101000)), range, range), Some((7, 8)));
    assert_eq!(entered_change(None, Some((30033, 30033)), range, range), None);
    assert_eq!(entered_change(None, None, range, range), None);
    let one = "      1001      30033          1\n";
    assert_eq!(entered_change(None, Some((30033, 30033)), one, one), None);
    assert_eq!(entered_change(Some((1001, 1001)), Some((30033, 30033)), one, one), None);
}
