//! The case of T-1635: the child of a join holds the descriptors of the
//! caller until its `execve`, and must not be dumpable after its join.
//!
//! A run with no PID namespace waits; its payload sees each process of the
//! host in its `/proc`. A thread of this process joins that run. Before the
//! join, the thread puts a seccomp filter on itself that stops each
//! `execve` and `execveat` for a user notification. The child of the join
//! gets the filter: it stops at its first exec, after its join, and waits
//! for the answer of this process. The window between the join and the
//! exec stays open until the check ends, so no try can miss it (T-1739).
//! The case checks that the child is in the user namespace of the run, or
//! that this process cannot read it (the child is not dumpable). Then the
//! payload of the run walks to the host file `../marker` from each
//! descriptor and from the working directory of the child
//! (`probe::peek`): no walk may reach it. Then each exec goes on.

use std::os::unix::fs::MetadataExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use pod_enter::{RootDir, spawn_joined, spawn_namespace};
use pod_hostprobe::sys::{self as k, PollFd, SockFilter, bpf_jump, bpf_stmt};

use super::run::{Running, Tree, plan, start, tree};

/// The time limit of the wait for the exec of the child.
const LIMIT: Duration = Duration::from_secs(60);

pub fn join_not_dumpable(pid: bool) -> Result<(), String> {
    let t = tree("dump");
    let root = RootDir::open(t.image.to_str().unwrap()).map_err(|e| e.to_string())?;
    let ops = ["ns:user".to_string(), "peek:../marker".to_string()];
    let mut err = Vec::new();
    let run = start(&mut plan(&t, &ops, pid, false), |p| spawn_namespace(&root, p, &mut err))?;
    let user = run.get("ns:user")? as u64;
    let out = held_join(&t, &root, &run, user);
    let code = run.end()?;
    out.and(if code == 0 { Ok(()) } else { Err(format!("the run gave {code}")) })
}

/// One join of `run`, held at its exec while the payload of the run walks
/// from it.
fn held_join(t: &Tree, root: &RootDir, run: &Running, user: u64) -> Result<(), String> {
    let pidfd = k::pidfd_open(run.child.pid).map_err(|e| format!("pidfd_open: {e:?}"))?;
    let (tx, rx) = std::sync::mpsc::channel();
    let done = AtomicBool::new(false);
    let out = std::thread::scope(|s| {
        let joiner = s.spawn(|| {
            let held = hold_each_exec();
            let ok = matches!(held, Ok(Some(_)));
            let _ = tx.send(held);
            let joined = if ok {
                let mut err = Vec::new();
                start(&mut plan(t, &[], false, false), |p| spawn_joined(root, p, pidfd, &mut err))
                    .and_then(Running::end)
                    .map(drop)
            } else {
                Ok(())
            };
            done.store(true, Ordering::SeqCst);
            joined
        });
        let caught = match rx.recv() {
            Ok(Ok(Some(listener))) => {
                let r = serve(listener, user, run, &done);
                let _ = k::close(listener);
                r
            }
            Ok(Ok(None)) => {
                pod_testkit::host::skip_line(
                    "a join is not dumpable: a seccomp filter of the host has a listener, and the kernel refuses a second one",
                );
                Ok(())
            }
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the thread of the join ended before its filter".to_string()),
        };
        let joined = joiner.join().unwrap_or_else(|_| Err("the thread of the join panicked".to_string()));
        caught.and(joined.map_err(|e| format!("the join: {e}")))
    });
    let _ = k::close(pidfd);
    out
}

/// `SECCOMP_RET_USER_NOTIF`.
const RET_USER_NOTIF: u32 = 0x7fc0_0000;

/// Put on this thread a filter that stops each `execve` and `execveat` for
/// a user notification. The notification descriptor, or `None` where a
/// filter of the host (an Incus container) has a listener and the kernel
/// refuses a second one. The filter stays with this thread and the children
/// that it forks.
fn hold_each_exec() -> Result<Option<i64>, String> {
    let filter: [SockFilter; 7] = [
        bpf_stmt(k::BPF_LD_W_ABS, k::SECCOMP_DATA_ARCH),
        bpf_jump(k::BPF_JEQ_K, k::AUDIT_ARCH_NATIVE, 0, 3),
        bpf_stmt(k::BPF_LD_W_ABS, k::SECCOMP_DATA_NR),
        bpf_jump(k::BPF_JEQ_K, k::SYS_EXECVE as u32, 2, 0),
        bpf_jump(k::BPF_JEQ_K, k::SYS_EXECVEAT as u32, 1, 0),
        bpf_stmt(k::BPF_RET_K, k::SECCOMP_RET_ALLOW),
        bpf_stmt(k::BPF_RET_K, RET_USER_NOTIF),
    ];
    // `no_new_privs` of this thread alone: a filter of a thread with no
    // `CAP_SYS_ADMIN` needs it.
    k::set_no_new_privs().map_err(|e| format!("PR_SET_NO_NEW_PRIVS: {e:?}"))?;
    match k::seccomp_set_filter(&filter, k::SECCOMP_FILTER_FLAG_NEW_LISTENER) {
        Ok(fd) => Ok(Some(fd)),
        Err(k::EINVAL | k::EBUSY) if has_filter() => Ok(None),
        Err(e) => Err(format!("a seccomp filter with a user notification (Linux 5.5): {e:?}")),
    }
}

/// Does this process have a seccomp filter of its parent (`Seccomp_filters`
/// of `/proc/self/status` over 0)?
fn has_filter() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .filter_map(|l| l.strip_prefix("Seccomp_filters:"))
        .any(|n| n.trim().parse::<u32>().is_ok_and(|n| n > 0))
}

/// `struct seccomp_notif`: the id, the task, the flags and the
/// `struct seccomp_data` of 64 bytes.
#[repr(C)]
#[derive(Default)]
struct Notif {
    id: u64,
    pid: u32,
    _flags: u32,
    _data: [u64; 8],
}

/// `struct seccomp_notif_resp`.
#[repr(C)]
#[allow(dead_code)] // The kernel reads the fields.
struct Resp {
    id: u64,
    val: i64,
    error: i32,
    flags: u32,
}

/// `_IOWR('!', nr, size)`: powerpc and mips put the direction in three
/// bits at bit 29.
const fn iowr(nr: u64, size: usize) -> u64 {
    let (dir, shift) = if cfg!(any(target_arch = "powerpc64", target_arch = "mips64")) { (6u64, 29) } else { (3, 30) };
    (dir << shift) | ((size as u64) << 16) | (0x21 << 8) | nr
}

const NOTIF_RECV: u64 = iowr(0, size_of::<Notif>());
const NOTIF_SEND: u64 = iowr(1, size_of::<Resp>());
/// `SECCOMP_USER_NOTIF_FLAG_CONTINUE`: the kernel runs the call.
const FLAG_CONTINUE: u32 = 1;

/// Answer each notification of `listener` with a run of its call, until the
/// thread of the join is done. At the first one, check the task and ask the
/// payload of `run` to walk from it, before the answer.
fn serve(listener: i64, user: u64, run: &Running, done: &AtomicBool) -> Result<(), String> {
    let deadline = Instant::now() + LIMIT;
    let mut checked: Option<Result<(), String>> = None;
    while !done.load(Ordering::SeqCst) {
        if Instant::now() > deadline {
            return Err(format!("no exec of the child of the join in {LIMIT:?}"));
        }
        let mut fds = [PollFd { fd: listener as i32, events: k::POLLIN, revents: 0 }];
        if k::ppoll(&mut fds, 100) != Ok(1) || fds[0].revents & k::POLLIN == 0 {
            continue;
        }
        let mut n = Notif::default();
        // SAFETY: `n` is a `struct seccomp_notif` with each byte zero, as
        // the kernel needs.
        if unsafe { k::sys(k::SYS_IOCTL, [listener as u64, NOTIF_RECV, &mut n as *mut Notif as u64, 0, 0, 0]) }.is_err()
        {
            // The task left its call before the receive.
            continue;
        }
        if checked.is_none() {
            checked = Some(check(i64::from(n.pid), user, run));
        }
        let resp = Resp { id: n.id, val: 0, error: 0, flags: FLAG_CONTINUE };
        // SAFETY: the kernel reads one `struct seccomp_notif_resp`.
        let _ = unsafe { k::sys(k::SYS_IOCTL, [listener as u64, NOTIF_SEND, &resp as *const Resp as u64, 0, 0, 0]) };
    }
    checked.unwrap_or_else(|| Err("the child of the join made no exec".to_string()))
}

/// The child `pid` of the join, stopped at its exec: it is in the user
/// namespace of the run, or this process cannot read it (`EACCES`: it is
/// not dumpable, and this process holds no `CAP_SYS_PTRACE`). No walk of
/// the payload of the run from it reaches the host file.
fn check(pid: i64, user: u64, run: &Running) -> Result<(), String> {
    match std::fs::metadata(format!("/proc/{pid}/ns/user")) {
        Ok(m) if m.ino() == user => {}
        Err(e) if e.raw_os_error() == Some(k::EACCES.0) => {}
        other => return Err(format!("the child {pid} of the join is not in the run at its exec: {other:?}")),
    }
    let answer = run.ask(&pid.to_string())?;
    match answer.rsplit_once('=').and_then(|(_, r)| r.parse::<i64>().ok()) {
        Some(1) => Err("the payload of the run walked from a descriptor of the join to a host file".to_string()),
        Some(_) => Ok(()),
        None => Err(format!("the payload of the run gave no answer for {pid}: {answer:?}")),
    }
}
