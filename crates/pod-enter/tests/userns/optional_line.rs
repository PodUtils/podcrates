//! The line of a refused optional mount is written once, after the setup
//! passed (T-3863, PodUtils/podvm#809, ask 1). A seccomp filter on the
//! thread of the entry refuses the proc mount with `EACCES`, and in a PID
//! namespace the entry binds no host `/proc`, so the child holds one line.
//! A second filter refuses `pivot_root` with `EPERM`: that entry fails after
//! the optional mounts and must write no line. Each entry here passes the
//! same pipe as its standard error, so the pipe holds the lines of all of
//! them.

use pod_enter::ProcMode;

use super::pid::as_root_then_nobody;
use super::*;

const PROC_FLAGS: u32 = (sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC) as u32;

/// The filter on this thread: the proc mount gets `EACCES`, and `pivot_root`
/// gets `EPERM` where `pivot` is set. False where the kernel gives none.
fn deny(pivot: bool) -> bool {
    let mut rules = vec![pod_confine::Deny::call("mount", sys::SYS_MOUNT, sys::EACCES.0 as u16).when_equal(
        3,
        u32::MAX,
        PROC_FLAGS,
    )];
    if pivot {
        rules.push(pod_confine::Deny::call("pivot_root", sys::SYS_PIVOT_ROOT, sys::EPERM.0 as u16));
    }
    sys::set_no_new_privs().unwrap();
    match sys::seccomp_set_filter(&pod_confine::deny::program(&rules).unwrap(), 0) {
        Err(sys::ENOSYS) if pod_testkit::host::emulated() => {
            skip_line("qemu-user gives ENOSYS to seccomp(2): no filter refuses the mount");
            false
        }
        r => r.map(|_| true).unwrap(),
    }
}

/// One entry in a thread of its own. `Ok(code)` of the payload, or the
/// error of the entry.
fn entry(dir: &RootDir, w: i64, pivot: bool) -> Option<Result<i32, String>> {
    let mut p = plan("exit 0", None);
    p.pid_namespace = true;
    p.proc = ProcMode::Fresh;
    p.fds = Fds { pass: vec![(2, w)], ctty: None };
    std::thread::scope(|s| {
        s.spawn(|| {
            if !deny(pivot) {
                return None;
            }
            let mut err = Vec::new();
            Some(match spawn_namespace(dir, &p, &mut err) {
                Ok(child) => child.wait().map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            })
        })
        .join()
        .unwrap()
    })
}

/// Each entry of `pivots` in a row, over one pipe. The results and what
/// the pipe holds.
fn rows(dir: &RootDir, pivots: &[bool]) -> Option<(Vec<Result<i32, String>>, String)> {
    let mut fds = [0i32; 2];
    sys::pipe2(&mut fds, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
    let results: Option<Vec<_>> = pivots.iter().map(|&pivot| entry(dir, w, pivot)).collect();
    let _ = sys::close(w);
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    while let Ok(n @ 1..) = sys::read(r, &mut buf) {
        out.extend_from_slice(&buf[..n as usize]);
    }
    let _ = sys::close(r);
    Some((results?, String::from_utf8_lossy(&out).into_owned()))
}

pub fn forms(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let Some((codes, err)) = rows(&dir, &[false]) else { return };
    assert_eq!(codes, [Ok(0)], "{err}");
    assert_eq!(err.matches("with no /proc").count(), 1, "a passed entry writes the line once: {err}");
    let (codes, err) = rows(&dir, &[true]).unwrap();
    assert!(codes[0].as_ref().is_err_and(|e| e.contains("pivot_root")), "the pivot refusal: {codes:?}");
    assert_eq!(err, "", "a refused entry writes no line");
    let (codes, err) = rows(&dir, &[true, false]).unwrap();
    assert!(codes[0].is_err() && codes[1] == Ok(0), "{codes:?}: {err}");
    assert_eq!(err.matches("with no /proc").count(), 1, "two entries in a row, one line: {err}");
}

#[test]
fn the_line_of_an_optional_mount_is_written_once_after_the_setup() {
    as_root_then_nobody(
        "optional_line::the_line_of_an_optional_mount_is_written_once_after_the_setup",
        "optional-line",
        forms,
    );
}
