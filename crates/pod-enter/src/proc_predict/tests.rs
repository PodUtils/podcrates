use super::*;
use crate::ns_proc_mode::of_status;

/// The rule of the child for each result of the fresh proc, each owner of
/// the mount namespace, each PID namespace and each state of the host's
/// `/proc`. The bind comes only at `EPERM` or `EACCES` with no PID
/// namespace.
#[test]
fn the_rule_gives_the_outcome_of_the_child() {
    let (perm, acces, noent) = (Some(Err(sys::EPERM)), Some(Err(sys::EACCES)), Some(Err(sys::ENOENT)));
    // (fresh, user, pid, host proc, outcome)
    let rows = [
        (Some(Ok(())), true, true, true, ProcOutcome::Fresh),
        (Some(Ok(())), false, false, false, ProcOutcome::Fresh),
        (perm, true, false, true, ProcOutcome::Bound),
        (acces, true, false, true, ProcOutcome::Bound),
        (acces, false, false, true, ProcOutcome::Bound),
        (perm, true, false, false, ProcOutcome::None(sys::EPERM)),
        (perm, true, true, true, ProcOutcome::None(sys::EPERM)),
        (acces, false, true, true, ProcOutcome::None(sys::EACCES)),
        (noent, true, false, true, ProcOutcome::None(sys::ENOENT)),
        (None, true, false, true, ProcOutcome::Bound),
        (None, true, false, false, ProcOutcome::None(sys::EPERM)),
    ];
    for (fresh, user, pid, host, want) in rows {
        assert_eq!(proc_rule(fresh, user, pid, host), want, "{fresh:?} user {user} pid {pid} host {host}");
    }
}

/// The rule agrees with the choice of the child (`binds_host_proc`) on each
/// errno of a refusal.
#[test]
fn the_rule_binds_where_the_child_binds() {
    for e in 1..140 {
        let e = Errno(e);
        for (user, pid) in [(true, true), (true, false), (false, true), (false, false)] {
            let bound = proc_rule(Some(Err(e)), user, pid, true) == ProcOutcome::Bound;
            assert_eq!(bound, binds_host_proc(e, user, !user, pid), "{e:?} {user} {pid}");
        }
    }
}

/// A payload with no `/proc` stops a plan that requires one, and the
/// refusal names the cause. A fresh or a bound proc passes.
#[test]
fn require_stops_a_payload_with_no_proc() {
    assert_eq!(require(ProcOutcome::Fresh), Ok(()));
    assert_eq!(require(ProcOutcome::Bound), Ok(()));
    assert_eq!(require(ProcOutcome::None(sys::EACCES)), Err((NS_PROC_REQUIRE_STEP, sys::EACCES, 0)));
    assert_eq!(require(ProcOutcome::NotMade), Err((NS_PROC_REQUIRE_STEP, sys::ENOENT, 1)));
    let text = |e, at| failure(NS_PROC_REQUIRE_STEP, e, at).expect("a refusal").to_string();
    let e = text(sys::EACCES, 0);
    assert!(e.contains("requires a /proc") && e.contains("EACCES (13)") && e.contains("did not run"), "{e}");
    assert!(text(sys::ENOENT, 1).contains("no /proc directory"));
    assert!(failure(NS_PROC_REQUIRE_STEP - 1, sys::EPERM, 0).is_none());
    // Not a setup step: the entry does not fall back to chroot.
    assert!(crate::entry::ns_setup_step(NS_PROC_REQUIRE_STEP).is_none());
    let mut plan = crate::tests::plain_plan();
    assert!(refuse_fallback(&plan, "the cause").is_ok());
    plan.proc_required = true;
    let e = refuse_fallback(&plan, "the cause").expect_err("a refusal").to_string();
    assert!(e.contains("requires a /proc") && e.ends_with("the cause"), "{e}");
}

/// The wait status of a probe child: a mount, an errno, a child that did
/// not reach the mount, and a signal.
#[test]
fn the_status_of_the_probe_gives_its_answer() {
    assert_eq!(of_status(0), Probe::Mounted);
    assert_eq!(of_status(13 << 8), Probe::Refused(sys::EACCES));
    assert_eq!(of_status(255 << 8), Probe::Setup);
    assert_eq!(of_status(9), Probe::Unknown);
}

/// An image with no `/proc` directory gives `NotMade` with no probe. An
/// image with one gives an outcome of the rule, or no answer, and the probe
/// leaves no mount in the mount namespace of the caller.
#[test]
fn the_prediction_reads_the_image_and_leaves_no_mount() {
    let dir = std::env::temp_dir().join(format!("pod-enter-proc-predict-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut plan = crate::tests::plain_plan();
    let root = RootDir::open(dir.to_str().unwrap()).unwrap();
    assert_eq!(proc_outcome_of(&root, &plan), Some(ProcOutcome::NotMade));
    std::fs::create_dir(dir.join("proc")).unwrap();
    let before = std::fs::read_to_string("/proc/self/mountinfo").unwrap();
    for pid in [false, true] {
        plan.pid_namespace = pid;
        let got = proc_outcome_of(&root, &plan);
        assert!(got != Some(ProcOutcome::NotMade), "{got:?}");
        if pid && let Some(o) = got {
            assert_ne!(o, ProcOutcome::Bound, "no bind in a PID namespace");
        }
    }
    assert_eq!(std::fs::read_to_string("/proc/self/mountinfo").unwrap(), before);
    let _ = std::fs::remove_dir_all(&dir);
}
