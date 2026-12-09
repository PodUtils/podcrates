//! The plan option `proc` (T-3454, PodUtils/podcrates#317, ask 2). Where a
//! security module refuses a fresh procfs, `Auto` trades the PID namespace
//! for a bound host `/proc`, and `Bind` does it with no fresh try. A seccomp
//! filter on the thread of the entry forces the refusal: `mount(2)` with
//! exactly the flags of the proc mount gets `EACCES`, as an AppArmor profile
//! `deny mount fstype=proc,` gives it. A payload of host uid 0 keeps its PID
//! namespace and gets no `/proc`. The check of the filter needs a kernel
//! with `seccomp(2)`.

use pod_enter::{ProcMode, ProcOutcome};

use super::pid::as_root_then_nobody;
use super::*;

/// The flags of the proc mount of the rung (`ns_optional`): no other mount
/// of the rung has exactly these.
const PROC_FLAGS: u32 = (sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC) as u32;

/// What a run gives back: the outcome, the code, and the lines of the entry and
/// of the standard error of the payload (where the child of the rung writes
/// the line of a refused mount).
type Run = (Option<ProcOutcome>, Result<i32, String>, String);

/// One run of `script` on the namespace rung. `refuse`: the thread of the
/// entry holds a filter that denies the fresh proc with `EACCES`. `None`
/// where the kernel gives no filter.
fn run(dir: &RootDir, script: &str, mode: ProcMode, refuse: bool) -> Option<Run> {
    let mut p = plan(script, None);
    p.pid_namespace = true;
    p.proc = mode;
    std::thread::scope(|s| {
        s.spawn(|| {
            if refuse && !deny_the_proc_mount() {
                return None;
            }
            let mut fds = [0i32; 2];
            sys::pipe2(&mut fds, sys::O_CLOEXEC).unwrap();
            let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
            p.fds = Fds { pass: vec![(2, w)], ctty: None };
            let mut err = Vec::new();
            let child = spawn_namespace(dir, &p, &mut err).unwrap_or_else(|e| panic!("{e}: {}", lines(&err)));
            let _ = sys::close(w);
            let code = child.wait().map_err(|e| e.to_string());
            let mut buf = [0u8; 512];
            while let Ok(n @ 1..) = sys::read(r, &mut buf) {
                err.extend_from_slice(&buf[..n as usize]);
            }
            let _ = sys::close(r);
            Some((child.proc, code, lines(&err)))
        })
        .join()
        .unwrap()
    })
}

fn lines(err: &[u8]) -> String {
    String::from_utf8_lossy(err).into_owned()
}

/// The filter on this thread. False where the kernel gives none.
fn deny_the_proc_mount() -> bool {
    let deny =
        [pod_confine::Deny::call("mount", sys::SYS_MOUNT, sys::EACCES.0 as u16).when_equal(3, u32::MAX, PROC_FLAGS)];
    sys::set_no_new_privs().unwrap();
    match sys::seccomp_set_filter(&pod_confine::deny::program(&deny).unwrap(), 0) {
        Err(sys::ENOSYS) if pod_testkit::host::emulated() => {
            skip_line("qemu-user gives ENOSYS to seccomp(2): no filter refuses the proc mount");
            false
        }
        r => r.map(|_| true).unwrap(),
    }
}

/// The payload reads its own `/proc/self`: the shell opens the file, so the
/// pid is its own.
const BOUND: &str = r#"read p rest < /proc/self/stat; test "$p" = "$$" || exit 3"#;

/// The same, and the payload cannot signal pid 1: its user id is not the
/// owner of that process.
const BOUND_NO_SIGNAL: &str =
    r#"read p rest < /proc/self/stat; test "$p" = "$$" || exit 3; if kill -0 1; then exit 4; fi"#;

/// The payload is pid 2, under the init of its PID namespace.
const IN_PID_NAMESPACE: &str = "test $$ -eq 2 || exit 5; test -r /proc/self/status || exit 3";

/// A fresh proc that works gives the PID namespace and a `Fresh` proc, with
/// each mode but `Bind`.
fn fresh(dir: &RootDir) {
    for mode in [ProcMode::Fresh, ProcMode::Auto] {
        let (proc, code, err) = run(dir, IN_PID_NAMESPACE, mode, false).unwrap();
        assert_eq!((proc, code), (Some(ProcOutcome::Fresh), Ok(0)), "{mode:?}: {err}");
    }
}

/// As a caller with no capabilities, or as root of a user namespace (its
/// host uid is not 0): the PID namespace goes, and the host's `/proc`
/// comes, with `Auto` at the refusal and with `Bind` at once. `alone`: the
/// payload cannot signal a process of the host (a caller with no
/// capabilities has a user namespace of its own).
fn mapped(dir: &RootDir, alone: bool) {
    let bound = if alone { BOUND_NO_SIGNAL } else { BOUND };
    fresh(dir);
    let Some((proc, code, err)) = run(dir, "exit 0", ProcMode::Fresh, true) else { return };
    assert_eq!((proc, code), (Some(ProcOutcome::None(sys::EACCES)), Ok(0)), "Fresh keeps the refusal: {err}");
    assert!(err.contains("errno 13") && err.contains("in a PID namespace"), "{err}");
    let (proc, code, err) = run(dir, bound, ProcMode::Auto, true).unwrap();
    assert_eq!((proc, code), (Some(ProcOutcome::Bound), Ok(0)), "Auto at the refusal: {err}");
    assert!(!err.contains("no /proc"), "{err}");
    let (proc, code, err) = run(dir, bound, ProcMode::Bind, false).unwrap();
    assert_eq!((proc, code), (Some(ProcOutcome::Bound), Ok(0)), "Bind with no refusal: {err}");
    let (proc, code, err) = run(dir, bound, ProcMode::Bind, true).unwrap();
    assert_eq!((proc, code), (Some(ProcOutcome::Bound), Ok(0)), "Bind needs no fresh proc: {err}");
}

/// As host uid 0 (the initial user namespace): each mode keeps the PID namespace,
/// and a refused proc gives none, with the reason on the standard error.
fn host_root(dir: &RootDir) {
    fresh(dir);
    for mode in [ProcMode::Auto, ProcMode::Bind] {
        let Some((proc, code, err)) = run(dir, "test $$ -eq 2", mode, true) else { return };
        assert_eq!((proc, code), (Some(ProcOutcome::None(sys::EACCES)), Ok(0)), "{mode:?}: {err}");
        assert!(err.contains("does not bind the host's /proc in a PID namespace"), "{mode:?}: {err}");
    }
}

pub fn forms(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let initial =
        std::fs::read_to_string("/proc/self/uid_map").is_ok_and(|m| pod_hostprobe::userns::is_initial_map(&m));
    match (nobody::is_root(), initial) {
        (true, true) => host_root(&dir),
        (true, false) => mapped(&dir, false),
        (false, _) => mapped(&dir, true),
    }
}

#[test]
fn proc_mode_trades_the_pid_namespace_for_a_bound_proc() {
    as_root_then_nobody("proc_mode::proc_mode_trades_the_pid_namespace_for_a_bound_proc", "proc-mode", forms);
}
