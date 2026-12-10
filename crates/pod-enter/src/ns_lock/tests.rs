use super::*;
use crate::ns_join::Change;
use crate::ns_setup_step;
use serve::answer_with_no_sigpipe;

/// A map reads as its lines of three numbers; anything else does not.
#[test]
fn a_map_reads_as_its_lines() {
    let host = "         0          0 4294967295\n";
    assert_eq!(map_lines(host), Some(vec![(0, 0, u32::MAX)]));
    let range = "         0       1000          1\n         1     100000      65536\n";
    assert_eq!(map_lines(range), Some(vec![(0, 1000, 1), (1, 100000, 65536)]));
    for bad in ["", "0 1000\n", "0 x 1\n", "0 1000 1 2\n"] {
        assert_eq!(map_lines(bad), None, "{bad:?}");
    }
}

/// The identity keeps the ids inside and the count of each line.
#[test]
fn the_identity_maps_each_id_inside_to_itself() {
    assert_eq!(identity(&[(0, 0, u32::MAX)]), b"0 0 4294967295\n");
    assert_eq!(identity(&[(0, 1000, 1), (1, 100000, 65536)]), b"0 0 1\n1 1 65536\n");
}

/// One id that the caller holds: the child writes `0 0 1` itself. Host
/// root, a subordinate range, and a group that the caller does not hold:
/// the parent writes the identity of each line.
#[test]
fn the_child_writes_one_id_and_the_parent_each_other_map() {
    let one = lock((0, 0), "0 1000 1\n", "0 1000 1\n").unwrap();
    let maps = one.child.as_ref().expect("the child writes the map of one id");
    assert_eq!((maps.uid_line(), maps.gid_line()), (&b"0 0 1\n"[..], &b"0 0 1\n"[..]));
    assert!(one.parent_lines.is_none() && one.mount && !one.host_root);

    let host = lock((0, 0), "0 0 4294967295\n", "0 0 4294967295\n").unwrap();
    assert!(host.child.is_none() && host.host_root);
    assert_eq!(host.parent_lines, Some((b"0 0 4294967295\n".to_vec(), b"0 0 4294967295\n".to_vec())));

    let range = lock((0, 0), "0 1000 1\n1 100000 65536\n", "0 1000 1\n1 100000 65536\n").unwrap();
    assert!(range.child.is_none() && !range.host_root);
    assert_eq!(range.parent_lines.as_ref().map(|l| l.0.as_slice()), Some(&b"0 0 1\n1 1 65536\n"[..]));

    let other_group = lock((0, 5), "0 1000 1\n", "0 1000 1\n").unwrap();
    assert!(other_group.child.is_none() && other_group.parent_lines.is_some());

    let e = lock((0, 0), "", "0 1000 1\n").err().map(|e| e.to_string());
    assert!(e.is_some_and(|e| e.contains("/proc/self/uid_map does not read as a map")));
}

/// The refused unshare of host root is a setup step of the rung: the
/// entry falls back to chroot. Each other step of the lock stops the
/// payload.
#[test]
fn only_the_unshare_of_host_root_is_a_setup_step() {
    assert_eq!(
        ns_setup_step(NS_LOCK_USER_STEP),
        Some("unshare(CLONE_NEWUSER) of the nested user namespace of host root")
    );
    assert_eq!(ns_setup_step(NS_NESTED_NS_STEP), None);
    assert_eq!(nested_step(NS_LOCK_USER_STEP), Some(Step::Unshare));
    for b in [NS_LOCK_USER_STEP, NS_NESTED_NS_STEP] {
        assert!(b > crate::NS_TMPFS_LIMIT_STEP, "the byte {b} is the byte of another step");
        assert_ne!(b, crate::ns_join::NS_JOIN_OWNER_STEP);
    }
}

/// The pipes of the parent exist only where the parent writes the maps.
#[test]
fn the_pipes_exist_only_for_the_parent_writer() {
    let child = lock((0, 0), "0 1000 1\n", "0 1000 1\n").unwrap();
    let plan = crate::ns_user::tests::plan(None);
    assert!(Served::of(None, Some(&child)).is_none());
    assert!(Pipes::of(&plan, None).unwrap().0.is_none());
    let host = lock((0, 0), "0 0 4294967295\n", "0 0 4294967295\n").unwrap();
    let served = Served::of(None, Some(&host)).expect("the parent writes the identity of host root");
    assert_eq!(served.lines, (&b"0 0 4294967295\n"[..], &b"0 0 4294967295\n"[..]));
    assert!(!served.rung);
    let pipes = Pipes::of(&plan, Some(&served)).unwrap();
    let fds = pipes.0.expect("the pipes of the parent writer");
    assert!(fds.iter().all(|fd| *fd >= 0));
    pipes.close_child_ends();
    pipes.close_parent_ends();
}

/// The identity of a host root in the user namespace of the rung: the
/// parent writes the maps of the rung, and a fork of the child writes the
/// identity of the nested namespace (T-1925). Maps of one id: the child
/// writes each, and the parent nothing.
#[test]
fn the_parent_writes_the_identity_of_the_rung_and_a_fork_the_nested_one() {
    let mount = |user| crate::ns_user::tests::own_mount(user);
    let plan = crate::ns_user::tests::plan(None);
    let identity = mount(Maps::identity());
    let own = NsEntry::Own(&identity);
    let lock = nested_for(&plan, Some(&own), false).unwrap().expect("the lock of uid 0");
    assert!(lock.fork && lock.parent_lines.is_none() && lock.mount && !lock.host_root);
    let maps = lock.child.as_ref().expect("the maps of the fork");
    assert_eq!(maps.uid_line(), b"0 0 4294967295\n");
    let served = Served::of(Some(&own), Some(&lock)).expect("the parent writes the maps of the rung");
    assert!(served.rung);
    assert_eq!(served.lines, (&b"0 0 4294967295\n"[..], &b"0 0 4294967295\n"[..]));

    let one = mount(Maps::of_caller_inside((0, 0)));
    let own = NsEntry::Own(&one);
    let lock = nested_for(&plan, Some(&own), false).unwrap().expect("the lock of uid 0");
    assert!(!lock.fork && lock.parent_lines.is_none());
    assert!(Served::of(Some(&own), Some(&lock)).is_none());
}

/// A user namespace of the rung of the subordinate range (`ns_subid`): the
/// tools of the parent write its maps; a payload of uid 0 takes the lock
/// with the identity of the lines of the range, which a fork writes; a
/// payload of other ids takes no namespace and changes to the ids.
#[test]
fn the_subid_range_of_the_rung_takes_the_lock_or_the_ids() {
    use pod_hostprobe::subid::Range;
    let tools = [std::path::PathBuf::from("/x/newuidmap"), std::path::PathBuf::from("/x/newgidmap")];
    let ranges = [Range { start: 100000, count: 65536 }, Range { start: 200000, count: 1000 }];
    let ranged = crate::ns_user::tests::own_mount(Maps::of_range((1000, 1000), ranges, tools.clone()));
    let own = NsEntry::Own(&ranged);
    let lock = nested_for(&crate::ns_user::tests::plan(None), Some(&own), false).unwrap().expect("the lock of uid 0");
    assert!(lock.fork && lock.mount && lock.drop.is_none() && lock.first.is_none());
    let maps = lock.child.as_ref().expect("the maps of the fork");
    assert_eq!((maps.uid_line(), maps.gid_line()), (&b"0 0 1\n1 1 65536\n"[..], &b"0 0 1\n1 1 1000\n"[..]));
    let served = Served::of(Some(&own), Some(&lock)).expect("the tools write the maps of the rung");
    assert_eq!(served.tools, Some(&tools));
    assert_eq!(served.lines.0, b"0 1000 1\n1 100000 65536\n");
    let ids = nested_for(&crate::ns_user::tests::plan(Some((1001, 1002))), Some(&own), false).unwrap().unwrap();
    assert_eq!(ids.drop, Some((1001, 1002)));
    assert!(ids.nests(), "the change to the ids runs in the lock namespace of the range");
}

/// The range of a caller that is uid 0 (`ns_range`): the lock maps the
/// identity of the range again, which a fork writes, and the parent writes
/// the range itself with no tool.
#[test]
fn the_root_range_takes_the_lock_of_its_identity() {
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    if euid != 0 {
        return;
    }
    let mut plan = crate::ns_user::tests::plan(None);
    plan.userns_range = Some(pod_hostprobe::subid::Range { start: 1_000_000, count: 5000 });
    let maps = crate::ns_range::rung_maps(&plan, (0, 0), 0).unwrap().unwrap();
    let ranged = crate::ns_user::tests::own_mount(maps);
    let own = NsEntry::Own(&ranged);
    let lock = nested_for(&plan, Some(&own), false).unwrap().expect("the lock of uid 0");
    assert!(lock.fork && lock.mount && lock.drop.is_none());
    // The child changes to uid 0 after the fork of the writer (T-4502).
    assert_eq!(lock.first, Some((0, 0)));
    let child = lock.child.as_ref().expect("the maps of the fork");
    assert_eq!((child.uid_line(), child.gid_line()), (&b"0 0 5000\n"[..], &b"0 0 5000\n"[..]));
    let served = Served::of(Some(&own), Some(&lock)).expect("the parent writes the range");
    assert!(served.rung && served.tools.is_none());
    assert_eq!(served.lines.0, b"0 1000000 5000\n");
    plan.userns_ids = Some((1001, 1002));
    let maps = crate::ns_range::rung_maps(&plan, (1001, 1002), 0).unwrap().unwrap();
    let ranged = crate::ns_user::tests::own_mount(maps);
    let own = NsEntry::Own(&ranged);
    let lock = nested_for(&plan, Some(&own), false).unwrap().unwrap();
    assert_eq!(lock.drop, Some((1001, 1002)));
    let child = lock.child.as_ref().unwrap();
    assert_eq!((child.uid_line(), child.gid_line()), (&b"1 1 4999\n"[..], &b"1 1 4999\n"[..]));
}

/// The id 0 leaves the lines of a map; a line that does not hold it stays.
#[test]
fn a_map_loses_the_id_0_only() {
    let split = without_id(&[(0, 100, 10), (20, 200, 5), (30, 300, 1)], 0);
    assert_eq!(split, [(1, 101, 9), (20, 200, 5), (30, 300, 1)]);
    assert_eq!(without_id(&[(0, 100, 1)], 0), []);
    assert_eq!(without_id(&[(5, 50, 10)], 9), [(5, 50, 4), (10, 55, 5)]);
    assert_eq!(without_id(&[(0, 0, u32::MAX)], 0), [(1, 1, u32::MAX - 1)]);
}

/// A caller in a user namespace that maps a range takes the nested lock
/// namespace with the identity of the range and then changes to the ids
/// (T-3394); on the chroot rung there are no mounts to lock, so it changes
/// in its own namespace.
#[test]
fn a_caller_that_maps_the_ids_takes_the_nested_lock_before_the_change() {
    let files = |name: &str| match name {
        "uid_map" | "gid_map" => Ok("0 100000 65536\n".to_string()),
        _ => Ok("allow\n".to_string()),
    };
    let own = of_caller((1001, 1002), true, &files).unwrap();
    assert_eq!(own.drop, Some((1001, 1002)));
    assert!(own.nests() && own.mount && own.ids && own.child.is_none());
    let lines = own.parent_lines.as_ref().expect("the parent writes the identity of the range");
    assert_eq!((&lines.0[..], &lines.1[..]), (&b"1 1 65535\n"[..], &b"1 1 65535\n"[..]));
    let zero = |name: &str| match name {
        "gid_map" => Ok("0 5 3\n".to_string()),
        _ => files(name),
    };
    let lines = of_caller((1001, 0), true, &zero).unwrap().parent_lines.unwrap();
    assert_eq!((&lines.0[..], &lines.1[..]), (&b"1 1 65535\n"[..], &b"0 0 3\n"[..]));
    let chroot = of_caller((1001, 1002), false, &files).unwrap();
    assert!(chroot.drop.is_some() && !chroot.nests() && !chroot.mount);
    // Ids that the range does not hold: the one-id form, as before.
    let out = of_caller((70000, 70000), true, &files).unwrap();
    assert!(out.drop.is_none() && out.nests() && out.child.is_some() && out.parent_lines.is_none());
    let unread = |_: &str| Err(std::io::Error::other("no"));
    assert!(of_caller((1001, 1002), true, &unread).unwrap().drop.is_none());
}

/// A join in the user namespace of the caller takes the nested lock before
/// the change to the ids (T-3395); a join of the user namespace of the run
/// only changes, and a join with no ids takes none.
#[test]
fn a_join_in_the_caller_namespace_takes_the_nested_lock_before_the_change() {
    let files = |name: &str| match name {
        "uid_map" | "gid_map" => Ok("0 100000 65536\n".to_string()),
        _ => Ok("allow\n".to_string()),
    };
    let change = |lock| Some(Change { ids: (1001, 1002), lock });
    let join = joined(change(None), false, &files).unwrap().expect("the join takes the lock");
    assert_eq!(join.drop, Some((1001, 1002)));
    assert!(join.nests() && join.mount && join.ids && join.parent_lines.is_some() && join.first.is_none());
    let entered = joined(change(None), true, &files).unwrap().expect("the join changes to the ids");
    assert!(entered.drop.is_some() && !entered.nests() && !entered.mount && entered.first.is_none());
    assert!(joined(None, false, &files).unwrap().is_none());
}

/// A caller that the namespace of the run does not map changes to its ids
/// after the fork of the writer and before the unshare, then takes the
/// lock of the maps of the change, which a fork writes, with a mount
/// namespace (PodUtils/podvm#826).
#[test]
fn an_unmapped_join_changes_its_ids_before_the_lock() {
    let none = |_: &str| Err(std::io::Error::other("not read"));
    let lock = Some((b"1 1 65535\n".to_vec(), b"1 1 65535\n".to_vec()));
    let n = joined(Some(Change { ids: (1001, 1002), lock }), true, &none).unwrap().expect("the lock");
    assert_eq!((n.first, n.drop), (Some((1001, 1002)), Some((1001, 1002))));
    assert!(n.nests() && n.fork && n.mount && n.ids && n.parent_lines.is_none() && n.child.is_some());
    let root = joined(Some(Change { ids: (0, 0), lock: None }), true, &none).unwrap().expect("the change");
    assert_eq!((root.first, root.drop), (None, Some((0, 0))));
    assert!(!root.nests() && !root.mount);
}

/// The fork writes the maps of its parent after the unshare: here a map
/// of one id with `deny`, as a process with no privilege can write it.
/// The child of the test sends its `uid_map` back through a pipe.
#[test]
fn a_fork_writes_the_maps_of_the_nested_namespace() {
    if let Err(why) = pod_testkit::host::userns() {
        return pod_testkit::host::skip_line(&format!("the kernel gives this caller no user namespace: {why}"));
    }
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    let egid = unsafe { sys::syscall6(sys::SYS_GETEGID, 0, 0, 0, 0, 0, 0) } as u32;
    let maps = Maps::with_inside((0, 0), euid, egid);
    let (proc_self, uid_map) = (sys::CBuf::new("/proc/self").unwrap(), sys::CBuf::new("uid_map").unwrap());
    let mut p = [0i32; 2];
    sys::pipe2(&mut p, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(p[0]), i64::from(p[1]));
    // The unshare needs a process of one thread: the steps run in a fork,
    // with no allocation.
    let pid = match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            let Ok(dir) = sys::open(&proc_self, sys::O_DIRECTORY, 0) else { sys::exit_group(1) };
            if by_fork::enter(dir, &maps, NS_NESTED_USER_STEP, None).is_err() {
                sys::exit_group(2)
            }
            let mut map = [0u8; 64];
            let Ok(fd) = sys::openat(dir, &uid_map, sys::O_RDONLY, 0) else { sys::exit_group(3) };
            let Ok(n) = sys::read(fd, &mut map) else { sys::exit_group(4) };
            let _ = sys::write(w, &map[..n as usize]);
            sys::exit_group(0)
        }
        Ok(pid) => pid,
        Err(e) => panic!("fork: {e:?}"),
    };
    let _ = sys::close(w);
    let mut st = 0i32;
    sys::wait4(pid, &mut st).unwrap();
    let mut map = [0u8; 64];
    let n = sys::read(r, &mut map).unwrap_or(0) as usize;
    let _ = sys::close(r);
    assert_eq!(st, 0, "the child ended with the status {st:#x}");
    let lines = std::str::from_utf8(&map[..n]).ok().and_then(map_lines);
    assert_eq!(lines, Some(vec![(0, euid, 1)]), "the map of the nested namespace");
}

/// A call that a signal stops before it moved a byte runs again
/// (T-1641).
#[test]
fn a_call_runs_again_after_eintr() {
    let mut left = 2;
    let r = retry(|| {
        if left > 0 {
            left -= 1;
            Err(sys::EINTR)
        } else {
            Ok(7)
        }
    });
    assert_eq!((r, left), (Ok(7), 0));
    assert_eq!(retry(|| Err(sys::EBADF)), Err(sys::EBADF));
}

/// The answer of the parent to a child that ended after its ask: the read
/// end is closed, and the write raises no SIGPIPE in a process whose
/// action of SIGPIPE is the default (it ends such a process). A child of a
/// fork takes the default action and writes the answer; it must exit 0
/// (T-1641).
#[test]
fn an_answer_to_a_child_that_ended_raises_no_sigpipe() {
    let mut p = [0i32; 2];
    sys::pipe2(&mut p, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(p[0]), i64::from(p[1]));
    let _ = sys::close(r);
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            // A zero action is the default one, on each layout of the
            // kernel's `struct sigaction`.
            let default = [0u64; 5];
            let action = default.as_ptr() as u64;
            let _ =
                unsafe { sys::sys(sys::SYS_RT_SIGACTION, [sys::SIGPIPE, action, 0, sys::SIGSET_BYTES as u64, 0, 0]) };
            answer_with_no_sigpipe(w, &[0, 0, 0]);
            sys::exit_group(0)
        }
        Ok(pid) => {
            let _ = sys::close(w);
            let mut st = 0i32;
            sys::wait4(pid, &mut st).unwrap();
            assert_eq!(st, 0, "the child ended with the status {st:#x}, not with exit 0");
        }
        Err(e) => panic!("fork: {e:?}"),
    }
}

/// The writer of the nested maps sees a child that changed to other ids as
/// not dumpable, and a child that set the flag again as dumpable: it then
/// writes no maps (T-4502). Only root changes its ids.
#[test]
fn the_writer_sees_a_dumpable_child_of_other_ids() {
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    let mapped = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}")).ok().as_deref().and_then(map_lines);
    let holds = |lines: &[(u32, u32, u32)], id: u32| lines.iter().any(|&(a, _, c)| id >= a && id - a < c);
    let id = 1000;
    let (Some(uids), Some(gids)) = (mapped("uid_map"), mapped("gid_map")) else { return };
    if euid != 0 || !holds(&uids, id) || !holds(&gids, id) {
        return println!("not seen here: only root changes to the id {id}");
    }
    for again in [false, true] {
        let (mut ready, mut done) = ([0i32; 2], [0i32; 2]);
        sys::pipe2(&mut ready, sys::O_CLOEXEC).unwrap();
        sys::pipe2(&mut done, sys::O_CLOEXEC).unwrap();
        let [ready_r, ready_w, done_r, done_w] = [ready[0], ready[1], done[0], done[1]].map(i64::from);
        match unsafe { sys::clone_fork(sys::SIGCHLD) } {
            Ok(0) => {
                let changed = crate::caps::change_ids((id, id)).is_ok();
                let set = !again || sys::set_dumpable(true).is_ok();
                let _ = sys::write(ready_w, &[u8::from(changed && set)]);
                let mut b = [0u8; 1];
                let _ = retry(|| sys::read(done_r, &mut b));
                sys::exit_group(0)
            }
            Ok(pid) => {
                let _ = (sys::close(ready_w), sys::close(done_r));
                let mut b = [0u8; 1];
                assert_eq!(retry(|| sys::read(ready_r, &mut b)), Ok(1));
                let path = sys::CBuf::new(&format!("/proc/{pid}")).unwrap();
                let fd = sys::open(&path, sys::O_PATH | sys::O_DIRECTORY | sys::O_CLOEXEC, 0).unwrap();
                let seen = by_fork::dumpable(fd, id);
                let _ = (sys::close(fd), sys::write(done_w, &[1]));
                let mut st = 0i32;
                sys::wait4(pid, &mut st).unwrap();
                let _ = (sys::close(ready_r), sys::close(done_w));
                assert_eq!(b[0], 1, "the child did not change its ids");
                assert_eq!(seen, Ok(again), "the flag dumpable of the child is {again}");
            }
            Err(e) => panic!("fork: {e:?}"),
        }
    }
}
