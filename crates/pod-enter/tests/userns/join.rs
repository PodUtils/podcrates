//! The join of a run in the user namespace of the caller, with the ids of
//! the plan (PodUtils/podvm#794, ask 1; T-3395). The run has a mount
//! namespace that the user namespace of the caller owns, and it took no
//! lock. The join makes a nested user namespace and a copy of the mounts in
//! it before it changes to the ids, so the mounts are locked and a
//! setuid-root file of the image gives no euid 0. As root, the test starts
//! again as uid 0 of a user namespace of a range
//! (`range::in_a_range`); as another user it prints nothing.

use std::os::unix::process::CommandExt;

use super::range::{OF_ROOT, in_a_range};
use super::*;

#[test]
fn a_join_of_a_run_in_the_caller_namespace_takes_the_lock() {
    in_a_range("join::a_join_of_a_run_in_the_caller_namespace_takes_the_lock", body);
}

/// The run: a `sleep` in a mount namespace of its own in the user
/// namespace of this process. No lock, as a run that took none.
fn unlocked_run() -> std::process::Child {
    let mut run = std::process::Command::new("sleep");
    run.arg("60");
    // SAFETY: `unshare` is async-signal-safe.
    unsafe {
        run.pre_exec(|| sys::unshare(sys::CLONE_NEWNS).map(drop).map_err(|e| std::io::Error::from_raw_os_error(e.0)))
    };
    run.spawn().expect("a run of sleep")
}

fn body(root: &Path) {
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut run = unlocked_run();
    let pidfd = sys::pidfd_open(i64::from(run.id())).unwrap();
    // The probe exits with its euid: 1001 gives 233; the file gives 0 where
    // the join keeps the user namespace that maps the id 0.
    let script = format!(
        "/bin/probe; test $? = 233 || exit 3; test \"$(id -u)\" = 1001 || exit 4; \
         test \"$(id -g)\" = 1002 || exit 5; \
         echo y >> /{OF_ROOT} 2>/dev/null && exit 6; exit 0"
    );
    let mut p = plan(&script, None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let code = spawn_joined(&dir, &p, pidfd, &mut err).and_then(|c| c.wait());
    let _ = sys::close(pidfd);
    let _ = run.kill();
    let _ = run.wait();
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the join has the euid 0, or it has no lock: {err}");
    assert!(!err.contains("does not share the mounts"), "{err}");
}
