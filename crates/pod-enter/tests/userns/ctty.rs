//! The controlling terminal of the payload in a PID namespace
//! (`Fds::ctty`, PodUtils/podvm#584): the payload, pid 2 under the init,
//! leads a new session whose terminal is the slave of a pty of the test,
//! and its process group is in the foreground. The payload of an exec that
//! joins the run (under its relay) does the same.

use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

use super::*;

/// `TIOCSPTLCK` (`_IOW('T', 0x31, int)`) and `TIOCGPTN`
/// (`_IOR('T', 0x30, unsigned int)`): powerpc swaps the direction bits.
#[cfg(not(target_arch = "powerpc64"))]
const PTY_UNLOCK_AND_NUMBER: [u64; 2] = [0x4004_5431, 0x8004_5430];
#[cfg(target_arch = "powerpc64")]
const PTY_UNLOCK_AND_NUMBER: [u64; 2] = [0x8004_5431, 0x4004_5430];

/// The master and the slave of a new pty, or a skip line.
fn pty() -> Option<(fs::File, fs::File)> {
    pty_at("/dev/ptmx").map(|(master, slave, _)| (master, slave))
}

/// The master, the slave and the number of a new pty of the `ptmx` at
/// `ptmx`, or a skip line.
pub fn pty_at(ptmx: &str) -> Option<(fs::File, fs::File, u32)> {
    let open = |path: &str| fs::OpenOptions::new().read(true).write(true).custom_flags(sys::O_NOCTTY as i32).open(path);
    let master = match open(ptmx) {
        Ok(m) => m,
        Err(e) => {
            skip_line(&format!("{ptmx} gives no pty here: {e}"));
            return None;
        }
    };
    let (unlock, mut number) = (0i32, 0u32);
    let args = [&unlock as *const i32 as u64, &mut number as *mut u32 as u64];
    for (request, arg) in PTY_UNLOCK_AND_NUMBER.into_iter().zip(args) {
        // SAFETY: each request reads or writes one 32-bit value at `arg`.
        unsafe { sys::sys(sys::SYS_IOCTL, [master.as_raw_fd() as u64, request, arg, 0, 0, 0]) }.ok()?;
    }
    Some((master, open(&format!("/dev/pts/{number}")).ok()?, number))
}

/// Read `r` until `done` holds for the bytes read, or until the end of
/// file. Each wait has a bound: a copy of the write end in another
/// process (a `clone` of another thread) must not hold the read, and a
/// missing line must fail the test with its name.
fn read_until(r: i64, what: &str, ms: i64, done: impl Fn(&[u8]) -> bool) -> Result<Vec<u8>, String> {
    let (mut out, mut buf) = (Vec::new(), [0u8; 256]);
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms as u64);
    while !done(&out) {
        let left = end.saturating_duration_since(std::time::Instant::now()).as_millis() as i64;
        let mut fds = [sys::PollFd { fd: r as i32, events: sys::POLLIN, revents: 0 }];
        match sys::ppoll(&mut fds, left) {
            Ok(0) => return Err(format!("no {what} in {ms} ms: {:?}", String::from_utf8_lossy(&out))),
            Err(e) if e != sys::EINTR => return Err(format!("ppoll while it waits for {what}: {e:?}")),
            Err(_) => continue,
            Ok(_) => {}
        }
        match sys::read(r, &mut buf) {
            Ok(n @ 1..) => out.extend_from_slice(&buf[..n as usize]),
            _ => break,
        }
    }
    Ok(out)
}

/// The payload writes the line of its `/proc/self/stat` to descriptor 3.
const STAT: &str = "read -r s </proc/self/stat; echo \"$s\" >&3";

/// Start `start` with the slave of a pty as descriptor 0 and the terminal
/// of the payload, and check the line of the payload: its pid is its
/// process group, its session and the foreground group of its terminal.
fn leads(what: &str, start: impl FnOnce(Plan) -> pod_enter::Result<i32>) {
    let Some((_master, slave)) = pty() else { return };
    let mut p = pid::with_pid(STAT);
    let mut fds = [0i32; 2];
    sys::pipe2(&mut fds, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
    p.fds = Fds { pass: vec![(0, i64::from(slave.as_raw_fd())), (3, w)], ctty: Some(0) };
    let code = start(p).map_err(|e| e.to_string());
    let _ = sys::close(w);
    let out =
        read_until(r, &format!("{what}: stat line"), 30_000, |o| o.ends_with(b"\n")).unwrap_or_else(|e| panic!("{e}"));
    let _ = sys::close(r);
    let line = String::from_utf8_lossy(&out);
    assert_eq!(code, Ok(0), "{what}: {line}");
    let (pid, rest) = line.split_once(" (").unwrap_or_else(|| panic!("{what}: no stat line: {line:?}"));
    let f: Vec<&str> = rest.rsplit_once(") ").map(|(_, r)| r.split_whitespace().collect()).unwrap_or_default();
    let pid = pid.trim();
    assert_eq!(f.get(2..4), Some(&[pid, pid][..]), "{what}: the payload leads no session of its own: {line}");
    assert_ne!(f.get(4), Some(&"0"), "{what}: the payload has no controlling terminal: {line}");
    assert_eq!(f.get(5), Some(&pid), "{what}: the group of the payload is not in the foreground: {line}");
}

/// The run, then a join of a run that waits, then the signals of the
/// terminal to its group.
pub fn leads_its_session(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut err = Vec::new();
    leads("the payload of a run in a PID namespace", |p| run_namespace(&dir, &p, &mut err));
    let run = spawn_namespace(&dir, &pid::with_pid("exec sleep 60"), &mut err).unwrap();
    pid::wait_for(&run, "sleep");
    let pidfd = sys::pidfd_open(run.pid).unwrap();
    let mut joined = Vec::new();
    leads("the payload of a join of it", |p| {
        // A join that stalls ends at 30 s with code 124.
        let ended = spawn_joined(&dir, &p, pidfd, &mut joined).and_then(|c| c.wait_bounded(30_000));
        ended.map(|b| if let pod_enter::Bounded::Exited(code) = b { code } else { 124 })
    });
    let _ = sys::close(pidfd);
    let _ = sys::kill(run.pid, 9);
    let _ = run.wait();
    let err = String::from_utf8_lossy(&err);
    assert!(!err.contains("entered chroot instead"), "the run fell back: {err}");
    relays_a_job_signal_to_the_group(root);
}

/// A payload that starts a child, in the PID namespace of a run with a
/// terminal: a SIGINT to the init (the forward of the waiter) reaches the
/// foreground group of the terminal, so the child and the payload both get
/// it (PodUtils/podvm#746).
fn relays_a_job_signal_to_the_group(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    // A caller in the background of a shell ignores SIGINT and SIGQUIT, and
    // `execve` keeps that: the product resets both for a payload with a
    // terminal. The test starts the run with both ignored, as `nohup` does.
    let _ignored = IgnoreJob::new();
    let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
    let script = r#"trap 'echo payload >&3' INT; sh -c 'trap "echo child >&3; exit 0" INT; echo ready >&3; i=0; while [ $i -lt 30 ]; do sleep 1; i=$((i+1)); done'; echo done >&3"#;
    let mut p = pid::with_pid(script);
    let mut fds = [0i32; 2];
    sys::pipe2(&mut fds, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
    p.fds = Fds { pass: vec![(0, i64::from(slave.as_raw_fd())), (3, w)], ctty: Some(0) };
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut err = Vec::new();
    let run = spawn_namespace(&dir, &p, &mut err).unwrap();
    let _ = sys::close(w);
    assert_eq!(run.terminal, pod_enter::Terminal::Relayed);
    let ready = read_until(r, "line `ready` of the payload", 30_000, |o| o.ends_with(b"ready\n"));
    let mut out = match ready {
        Ok(out) => out,
        Err(why) => {
            let _ = sys::kill(run.pid, 9);
            let _ = run.wait();
            panic!("{why} (stderr of the entry: {})", String::from_utf8_lossy(&err));
        }
    };
    let _ = sys::kill(run.pid, sys::SIGINT as i64);
    // The loop of the payload runs 30 s: a missed signal ends the wait here.
    let code = run.wait_bounded(20_000).map_err(|e| e.to_string());
    let seen = |o: &[u8]| o.windows(6).any(|w| w == b"child\n") && o.windows(8).any(|w| w == b"payload\n");
    let rest = read_until(r, "lines `child` and `payload`", 5_000, seen);
    let _ = sys::close(r);
    out.extend(rest.unwrap_or_else(|why| why.into_bytes()));
    let out = String::from_utf8_lossy(&out);
    assert_eq!(code, Ok(pod_enter::Bounded::Exited(0)), "the job signal did not end the payload in 20 s: {out}");
    assert!(out.contains("child\n") && out.contains("payload\n"), "a job signal missed a process: {out:?}");
}

/// SIGINT and SIGQUIT as ignored in this process until dropped.
struct IgnoreJob;

impl IgnoreJob {
    fn new() -> IgnoreJob {
        // The handler word is `SIG_IGN` (1); mips puts the flags first.
        let mut action = [0u64; 5];
        action[usize::from(cfg!(any(target_arch = "mips", target_arch = "mips64")))] = 1;
        for sig in [sys::SIGINT, sys::SIGQUIT] {
            // SAFETY: the kernel reads one `struct sigaction`.
            let r = unsafe {
                sys::sys(sys::SYS_RT_SIGACTION, [sig, action.as_ptr() as u64, 0, sys::SIGSET_BYTES as u64, 0, 0])
            };
            r.expect("ignore a job signal");
        }
        IgnoreJob
    }
}

impl Drop for IgnoreJob {
    fn drop(&mut self) {
        for sig in [sys::SIGINT, sys::SIGQUIT] {
            let _ = sys::sigdfl(sig);
        }
    }
}
