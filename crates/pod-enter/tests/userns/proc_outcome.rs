//! The outcome of the `/proc` step reaches the parent (`Child::proc`,
//! PodUtils/podvm#806, ask 1). A caller with no capabilities has no fresh
//! proc without a PID namespace (`EPERM`), so the rung binds the host's
//! proc: `Bound`. With a PID namespace the proc is fresh: `Fresh`. As root
//! the proc is fresh in each case. An image with no `/proc` directory
//! gives `NotMade`, and the chroot rung gives no outcome at all.
//!
//! The prediction before the fork (`proc_outcome_of`, PodUtils/podvm#823)
//! gives the outcome of each run. A plan that requires a `/proc` runs where
//! the payload gets one, and stops with no fallback where the image has no
//! `/proc` directory.

use pod_enter::ProcOutcome;

use super::pid::as_root_then_nobody;
use super::*;

/// The outcome of one run on the namespace rung, with the code
/// of the payload checked.
fn outcome(dir: &RootDir, pid: bool) -> Option<ProcOutcome> {
    let mut p = plan("test -r /proc/self/status || exit 3", None);
    p.pid_namespace = pid;
    p.proc_required = true;
    let predicted = pod_enter::proc_outcome_of(dir, &p);
    let mut err = Vec::new();
    let run = spawn_namespace(dir, &p, &mut err).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&err)));
    let code = run.wait().map_err(|e| e.to_string());
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code, Ok(0), "the payload with a PID namespace {pid}: {err}");
    assert!(!err.contains("entered chroot instead") && !err.contains("no /proc"), "{err}");
    assert_eq!(predicted, run.proc, "the prediction with a PID namespace {pid}");
    run.proc
}

pub fn forms(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let alone = if nobody::is_root() { ProcOutcome::Fresh } else { ProcOutcome::Bound };
    assert_eq!(outcome(&dir, false), Some(alone), "no PID namespace");
    assert_eq!(outcome(&dir, true), Some(ProcOutcome::Fresh), "a PID namespace");
    if !nobody::is_root() {
        return;
    }
    let mut err = Vec::new();
    let run = pod_enter::spawn(&dir, &plan("exit 0", None), &mut err).unwrap();
    assert_eq!(run.proc, None, "the chroot rung makes no proc step");
    assert_eq!(run.wait().map_err(|e| e.to_string()), Ok(0));
    fs::remove_dir(root.join("proc")).unwrap();
    assert_eq!(outcome_without_proc(&dir), Some(ProcOutcome::NotMade), "an image with no /proc");
    let mut p = plan("exit 0", None);
    p.proc_required = true;
    assert_eq!(pod_enter::proc_outcome_of(&dir, &p), Some(ProcOutcome::NotMade));
    let mut err = Vec::new();
    let e = spawn_namespace(&dir, &p, &mut err).map(|c| c.proc).expect_err("no /proc, and the plan requires one");
    let (e, err) = (e.to_string(), String::from_utf8_lossy(&err));
    assert!(e.contains("requires a /proc") && e.contains("no /proc directory"), "{e}");
    assert!(!err.contains("entered chroot instead"), "no fallback: {err}");
}

/// The run of an image with no `/proc`: the payload needs none.
fn outcome_without_proc(dir: &RootDir) -> Option<ProcOutcome> {
    let mut err = Vec::new();
    let run = spawn_namespace(dir, &plan("exit 0", None), &mut err).unwrap();
    assert_eq!(run.wait().map_err(|e| e.to_string()), Ok(0), "{}", String::from_utf8_lossy(&err));
    run.proc
}

#[test]
fn proc_outcome_reaches_the_parent_for_each_form() {
    as_root_then_nobody("proc_outcome::proc_outcome_reaches_the_parent_for_each_form", "proc-outcome", forms);
}
