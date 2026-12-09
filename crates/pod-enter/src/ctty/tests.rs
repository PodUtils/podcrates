use super::*;
use crate::Fds;
use crate::tests::{read_to_end, spawn_sh_with};
use pod_hostprobe::sys::CBuf;

/// `_IOC(dir, 'T', nr, size)` of the build target: powerpc and mips put
/// the direction in three bits at bit 29, with no direction 1 and a write 4.
const fn ioc_t(write: bool, nr: u64, size: u64) -> u64 {
    let three = cfg!(any(target_arch = "powerpc64", target_arch = "mips", target_arch = "mips64"));
    let (dir, shift) = match (three, write) {
        (true, true) => (4u64, 29),
        (true, false) => (1, 29),
        (false, true) => (1, 30),
        (false, false) => (0, 30),
    };
    (dir << shift) | (size << 16) | ((b'T' as u64) << 8) | nr
}

/// `TIOCSPTLCK`: `_IOW('T', 0x31, int)`.
const TIOCSPTLCK: u64 = ioc_t(true, 0x31, 4);
/// `TIOCGPTPEER`: `_IO('T', 0x41)`, the slave of a master (Linux 4.13).
const TIOCGPTPEER: u64 = ioc_t(false, 0x41, 0);

/// A pty of the test: the master and the slave, or `None` where
/// `/dev/ptmx` does not give one.
fn pty() -> Option<(i64, i64)> {
    let flags = sys::O_RDWR | sys::O_NOCTTY | sys::O_CLOEXEC;
    let master = sys::open(&CBuf::new("/dev/ptmx")?, flags, 0).ok()?;
    let unlock = 0i32;
    // SAFETY: the kernel reads one int; then it opens the slave.
    let slave = unsafe { sys::sys(sys::SYS_IOCTL, [master as u64, TIOCSPTLCK, &unlock as *const i32 as u64, 0, 0, 0]) }
        .and_then(|_| unsafe { sys::sys(sys::SYS_IOCTL, [master as u64, TIOCGPTPEER, flags, 0, 0, 0]) });
    match slave {
        Ok(s) => Some((master, s)),
        Err(_) => {
            let _ = sys::close(master);
            None
        }
    }
}

fn pipe() -> (i64, i64) {
    let mut p = [0i32; 2];
    sys::pipe2(&mut p, sys::O_CLOEXEC).expect("a pipe");
    (i64::from(p[0]), i64::from(p[1]))
}

/// The pid, the process group, the session, the terminal and the
/// foreground group of that terminal, from a line of `/proc/PID/stat`.
fn ids(stat: &str) -> Option<[i64; 5]> {
    let (pid, rest) = stat.split_once(" (")?;
    let f: Vec<i64> =
        rest.rsplit_once(") ")?.1.split_whitespace().skip(2).take(4).filter_map(|w| w.parse().ok()).collect();
    Some([pid.trim().parse().ok()?, *f.first()?, *f.get(1)?, *f.get(2)?, *f.get(3)?])
}

/// Run the payload with the slave of a pty as descriptor 0, its standard
/// error into a pipe and `ctty`: the line of its `/proc/self/stat`, its
/// standard error and its exit code. `None` where the host gives no pty.
fn run(tag: &str, ctty: Option<i64>) -> Option<(String, String, i32, i64)> {
    run_script(tag, ctty, "read -r s </proc/self/stat; echo \"$s\" >&3")
}

/// As `run`, with the `SigIgn` line of `/proc/self/status` as the output.
fn run_status(tag: &str, ctty: Option<i64>) -> Option<(String, String, i32, i64)> {
    run_script(
        tag,
        ctty,
        "while read -r k v; do case $k in SigIgn:) echo \"$k $v\" >&3;; esac; done </proc/self/status",
    )
}

fn run_script(tag: &str, ctty: Option<i64>, script: &str) -> Option<(String, String, i32, i64)> {
    if let Err(why) = pod_testkit::host::tool("/bin/sh") {
        pod_testkit::host::skip_line(&why);
        return None;
    }
    let Some((master, slave)) = pty() else {
        pod_testkit::host::skip_line("/dev/ptmx gives no pty here");
        return None;
    };
    let dir = std::env::temp_dir().join(format!("pod-enter-ctty-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ((r, w), (er, ew)) = (pipe(), pipe());
    let script = script.to_string();
    let fds = Fds { pass: vec![(0, slave), (2, ew), (3, w)], ctty };
    let child = spawn_sh_with(&dir, script, fds);
    let _ = (sys::close(slave), sys::close(w), sys::close(ew));
    let (out, err) = (read_to_end(r), read_to_end(er));
    let code = child.wait().unwrap();
    let _ = (sys::close(r), sys::close(er), sys::close(master));
    let _ = std::fs::remove_dir_all(&dir);
    Some((String::from_utf8_lossy(&out).into_owned(), String::from_utf8_lossy(&err).into_owned(), code, child.pid))
}

/// With `ctty` on the slave, the payload leads a new session and its
/// process group, and the slave is its terminal with its group in the
/// foreground: `tcgetpgrp(0)` is its own group (PodUtils/podvm#584).
#[test]
fn the_pty_of_the_plan_is_the_controlling_terminal_of_the_payload() {
    let Some((out, err, code, pid)) = run("on", Some(0)) else { return };
    assert_eq!(code, 0, "{err}");
    assert!(err.is_empty(), "{err}");
    let [p, pgrp, session, tty, fg] = ids(&out).unwrap_or_else(|| panic!("no ids in {out:?}"));
    assert_eq!(p, pid, "{out}");
    assert_eq!((pgrp, session), (pid, pid), "the payload leads no session of its own: {out}");
    assert_ne!(tty, 0, "the payload has no controlling terminal: {out}");
    assert_eq!(fg, pid, "the foreground group of the terminal is not the payload's: {out}");
}

/// With no `ctty`, the payload stays in the session of the caller.
#[test]
fn with_no_ctty_the_payload_stays_in_the_session_of_the_caller() {
    let Some((out, err, code, pid)) = run("off", None) else { return };
    assert_eq!(code, 0, "{err}");
    let [_, _, session, _, _] = ids(&out).unwrap_or_else(|| panic!("no ids in {out:?}"));
    assert_ne!(session, pid, "{out}");
}

/// A `ctty` that is no terminal: one line on the standard error of the
/// payload, and the payload runs on.
#[test]
fn a_ctty_that_is_no_terminal_is_one_line_and_the_payload_runs_on() {
    let Some((out, err, code, pid)) = run("pipe", Some(3)) else { return };
    assert_eq!(code, 0, "{err}");
    let want = format!(
        "pod-enter: the payload has no controlling terminal: ioctl(3, TIOCSCTTY) failed with errno {}\n",
        sys::ENOTTY.0
    );
    assert_eq!(err, want);
    let [_, _, session, tty, _] = ids(&out).unwrap_or_else(|| panic!("no ids in {out:?}"));
    assert_eq!((session, tty), (pid, 0), "{out}");
}

#[test]
fn the_ioctl_numbers_are_the_ones_of_the_kernel() {
    assert_eq!(TIOCSCTTY, if cfg!(any(target_arch = "mips", target_arch = "mips64")) { 0x5480 } else { 0x540E });
    if cfg!(target_arch = "x86_64") || cfg!(target_arch = "aarch64") {
        assert_eq!((TIOCSPTLCK, TIOCGPTPEER), (0x4004_5431, 0x5441));
    }
}

/// SIGHUP, SIGINT and SIGQUIT as ignored in this process (what `nohup` and a
/// job in the background do), until dropped.
struct IgnoreHup;

impl IgnoreHup {
    fn new() -> IgnoreHup {
        // The handler word is `SIG_IGN` (1); mips puts the flags first.
        let mut action = [0u64; 5];
        action[usize::from(cfg!(any(target_arch = "mips", target_arch = "mips64")))] = 1;
        // SAFETY: the kernel reads one `struct sigaction`.
        for sig in [sys::SIGHUP, sys::SIGINT, sys::SIGQUIT] {
            let r = unsafe {
                sys::sys(sys::SYS_RT_SIGACTION, [sig, action.as_ptr() as u64, 0, sys::SIGSET_BYTES as u64, 0, 0])
            };
            r.expect("ignore a signal");
        }
        IgnoreHup
    }
}

impl Drop for IgnoreHup {
    fn drop(&mut self) {
        for sig in [sys::SIGHUP, sys::SIGINT, sys::SIGQUIT] {
            let _ = sys::sigdfl(sig);
        }
    }
}

/// A caller that ignores SIGHUP (`nohup`), SIGINT and SIGQUIT (a job in the
/// background) starts a payload on a new session: the payload has the
/// default of each (PodUtils/podvm#797, T-4075). With no `ctty` the payload
/// keeps the choice of the caller.
#[test]
fn a_payload_on_a_new_session_gets_the_default_sighup() {
    let _ignore = IgnoreHup::new();
    let ign = |out: &str| -> u64 {
        let hex = out.lines().find_map(|l| l.strip_prefix("SigIgn:")).unwrap_or_else(|| panic!("no SigIgn in {out:?}"));
        u64::from_str_radix(hex.trim(), 16).unwrap()
    };
    let hup = sys::sigbit(sys::SIGHUP);
    let job = sys::sigbit(sys::SIGINT) | sys::sigbit(sys::SIGQUIT);
    let Some((out, err, code, _)) = run_status("hup-on", Some(0)) else { return };
    assert_eq!(code, 0, "{err}");
    assert_eq!(ign(&out) & (hup | job), 0, "the payload ignores a signal of its terminal: {out}");
    let Some((out, err, code, _)) = run_status("hup-off", None) else { return };
    assert_eq!(code, 0, "{err}");
    let all = hup | job;
    assert_eq!(ign(&out) & all, all, "a payload with no new session loses the choice of the caller: {out}");
}
