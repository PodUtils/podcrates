use super::*;

/// Each errno of a refused `execve`, its name, and the exit code of the
/// payload: 126 for a file that was found and refused, 127 for a path
/// with no file (PodUtils/podvm#639). The name ties each number to its
/// errno on the target.
const ROWS: &[(i32, &str, i32)] = &[
    (1, "EPERM", CANNOT_INVOKE),
    (7, "E2BIG", CANNOT_INVOKE),
    (8, "ENOEXEC", CANNOT_INVOKE),
    (13, "EACCES", CANNOT_INVOKE),
    (21, "EISDIR", CANNOT_INVOKE),
    (22, "EINVAL", CANNOT_INVOKE),
    (26, "ETXTBSY", CANNOT_INVOKE),
    (80, "ELIBBAD", CANNOT_INVOKE),
    (2, "ENOENT", NOT_FOUND),
    (20, "ENOTDIR", NOT_FOUND),
    (36, "ENAMETOOLONG", NOT_FOUND),
    (40, "ELOOP", NOT_FOUND),
    (12, "ENOMEM", NOT_FOUND),
];

/// The three steps that exec the payload (the candidates of the chroot
/// and the namespace rungs, the memfd, the argv of the userland rung)
/// give the same code for each errno, and the text names the errno as
/// `NAME (N)`.
#[test]
fn each_errno_of_a_refused_execve_gives_the_code_of_the_shell() {
    let p = crate::tests::plain_plan();
    for &(n, name, code) in ROWS {
        let e = sys::Errno(n);
        assert_eq!(e.name(), name, "errno {n}");
        for step in [4u8, 5, 6] {
            let err = step_failure(&p, step, e, 0);
            assert_eq!(err.payload_code(), Some(code), "{name} at step {step}: {err}");
            assert!(err.to_string().contains(&format!("{name} ({n})")), "{name} at step {step}: {err}");
        }
    }
}

fn script(tag: &str) -> std::path::PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let path = std::env::temp_dir().join(format!("pod-enter-busy-{tag}-{}", std::process::id()));
    std::fs::write(&path, b"#!/bin/sh\nexit 7\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A process that holds `path` open for writing for `secs` seconds. It is
/// a child of its own, not a descriptor of the test process: another test
/// thread that forks would copy such a descriptor and keep the file busy.
fn holder(path: &std::path::Path, secs: &str) -> std::process::Child {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut c = Command::new("/bin/sh")
        .args(["-c", "exec 3>>\"$1\"; echo ready; exec sleep \"$2\"", "sh"])
        .arg(path)
        .arg(secs)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut word = [0u8; 6];
    c.stdout.take().unwrap().read_exact(&mut word).unwrap();
    c
}

/// Fork a child that runs `execve_busy` on `path`. The child exits 7 when
/// the script runs, 126 on ETXTBSY and 100 otherwise.
fn child_of_busy(path: &std::path::Path) -> i64 {
    let c = sys::CBuf::new(path.to_str().unwrap()).unwrap();
    let argv = [c.ptr() as *const u8, std::ptr::null()];
    let envp = [std::ptr::null()];
    // SAFETY: the child does only an exec and an exit, as the launch does.
    match unsafe { sys::clone_fork(sys::SIGCHLD) }.unwrap() {
        0 => {
            let r = unsafe { execve_busy(&c, argv.as_ptr(), envp.as_ptr()) };
            sys::exit_group(if r == Err(sys::ETXTBSY) { 126 } else { 100 })
        }
        pid => pid,
    }
}

fn exit_of(pid: i64) -> i32 {
    let mut st = 0;
    sys::wait4(pid, &mut st).unwrap();
    exit_status(st)
}

/// A busy file that closes in a short time runs: the exec waits for it.
#[test]
fn an_exec_of_a_file_that_is_busy_for_a_short_time_runs() {
    let path = script("short");
    let mut h = holder(&path, "0.4");
    let pid = child_of_busy(&path);
    assert_eq!(exit_of(pid), 7);
    let _ = h.wait();
    let _ = std::fs::remove_file(&path);
}

/// A file that stays busy ends the wait, and the error still names ETXTBSY.
#[test]
fn an_exec_of_a_file_that_stays_busy_gives_up_with_etxtbsy() {
    let path = script("long");
    let mut h = holder(&path, "30");
    let pid = child_of_busy(&path);
    assert_eq!(exit_of(pid), 126);
    let _ = h.kill();
    let _ = h.wait();
    let _ = std::fs::remove_file(&path);
}
