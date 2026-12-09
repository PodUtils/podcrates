//! The waiter and a payload with a terminal (`Fds::ctty`, PodUtils/podvm#746):
//! a real payload that leads its own session on the slave of a pty, and a
//! waiter thread that queues the signal of a terminal (`SI_KERNEL`) to
//! itself. The payload is not in the group of the waiter, so the waiter must
//! give the signal to the foreground group of the terminal of the payload.

use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use pod_hostprobe::sys;

use super::tests::{SI_KERNEL, queue, wait_child, with_default_actions};
use crate::{Child, Terminal};

/// The signals that the test thread holds back from the test process.
const JOB: u64 = (1 << (sys::SIGINT - 1)) | (1 << (sys::SIGQUIT - 1)) | (1 << (sys::SIGTSTP - 1));

/// A payload of `sh -c script` that leads a session. Its terminal is
/// `slave` where `own` is set, and it has none where not. It writes `ready`
/// to its output after its traps, and it gives its lines to `$OUT`. A
/// script runs the text of `$INNER` as a child with `sh -c "$INNER"`.
/// `None` where the host has no `sh`.
fn payload(script: &str, inner: &str, slave: File, own: bool, out: &PathBuf) -> Option<std::process::Child> {
    let mut cmd = Command::new("sh");
    cmd.args(["-c", script]).env("OUT", out).env("INNER", inner).stdin(Stdio::from(slave)).stdout(Stdio::piped());
    with_default_actions(&mut cmd);
    // SAFETY: after the fork the closure makes system calls only. The
    // order is the one of `Ctty::take`: a new session, then the terminal.
    unsafe {
        cmd.pre_exec(move || {
            let _ = sys::setsid();
            if own {
                let _ = sys::sys(sys::SYS_IOCTL, [0, crate::ctty::TIOCSCTTY, 0, 0, 0, 0]);
            }
            Ok(())
        })
    };
    let mut c = cmd.spawn().ok()?;
    let mut line = String::new();
    BufReader::new(c.stdout.take()?).read_line(&mut line).ok()?;
    (line == "ready\n").then_some(c)
}

/// A file of the test for `$OUT`.
fn out_file(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("pod-enter-term-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&path);
    path
}

/// Wait on `payload` as a [`Terminal`] of `kind`, and send `signo` as a
/// terminal does. Gives the code and the text on `err`.
fn wait_signalled(p: &std::process::Child, kind: Terminal, signo: u64) -> (Result<i32, String>, String) {
    let child = Child { terminal: kind, ..Child::of(i64::from(p.id())) };
    wait_child(child, JOB, move |tid| queue(tid, signo, SI_KERNEL))
}

/// A payload that starts a child in its group: a SIGINT of the terminal
/// reaches both. The old forward gave it to the payload alone, and the
/// child ran to its bound.
#[test]
fn a_terminal_sigint_reaches_the_payload_and_its_child() {
    let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
    let out = out_file("both");
    let inner = r#"trap 'echo child >> "$OUT"; exit 0' INT; echo ready; i=0; while [ $i -lt 60 ]; do sleep 0.1; i=$((i+1)); done"#;
    let script = r#"trap 'echo payload >> "$OUT"' INT; sh -c "$INNER""#;
    let Some(p) = payload(script, inner, slave, true, &out) else { return };
    let (code, err) = wait_signalled(&p, Terminal::Direct, sys::SIGINT);
    let lines = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, Ok(0), "{err}");
    assert!(err.contains("forwarded SIGINT to the foreground group of its terminal"), "{err}");
    assert!(lines.contains("child\n") && lines.contains("payload\n"), "a line is missing: {lines:?} {err}");
}

/// A payload with job control puts its foreground job in a group of its
/// own: the SIGINT of the terminal reaches the job and not the shell.
#[test]
fn a_terminal_sigint_reaches_the_foreground_job_and_not_the_shell() {
    let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
    let out = out_file("job");
    let inner = r#"trap 'echo job >> "$OUT"; exit 0' INT; echo ready; i=0; while [ $i -lt 40 ]; do sleep 0.1; i=$((i+1)); done"#;
    let script = r#"trap 'echo shell >> "$OUT"' INT; set -m; sh -c "$INNER""#;
    let Some(p) = payload(script, inner, slave, true, &out) else { return };
    let (code, err) = wait_signalled(&p, Terminal::Direct, sys::SIGINT);
    let lines = std::fs::read_to_string(&out).unwrap_or_default();
    let _ = std::fs::remove_file(&out);
    assert_eq!(code, Ok(0), "{err}");
    assert_eq!(lines, "job\n", "the foreground job alone gets the signal: {err}");
}

/// A payload alone in its group (its own session): the group of its
/// terminal is its own group, and the signals reach it. SIGTSTP too: the
/// waiter reads it for a payload with a terminal.
#[test]
fn a_payload_in_its_own_group_gets_a_terminal_sigint_and_sigtstp() {
    for (signo, want) in [(sys::SIGINT, 3), (sys::SIGTSTP, 6)] {
        let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
        let out = out_file("alone");
        let script = "trap 'exit 3' INT; trap 'exit 6' TSTP; echo ready; sleep 20 & wait $!";
        let Some(p) = payload(script, "", slave, true, &out) else { return };
        let (code, err) = wait_signalled(&p, Terminal::Direct, signo);
        assert_eq!(code, Ok(want), "signal {signo}: {err}");
        assert!(err.contains("to the foreground group of its terminal"), "{err}");
    }
}

/// A payload with no terminal of its own (`TIOCSCTTY` refused): the group
/// is not known, and the waiter gives the signal to the payload alone.
#[test]
fn a_payload_with_no_terminal_gets_the_signal_at_its_pid() {
    let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
    let out = out_file("none");
    let Some(p) = payload("trap 'exit 3' INT; echo ready; sleep 20 & wait $!", "", slave, false, &out) else { return };
    let (code, err) = wait_signalled(&p, Terminal::Direct, sys::SIGINT);
    assert_eq!(code, Ok(3), "{err}");
    assert!(err.contains("forwarded SIGINT to the payload"), "{err}");
}

/// A plan with no terminal: the waiter does not give the SIGINT of the
/// terminal at all (the payload got it with its group), and it does not read
/// SIGTSTP.
#[test]
fn a_plan_with_no_terminal_gives_no_terminal_sigint() {
    let Some((_master, slave)) = pod_testkit::pty::pair() else { return };
    let out = out_file("plain");
    let Some(p) =
        payload("trap 'exit 3' INT; trap 'exit 5' USR1; echo ready; sleep 20 & wait $!", "", slave, true, &out)
    else {
        return;
    };
    let id = i64::from(p.id());
    let mask = JOB | (1 << (sys::SIGUSR1 - 1));
    let (code, err) = wait_child(Child::of(id), mask, |tid| {
        queue(tid, sys::SIGINT, SI_KERNEL);
        queue(tid, sys::SIGUSR1, -1);
    });
    assert_eq!(code, Ok(5), "{err}");
    assert!(!err.contains("SIGINT"), "{err}");
}
