use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc;
use std::time::Duration;

use super::*;

#[test]
fn a_name_is_found_in_the_path_of_the_caller() {
    let dir = std::env::temp_dir().join(format!("pod-hold-resolve-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let tool = dir.join("tool");
    std::fs::write(&tool, "#!/bin/sh\n").unwrap();
    let plain = dir.join("plain");
    std::fs::write(&plain, "").unwrap();
    std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths(["/nonexistent".into(), dir.clone()]).unwrap();
    assert_eq!(resolve("tool", Some(&path)).unwrap(), tool);
    assert_eq!(resolve("plain", Some(&path)).unwrap_err().class, Class::NotFound, "not executable");
    // A path with a `/` is checked as a bare name is.
    let shown = |p: &Path| p.to_str().unwrap().to_owned();
    assert_eq!(resolve(&shown(&tool), None).unwrap(), tool);
    assert_eq!(resolve(&shown(&plain), None).unwrap_err().class, Class::Permission, "no execute bit");
    assert_eq!(resolve(&shown(&dir), None).unwrap_err().class, Class::Permission, "a directory");
    assert_eq!(resolve("./x/y", Some(&path)).unwrap_err().class, Class::NotFound);
    assert_eq!(resolve("absent", None).unwrap_err().class, Class::NotFound);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_nul_byte_is_a_usage_failure() {
    let e = Program::new(Path::new("/bin/true"), &["true", "a\0b"], &[] as &[&str]).unwrap_err();
    assert_eq!(e.class, Class::Usage);
}

/// The descriptor that the stand-in emulator closes.
static PROBE: AtomicI32 = AtomicI32::new(-1);
/// The write end of the report of the stand-in emulator.
static REPORT: AtomicI32 = AtomicI32::new(-1);

/// A stand-in for an emulator of `execve` in the child (podvm's handler of
/// Syscall User Dispatch): it closes a descriptor, then opens a socket,
/// before the real `execve`. Both calls are stopped calls of
/// `Calls::sockets`. The report has the return of `close`, 1 when the
/// descriptor is gone after it, and the errno of `socket` (0 for a socket).
fn emulator() {
    let probe = PROBE.load(Ordering::Relaxed);
    // SAFETY: async-signal-safe system calls on a buffer of this frame.
    unsafe {
        let closed = libc::close(probe);
        let gone = libc::fcntl(probe, libc::F_GETFD) < 0 && *libc::__errno_location() == libc::EBADF;
        let socket = libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0);
        let refused = if socket < 0 { *libc::__errno_location() } else { 0 };
        let words = [closed, i32::from(gone), refused];
        libc::write(REPORT.load(Ordering::Relaxed), words.as_ptr().cast(), size_of_val(&words));
    }
}

// PodUtils/podnet#817: `start` read the exec pipe before it gave back the
// listener, and nobody answered a stopped call of the child before its
// `execve`. The test has a time limit: the defect is a failure, not a hang.
#[test]
fn spawn_answers_each_stopped_call_of_the_child_before_its_execve() {
    let probe = OwnedFd::from(std::fs::File::open("/dev/null").unwrap());
    let (report_read, report_write) = cloexec_pipe().unwrap();
    PROBE.store(probe.as_raw_fd(), Ordering::Relaxed);
    REPORT.store(report_write.as_raw_fd(), Ordering::Relaxed);
    let mut program = Program::new(Path::new("/bin/true"), &["true"], &[] as &[&str]).unwrap();
    if native::check(Path::new("/bin/true")).is_err() {
        // A build of another ABI (i686 on x86_64): `start` refuses the
        // program of the host, and the test binary is the program.
        let refused = start(program, &Calls::sockets()).unwrap_err();
        assert_eq!(refused.class, Class::Unsupported, "{}", refused.chain());
        let me = std::env::current_exe().unwrap();
        program = Program::new(&me, &["me", "--list", "--exact", "no-such-test"], &[] as &[&str]).unwrap();
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(launch(program, &Calls::sockets(), Some(emulator), |_| {}, reap));
    });
    let started = match rx.recv_timeout(Duration::from_secs(20)) {
        Err(_) => panic!("start did not return in 20 s: a stopped call of the child before its execve got no answer"),
        Ok(Err(e)) => {
            println!("SKIP: the host refuses a seccomp listener: {}", e.chain());
            return;
        }
        Ok(Ok(started)) => started,
    };
    drop(report_write);
    let mut bytes = [0u8; 12];
    std::io::Read::read_exact(&mut std::fs::File::from(report_read), &mut bytes).expect("the report of the child");
    let word = |i: usize| i32::from_ne_bytes(bytes[i * 4..i * 4 + 4].try_into().unwrap());
    assert_eq!((word(0), word(1)), (0, 1), "the kernel ran the close of the child (CONTINUE)");
    assert_eq!(word(2), libc::EPERM, "no socket gets past the hold before the execve");
    // The program runs now, and its calls go to the listener of the caller:
    // the kernel runs each of them.
    let lfd = started.listener.as_raw_fd();
    loop {
        let mut pfd = libc::pollfd { fd: lfd, events: libc::POLLIN, revents: 0 };
        // SAFETY: one pollfd of this frame.
        assert!(unsafe { libc::poll(&mut pfd, 1, 10_000) } > 0, "the program ends in 10 s");
        if pfd.revents & libc::POLLIN == 0 {
            break;
        }
        if let Ok(req) = receive(lfd) {
            proceed(lfd, req.id).unwrap();
        }
    }
    let mut status = 0;
    // SAFETY: waitpid of the child of this test.
    unsafe { libc::waitpid(started.pid, &mut status, 0) };
    assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 0, "the program ran: status {status:#x}");
}

/// The program of a test that this build can run (see `native`).
fn runs_here() -> Program {
    match native::check(Path::new("/bin/true")) {
        Ok(()) => Program::new(Path::new("/bin/true"), &["true"], &[] as &[&str]).unwrap(),
        Err(_) => {
            let me = std::env::current_exe().unwrap();
            Program::new(&me, &["me", "--list", "--exact", "no-such-test"], &[] as &[&str]).unwrap()
        }
    }
}

/// An `execve` that never ends.
fn hangs() {
    // SAFETY: an async-signal-safe call that no filter stops.
    unsafe { libc::pause() };
}

/// The caller has the pid while the `execve` of the child hangs: it ends the child,
/// the start returns, and the caller reaps the child and gets its status.
#[test]
fn the_caller_ends_a_child_whose_execve_hangs() {
    let (tell, told) = mpsc::channel();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let forked = move |pid| tell.send(pid).unwrap();
        let reap = |_| panic!("no execve failed");
        let _ = tx.send(launch(runs_here(), &Calls::sockets(), Some(hangs), forked, reap));
    });
    let Ok(pid) = told.recv_timeout(Duration::from_secs(20)) else {
        match rx.try_recv() {
            Ok(Err(e)) => return println!("SKIP: the host refuses a seccomp listener: {}", e.chain()),
            other => panic!("no pid in 20 s: {other:?}"),
        }
    };
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "the start waits with the execve");
    // SAFETY: a signal to the child of this test, which nobody reaped.
    assert_eq!(unsafe { libc::kill(pid, libc::SIGKILL) }, 0);
    let started = rx.recv_timeout(Duration::from_secs(20)).expect("the start returns").expect("a started child");
    assert_eq!(started.pid, pid);
    let mut status = 0;
    // SAFETY: waitpid of the child of this test.
    assert_eq!(unsafe { libc::waitpid(pid, &mut status, 0) }, pid, "nobody reaped it before");
    assert!(libc::WIFSIGNALED(status) && libc::WTERMSIG(status) == libc::SIGKILL, "status {status:#x}");
}

/// The caller alone reaps the child whose `execve` failed.
#[test]
fn the_caller_reaps_the_child_whose_execve_failed() {
    let dir = std::env::temp_dir().join(format!("pod-hold-reap-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let absent = dir.join("absent");
    let program = Program::new(&absent, &["absent"], &[] as &[&str]).unwrap();
    let (mut child, mut status) = (0, 0);
    let forked = |pid| child = pid;
    let mut reaped = 0;
    // SAFETY: waitpid of the child of this start.
    let reap = |pid| reaped = unsafe { libc::waitpid(pid, &mut status, 0) };
    let failed = start_with(program, &Calls::sockets(), forked, reap).unwrap_err();
    std::fs::remove_dir_all(&dir).unwrap();
    if child == 0 {
        return println!("SKIP: the host refuses a seccomp listener: {}", failed.chain());
    }
    assert_eq!(failed.class, Class::NotFound, "{}", failed.chain());
    assert_eq!(reaped, child, "the child was there for the caller");
    assert!(libc::WIFEXITED(status) && libc::WEXITSTATUS(status) == 127, "status {status:#x}");
}
