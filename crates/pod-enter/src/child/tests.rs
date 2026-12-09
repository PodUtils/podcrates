//! The forward of the waiter (`Child::wait_forwarding`): a real payload, and
//! a waiter thread that blocks the signals of the test before it sends them
//! to itself. A signal that the waiter does not read then stays pending on
//! that thread, and never ends the test process.

use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};

use pod_hostprobe::sys;

use super::waiter_forwards;
use crate::{Child, WAIT_FORWARDED};

/// `si_code` of a signal of the kernel, as a terminal sends SIGINT.
pub(super) const SI_KERNEL: i32 = 0x80;
/// `si_code` of `sigqueue`.
const SI_QUEUE: i32 = -1;

/// A payload that ends with its own code on each trapped signal: 3 on
/// SIGINT, 5 on SIGQUIT, 7 on SIGUSR1. It writes "ready" after its traps,
/// so no signal comes before them. `None` where the host has no `sh`.
fn trapping_payload() -> Option<std::process::Child> {
    let script = "trap 'kill $! 2>/dev/null; exit 3' INT; trap 'kill $! 2>/dev/null; exit 5' QUIT; \
                  trap 'kill $! 2>/dev/null; exit 7' USR1; echo ready; sleep 20 & wait $!";
    let mut c = with_default_actions(Command::new("sh").args(["-c", script]).stdout(Stdio::piped())).spawn().ok()?;
    let mut line = String::new();
    BufReader::new(c.stdout.take()?).read_line(&mut line).ok()?;
    (line == "ready\n").then_some(c)
}

/// `cmd` with the default action of each signal of the tests. A test
/// process that ignores a signal (`nohup`, or a list with `&` of a shell
/// with no job control) gives that to the payload with `execve`, and `sh`
/// cannot trap a signal that it ignored at its start.
pub(super) fn with_default_actions(cmd: &mut Command) -> &mut Command {
    use std::os::unix::process::CommandExt;
    // SAFETY: after the fork the closure makes system calls only.
    unsafe {
        cmd.pre_exec(|| {
            // A zero action is the default one, on each layout of the
            // kernel's `struct sigaction`.
            let default = [0u64; 5];
            for sig in [sys::SIGHUP, sys::SIGINT, sys::SIGQUIT, sys::SIGUSR1] {
                let action = default.as_ptr() as u64;
                let _ = sys::sys(sys::SYS_RT_SIGACTION, [sig, action, 0, sys::SIGSET_BYTES as u64, 0, 0]);
            }
            Ok(())
        })
    }
}

/// Wait on `pid` with the forward, in a thread that blocks `mask` and then
/// calls `send` with its thread id. Gives the code and the text on `err`.
fn wait_on(pid: i64, mask: u64, send: impl FnOnce(i64) + Send + 'static) -> (Result<i32, String>, String) {
    wait_child(Child::of(pid), mask, send)
}

/// [`wait_on`] for a `child` with its own terminal.
pub(super) fn wait_child(
    child: Child,
    mask: u64,
    send: impl FnOnce(i64) + Send + 'static,
) -> (Result<i32, String>, String) {
    std::thread::spawn(move || {
        let mut old = 0u64;
        sys::sigblock(mask, &mut old).expect("the mask of the test signals");
        let tid = unsafe { sys::sys(sys::SYS_GETTID, [0; 6]) }.expect("gettid");
        send(tid);
        let mut err = Vec::new();
        let code = child.wait_forwarding(&mut err).map_err(|e| e.to_string());
        (code, String::from_utf8_lossy(&err).into_owned())
    })
    .join()
    .unwrap()
}

/// `tgkill` to the thread `tid` of this process: `si_code` is `SI_TKILL`.
fn tgkill(tid: i64, sig: u64) {
    let me = i64::from(std::process::id());
    unsafe { sys::sys(sys::SYS_TGKILL, [me as u64, tid as u64, sig, 0, 0, 0]) }.expect("tgkill");
}

/// `rt_tgsigqueueinfo` to the calling thread `tid` with `code`. The kernel
/// takes a code of the kernel only from the thread to itself.
pub(super) fn queue(tid: i64, sig: u64, code: i32) {
    let me = i64::from(std::process::id());
    // `siginfo_t`: `si_signo`, then `si_errno` and `si_code`, which mips
    // keeps in the other order.
    let code_at = if cfg!(any(target_arch = "mips", target_arch = "mips64")) { 4 } else { 8 };
    let mut info = [0u8; 128];
    info[0..4].copy_from_slice(&(sig as i32).to_ne_bytes());
    info[code_at..code_at + 4].copy_from_slice(&code.to_ne_bytes());
    let at = info.as_ptr() as u64;
    unsafe { sys::sys(sys::SYS_RT_TGSIGQUEUEINFO, [me as u64, tid as u64, sig, at, 0, 0]) }.expect("rt_tgsigqueueinfo");
}

/// A SIGHUP to the waiter reaches the payload, as SIGINT and SIGTERM do: the
/// payload ends with it and nothing stays (PodUtils/podvm#569).
#[test]
fn a_sighup_of_the_waiter_reaches_the_payload() {
    let Ok(payload) = with_default_actions(Command::new("sleep").arg("30")).spawn() else { return };
    let (code, err) = wait_on(i64::from(payload.id()), sys::sigbit(sys::SIGHUP), |tid| tgkill(tid, sys::SIGHUP));
    assert_eq!(code, Ok(129), "{err}");
    assert!(err.contains("forwarded SIGHUP"), "{err}");
}

/// A SIGUSR1 to the waiter reaches the payload, and the waiter gives the
/// code of the payload: the waiter does not die and leave the payload
/// (PodUtils/podvm#608).
#[test]
fn a_sigusr1_of_the_waiter_reaches_the_payload() {
    let Some(payload) = trapping_payload() else { return };
    let (code, err) = wait_on(i64::from(payload.id()), sys::sigbit(sys::SIGUSR1), |tid| tgkill(tid, sys::SIGUSR1));
    assert_eq!(code, Ok(7), "{err}");
    assert!(err.contains("forwarded SIGUSR1"), "{err}");
}

/// A SIGINT of the terminal (`SI_KERNEL`) reached the process group of the
/// payload already, so the waiter does not give it again; a SIGQUIT that a
/// process queued (`SI_QUEUE`) goes to the payload.
#[test]
fn a_sigint_of_the_terminal_is_not_forwarded_by_the_waiter() {
    let Some(payload) = trapping_payload() else { return };
    let mask = sys::sigbit(sys::SIGINT) | sys::sigbit(sys::SIGQUIT);
    let (code, err) = wait_on(i64::from(payload.id()), mask, |tid| {
        queue(tid, sys::SIGINT, SI_KERNEL);
        queue(tid, sys::SIGQUIT, SI_QUEUE);
    });
    assert_eq!(code, Ok(5), "{err}");
    assert!(err.contains("forwarded SIGQUIT"), "{err}");
    assert!(!err.contains("SIGINT"), "{err}");
}

/// The route of the waiter for a payload with a terminal: a SIGINT, a
/// SIGQUIT and a SIGTSTP go to the foreground group of the terminal
/// whoever sent them, or to the init of a PID namespace, which finds that
/// group; each other signal follows the rule of `waiter_forwards`.
#[test]
fn the_waiter_routes_a_job_signal_to_the_group_of_the_terminal() {
    use super::{Route, waiter_route};
    use crate::Terminal::{Direct, None as Bare, Relayed};
    let job = [sys::SIGINT, sys::SIGQUIT, sys::SIGTSTP];
    for code in [0, -6, SI_KERNEL] {
        for s in job {
            assert_eq!(waiter_route(s as u32, code, Direct), Route::Group, "signal {s} code {code}");
            assert_eq!(waiter_route(s as u32, code, Relayed), Route::Pid, "signal {s} code {code}");
        }
        for s in [sys::SIGHUP, sys::SIGTERM, sys::SIGUSR1] {
            for t in [Direct, Relayed, Bare] {
                assert_eq!(waiter_route(s as u32, code, t), Route::Pid, "signal {s} code {code} {t:?}");
            }
        }
        assert_eq!(waiter_route(sys::SIGWINCH as u32, code, Direct), Route::Skip);
    }
    // No terminal: the rule of `waiter_forwards`, and no SIGTSTP.
    assert_eq!(waiter_route(sys::SIGINT as u32, SI_KERNEL, Bare), Route::Skip);
    assert_eq!(waiter_route(sys::SIGINT as u32, 0, Bare), Route::Pid);
    assert_eq!(waiter_route(sys::SIGTSTP as u32, 0, Bare), Route::Skip);
}

/// The waiter reads SIGTSTP only for a payload with a terminal.
#[test]
fn the_waiter_reads_sigtstp_only_with_a_terminal() {
    use super::waiter_mask;
    let stop = sys::sigbit(sys::SIGTSTP);
    assert_eq!(waiter_mask(crate::Terminal::None), sys::PROXIED_SIGNALS);
    for t in [crate::Terminal::Direct, crate::Terminal::Relayed] {
        assert_eq!(waiter_mask(t), sys::PROXIED_SIGNALS | stop);
    }
}

/// The rule of the waiter: each signal of the list from a process; SIGINT
/// and SIGQUIT not from the kernel; no signal out of the list.
#[test]
fn the_waiter_forwards_its_list_and_not_a_signal_of_the_terminal() {
    for s in 1..=64u64 {
        let listed = WAIT_FORWARDED & sys::sigbit(s) != 0;
        assert_eq!(waiter_forwards(s as u32, 0), listed, "signal {s} from kill");
        assert_eq!(waiter_forwards(s as u32, -6), listed, "signal {s} from tgkill");
    }
    assert!(!waiter_forwards(sys::SIGINT as u32, SI_KERNEL));
    assert!(!waiter_forwards(sys::SIGQUIT as u32, SI_KERNEL));
    assert!(waiter_forwards(sys::SIGQUIT as u32, SI_QUEUE));
    assert!(waiter_forwards(sys::SIGHUP as u32, SI_KERNEL), "the hangup of a terminal can reach the waiter alone");
    assert!(!waiter_forwards(sys::SIGWINCH as u32, 0));
    assert!(!waiter_forwards(sys::SIGCHLD as u32, 0));
    assert!(!waiter_forwards(0, 0));
    assert!(!waiter_forwards(65, 0));
}

/// The mask of the process `pid`: `SigBlk` of its status, in hex.
fn blocked_of(pid: i64) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).expect("the status of the payload");
    let hex = status.lines().find_map(|l| l.strip_prefix("SigBlk:")).expect("SigBlk");
    u64::from_str_radix(hex.trim(), 16).expect("a mask in hex")
}

/// A thread that blocks SIGUSR1 starts a payload, and a SIGUSR1 reaches the
/// payload: the child sets an empty mask before its `execve` (T-1010).
#[test]
fn a_payload_of_a_thread_that_blocks_sigusr1_gets_sigusr1() {
    pod_testkit::need_tool!("/bin/sh");
    let dir = std::env::temp_dir().join(format!("pod-enter-mask-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let at = dir.clone();
    let (blocked, code) = std::thread::spawn(move || {
        let mut old = 0u64;
        sys::sigblock(sys::sigbit(sys::SIGUSR1), &mut old).expect("the mask of the caller");
        let child = crate::tests::spawn_sh(&at, "exec sleep 30".to_string(), &[]);
        // The entry returns after the `execve`: the mask is the one that
        // the payload took.
        let blocked = blocked_of(child.pid);
        let sig = if blocked & sys::sigbit(sys::SIGUSR1) == 0 { sys::SIGUSR1 } else { 9 };
        sys::kill(child.pid, sig as i64).expect("kill");
        (blocked, child.wait().map_err(|e| e.to_string()))
    })
    .join()
    .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(blocked & sys::sigbit(sys::SIGUSR1), 0, "the payload took the mask of its caller: {blocked:#x}");
    assert_eq!(code, Ok(128 + sys::SIGUSR1 as i32), "the SIGUSR1 did not end the payload");
}
