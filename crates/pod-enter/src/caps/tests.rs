use super::*;
use crate::limits::tests::{dir, line_of, plan_with, run};

fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status").unwrap().lines().any(|l| l.starts_with("Uid:\t0\t"))
}

/// The plan of the entry with no chroot with the sets `caps`.
fn plan(caps: Option<CapSet>, no_new_privs: bool) -> Plan {
    let mut p = plan_with(Vec::new(), no_new_privs, false);
    p.caps = caps;
    p
}

/// The five `Cap` lines of the payload of `p`, or the refusal of the
/// entry.
fn sets_of(d: &std::path::Path, p: &Plan) -> Result<String, String> {
    let out = d.join("caps.txt");
    let _ = std::fs::remove_file(&out);
    let code = run(d, p, &format!("grep ^Cap /proc/self/status > {}", out.display()))?;
    assert_eq!(code, 0, "the payload failed");
    Ok(std::fs::read_to_string(&out).unwrap())
}

#[test]
fn each_name_of_the_kernel_has_its_number() {
    assert_eq!(number("CHOWN"), Some(0));
    assert_eq!(number("CAP_CHOWN"), Some(0));
    assert_eq!(number("cap_mknod"), Some(27));
    assert_eq!(number("SYS_ADMIN"), Some(21));
    assert_eq!(number("CHECKPOINT_RESTORE"), Some(40));
    assert_eq!(number("ALL"), None);
    assert_eq!(number("CAP_"), None);
    assert_eq!(number(""), None);
    assert_eq!(number("CAP_SETPCAP"), Some(pod_hostprobe::sys::CAP_SETPCAP));
    assert_eq!(number("SYS_PTRACE"), Some(pod_hostprobe::sys::CAP_SYS_PTRACE));
    assert_eq!(number("PERFMON"), Some(pod_hostprobe::sys::CAP_PERFMON));
}

#[test]
fn a_set_adds_and_removes_capabilities_by_number() {
    let s = CapSet::EMPTY.with(0).with(27);
    assert_eq!(s.bits(), (1 << 0) | (1 << 27));
    assert!(s.contains(0) && s.contains(27) && !s.contains(21));
    assert_eq!(s.without(27), CapSet::from_bits(1));
    assert_eq!(CapSet::EMPTY.with(64), CapSet::EMPTY, "a number past 63 adds nothing");
    assert!(!CapSet::from_bits(u64::MAX).contains(64));
    assert_eq!(CapSet::ALL.bits().count_ones(), 41);
    assert!(CapSet::ALL.contains(40) && !CapSet::ALL.contains(41));
    assert!(CapSet::DOCKER.contains(0) && CapSet::DOCKER.contains(27));
    assert!(!CapSet::DOCKER.contains(21), "docker's set has no CAP_SYS_ADMIN");
    assert_eq!(CapSet::default(), CapSet::EMPTY);
}

#[test]
fn a_refused_call_of_the_caps_names_the_call_and_the_capability() {
    let e = failure(&plan(None, false), CAPS_BOUNDING_STEP, sys::EPERM, 21).unwrap().to_string();
    assert!(e.contains("prctl(PR_CAPBSET_DROP) of CAP_SYS_ADMIN: EPERM"), "{e}");
    let e = failure(&plan(None, false), CAPS_STEP, sys::EPERM, Call::CapSet.code()).unwrap().to_string();
    assert!(e.contains("capability sets of the plan: capset: EPERM"), "{e}");
    let e = failure(&plan(None, false), CAPS_STEP, sys::EINVAL, Call::CapAmbientClear.code()).unwrap().to_string();
    assert!(e.contains("prctl(PR_CAP_AMBIENT_CLEAR_ALL): EINVAL"), "{e}");
    assert!(failure(&plan(None, false), 13, sys::EPERM, 0).is_none(), "another step");
    let mut p = plan(None, false);
    p.userns_ids = Some((1001, 1002));
    let e = failure(&p, IDS_STEP, sys::EINVAL, 2).unwrap().to_string();
    assert!(e.contains("the ids 1001:1002 of the plan: setresuid: EINVAL"), "{e}");
    assert_eq!(step_of(Refusal { call: Call::CapBoundingDrop, index: 27, errno: sys::EPERM }).2, 27);
}

#[test]
fn an_empty_set_of_caps_leaves_no_capability_in_the_payload() {
    pod_testkit::need_tool!("/bin/sh");
    let d = dir("caps-empty");
    let mine = std::fs::read_to_string("/proc/self/status").unwrap();
    if is_root() {
        let got = sets_of(&d, &plan(Some(CapSet::EMPTY), false)).unwrap();
        for head in ["CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"] {
            assert_eq!(line_of(&got, head), format!("{head}: 0000000000000000"), "{got}");
        }
        // With no set, the payload of root keeps a capability.
        let kept = sets_of(&d, &plan(None, false)).unwrap();
        assert_ne!(line_of(&kept, "CapBnd"), "CapBnd: 0000000000000000", "{kept}");
    } else {
        // No CAP_SETPCAP: the bounding set stays full, and with no
        // `no_new_privs` the entry refuses to run the payload.
        let refused = sets_of(&d, &plan(Some(CapSet::EMPTY), false)).unwrap_err();
        assert!(refused.contains("prctl(PR_CAPBSET_DROP) of CAP_") && refused.contains("EPERM"), "{refused}");
        let got = sets_of(&d, &plan(Some(CapSet::EMPTY), true)).unwrap();
        for head in ["CapInh", "CapPrm", "CapEff", "CapAmb"] {
            assert_eq!(line_of(&got, head), format!("{head}: 0000000000000000"), "{got}");
        }
    }
    let after = std::fs::read_to_string("/proc/self/status").unwrap();
    assert_eq!(line_of(&after, "CapBnd"), line_of(&mine, "CapBnd"), "the caller lost its bounding set");
    assert_eq!(line_of(&after, "CapEff"), line_of(&mine, "CapEff"), "the caller lost its effective set");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn chown_alone_of_the_caps_lets_chown_and_refuses_mknod() {
    pod_testkit::need_tool!("/bin/sh");
    if !is_root() {
        // Only root holds CAP_CHOWN and CAP_MKNOD of the initial namespace;
        // the userns test of the rung covers another caller.
        return;
    }
    let map = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}")).unwrap();
    if !crate::ns_user::holds_ids((1234, 1234), &map("uid_map"), &map("gid_map"), "allow") {
        pod_testkit::host::skip_line("the user namespace of this process maps no id 1234, so no chown to it passes");
        return;
    }
    let d = dir("caps-chown");
    // The node is `c 4 1`, not `c 1 3`: an Incus host makes `/dev/null`
    // and the other usual nodes for each mknod of the container, with no
    // check of CAP_MKNOD.
    let (file, node, err) = (d.join("f"), d.join("node"), d.join("err.txt"));
    std::fs::write(&file, "x").unwrap();
    let script = format!(
        "chown 1234:1234 {f} || exit 3; mknod {n} c 4 1 2> {e} && exit 4; exit 0",
        f = file.display(),
        n = node.display(),
        e = err.display()
    );
    let chown = CapSet::EMPTY.with(number("CHOWN").unwrap());
    assert_eq!(run(&d, &plan(Some(chown), false), &script), Ok(0));
    let text = std::fs::read_to_string(&err).unwrap();
    assert!(text.contains("Operation not permitted"), "mknod: {text}");
    assert!(!node.exists());
    // With no capability, chown fails too.
    std::fs::set_permissions(&file, std::os::unix::fs::PermissionsExt::from_mode(0o644)).unwrap();
    std::os::unix::fs::chown(&file, Some(0), Some(0)).unwrap();
    assert_eq!(run(&d, &plan(Some(CapSet::EMPTY), false), &script), Ok(3));
    let _ = std::fs::remove_dir_all(d);
}

/// A change of the ids leaves the process not dumpable, also where the
/// kernel sets the flag to `fs.suid_dumpable` 1 at the change, or where
/// the ids do not change. A join holds descriptors of the caller until
/// its `execve`, and the payload of the run holds `CAP_SYS_PTRACE` in the
/// user namespace of the join. The child keeps its own ids: only root
/// can call `setgroups`.
#[test]
fn a_change_of_the_ids_leaves_the_process_not_dumpable() {
    if !is_root() {
        return println!("not seen here: only root changes its groups");
    }
    let e = failure(&plan(None, false), IDS_STEP, sys::EINVAL, 3).unwrap().to_string();
    assert!(e.contains("prctl(PR_SET_DUMPABLE): EINVAL"), "{e}");
    const PR_GET_DUMPABLE: u64 = 3;
    match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            let id = |nr| unsafe { sys::syscall6(nr, 0, 0, 0, 0, 0, 0) } as u32;
            let ids = (id(sys::SYS_GETEUID), id(sys::SYS_GETEGID));
            let on = sys::set_dumpable(true).is_ok() && change_ids(ids).is_ok();
            let dumpable = unsafe { sys::sys(sys::SYS_PRCTL, [PR_GET_DUMPABLE, 0, 0, 0, 0, 0]) };
            sys::exit_group(if on && dumpable == Ok(0) { 0 } else { 1 })
        }
        Ok(pid) => {
            let mut st = 0i32;
            sys::wait4(pid, &mut st).unwrap();
            assert_eq!(st, 0, "the process is dumpable after the change of the ids");
        }
        Err(e) => panic!("fork: {e:?}"),
    }
}
