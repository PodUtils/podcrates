use super::*;
use std::cell::Cell;

/// The choice for each mode, each state of the user namespace and each
/// answer of the probe. The probe runs only for `Auto` with a PID namespace
/// in a user namespace of a payload that is not host uid 0.
#[test]
fn the_choice_follows_the_mode_the_ids_and_the_probe() {
    let refused = |e: Errno| move || Some(e);
    let works = || None;
    let uid = Some(1000);
    // Fresh never changes the plan.
    assert_eq!(choose(ProcMode::Fresh, true, true, uid, refused(sys::EACCES)), Choice::AsPlan);
    // Bind drops the PID namespace and the fresh try, with no probe.
    let never = || -> Option<Errno> { panic!("Bind does not probe") };
    assert_eq!(choose(ProcMode::Bind, true, true, uid, never), Choice::BindOnly);
    assert_eq!(choose(ProcMode::Bind, false, true, uid, never), Choice::BindOnly);
    // Auto: a refusal of the kernel or of an LSM drops the PID namespace.
    for e in [sys::EPERM, sys::EACCES] {
        assert_eq!(choose(ProcMode::Auto, true, true, uid, refused(e)), Choice::DropPid, "{e:?}");
    }
    // Another errno has another cause: the bind does not cure it.
    assert_eq!(choose(ProcMode::Auto, true, true, uid, refused(sys::ENOENT)), Choice::AsPlan);
    assert_eq!(choose(ProcMode::Auto, true, true, uid, works), Choice::AsPlan, "a fresh proc works");
    // With no PID namespace the child binds at the refusal already.
    assert_eq!(choose(ProcMode::Auto, false, true, uid, never), Choice::AsPlan);
}

/// A payload of host uid 0, an unknown host uid or no user namespace keeps
/// the plan: the host's `/proc` is never bound for it, and the probe does
/// not run.
#[test]
fn a_payload_of_host_uid_0_keeps_its_pid_namespace() {
    let ran = Cell::new(false);
    let probe = || {
        ran.set(true);
        Some(sys::EACCES)
    };
    for mode in [ProcMode::Bind, ProcMode::Auto] {
        for (userns, uid) in [(true, Some(0)), (true, None), (false, Some(1000)), (false, Some(0))] {
            assert_eq!(choose(mode, true, userns, uid, probe), Choice::AsPlan, "{mode:?} {userns} {uid:?}");
        }
    }
    assert!(!ran.get(), "the probe ran for a payload that cannot use its answer");
}

/// The host user id of an id: through the lines of the map of the caller.
#[test]
fn the_host_uid_comes_from_the_map_of_the_caller() {
    assert_eq!(host_uid(1000, "0 0 4294967295\n"), Some(1000));
    assert_eq!(host_uid(0, "         0       1000          1\n"), Some(1000));
    assert_eq!(host_uid(5, "0 100000 65536\n"), Some(100005));
    assert_eq!(host_uid(1, "0 0 1\n"), None, "an id that is not mapped");
    assert_eq!(host_uid(0, "1 0 1\n"), None);
    assert_eq!(host_uid(1, "1 0 1\n"), Some(0), "an inner id that is host root");
    assert_eq!(host_uid(0, "garbage\n"), None);
    assert_eq!(host_uid(0, ""), None);
}

/// A mode of `Fresh` leaves the PID namespace of the plan; the arm of
/// `Bind` takes it, for a mount with a user namespace of its own.
#[test]
fn the_arm_sets_the_pid_namespace_of_the_mount() {
    let mut plan = crate::tests::plain_plan();
    plan.pid_namespace = true;
    let mut m = crate::ns_user::tests::own_mount(pod_hostprobe::userns::Maps::of_caller());
    m.bind_only = true;
    arm(&plan, &mut m);
    assert!(m.pid && !m.bind_only, "Fresh keeps the plan");
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    plan.proc = ProcMode::Bind;
    arm(&plan, &mut m);
    // A caller that is host uid 0 keeps its plan.
    let map = std::fs::read_to_string("/proc/self/uid_map").unwrap();
    let binds = host_uid(euid, &map).is_some_and(|uid| uid != 0);
    assert_eq!((m.pid, m.bind_only), if binds { (false, true) } else { (true, false) }, "euid {euid}");
}

/// The probe child gives an errno in the range of an errno, and leaves no
/// mount in the mount namespace of the caller.
#[test]
fn the_probe_leaves_no_mount() {
    let before = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
    let a = fresh_proc_refused(true);
    let b = fresh_proc_refused(false);
    if let Some(e) = a.or(b) {
        assert!(e.0 > 0 && e.0 < NOT_TRIED, "{e:?}");
    }
    assert_eq!(std::fs::read_to_string("/proc/self/mountinfo").unwrap(), before);
}
