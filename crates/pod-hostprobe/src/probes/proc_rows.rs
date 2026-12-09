//! The rows of `/proc` in a new user namespace: a fresh proc with and with
//! no PID namespace, and the bind of the host's `/proc`. They run the
//! mounts of the namespace rung of `pod-enter` (`ns_optional`,
//! `ns_proc_bind`) with the same flags and the same order, on a directory
//! of a tmpfs in a private mount namespace: no mount reaches the host.

use super::*;

/// The flags of the fresh proc and of the remount of the bind.
const PROC_FLAGS: u64 = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
/// The directory of the tmpfs where each row mounts.
const SCRATCH: &str = "/tmp";
const TARGET: &str = "/tmp/proc";

/// What the row mounts.
#[derive(Clone, Copy)]
enum Mount {
    /// A fresh proc; `pid` makes a PID namespace first.
    Fresh { pid: bool },
    /// The host's `/proc`, bound, then remounted.
    Bind,
}

pub(super) fn p_proc_user_pid() -> Outcome {
    run(Mount::Fresh { pid: true })
}

pub(super) fn p_proc_user_ns() -> Outcome {
    run(Mount::Fresh { pid: false })
}

pub(super) fn p_proc_bind() -> Outcome {
    run(Mount::Bind)
}

/// A skip: the namespaces or the mount point were not made, so the mount
/// was not measured.
fn unmade(call: &str, e: Errno) -> Outcome {
    Outcome::skip(Some(e), format!("{call} failed with {} ({}); the mount was not tried", e.name(), e.0))
}

/// A refusal of the mount, with the call in the reason.
fn refused(call: &str, e: Errno) -> Outcome {
    Outcome { reason: format!("{call} failed with {} ({})", e.name(), e.0), ..Outcome::denied(e) }
}

/// The user namespace and its maps, the mount namespace, `/` private, a
/// tmpfs and a directory on it. The child and its namespaces end with the
/// probe, so nothing is unmounted.
fn prepare() -> Result<(), Outcome> {
    one_thread()?;
    if let Err((step, e)) = crate::userns::enter(&crate::userns::Maps::of_caller()) {
        return Err(unmade(step.name(), e));
    }
    sys::unshare(sys::CLONE_NEWNS).map_err(|e| unmade("unshare(CLONE_NEWNS) in the user namespace", e))?;
    let (none, slash, tmp, tmpfs) = (sys::cempty(), c("/"), c(SCRATCH), c("tmpfs"));
    sys::mount(&none, &slash, &none, sys::MS_REC | sys::MS_PRIVATE)
        .map_err(|e| unmade("remounting / recursively private", e))?;
    sys::mount(&tmpfs, &tmp, &tmpfs, 0).map_err(|e| unmade("mounting tmpfs on /tmp", e))?;
    sys::mkdir(&c(TARGET), 0o755).map_err(|e| unmade("mkdir /tmp/proc", e))?;
    Ok(())
}

fn run(what: Mount) -> Outcome {
    if let Err(skip) = prepare() {
        return skip;
    }
    match what {
        Mount::Fresh { pid: false } => fresh(),
        Mount::Fresh { pid: true } => in_pid_namespace(),
        Mount::Bind => bind(),
    }
}

/// The fresh proc, the mount of `ns_optional`.
fn fresh() -> Outcome {
    let (proc, target) = (c("proc"), c(TARGET));
    match sys::mount(&proc, &target, &proc, PROC_FLAGS) {
        Ok(_) => Outcome::ok(),
        Err(e) => refused("mounting proc", e),
    }
}

/// The bind of the host's `/proc` and its remount, the steps of
/// `ns_proc_bind`. The remount is read-only where the host's proc is.
fn bind() -> Outcome {
    let (source, target, none) = (c("/proc"), c(TARGET), sys::cempty());
    let read_only = sys::statfs(&source).is_ok_and(|fs| fs.flag(sys::ST_RDONLY) == Some(true));
    if let Err(e) = sys::mount(&source, &target, &none, sys::MS_BIND | sys::MS_REC) {
        return refused("binding /proc", e);
    }
    let flags = sys::MS_REMOUNT | sys::MS_BIND | PROC_FLAGS | if read_only { sys::MS_RDONLY } else { 0 };
    match sys::mount(&none, &target, &none, flags) {
        Ok(_) => Outcome::ok(),
        Err(e) => refused("remounting the bind of /proc", e),
    }
}

/// A child that is the init of a new PID namespace mounts the proc: the
/// namespace belongs to the user namespace of the row. It exits with the
/// errno of the mount, or 0.
fn in_pid_namespace() -> Outcome {
    match unsafe { sys::clone_fork(sys::CLONE_NEWPID | sys::SIGCHLD) } {
        Ok(0) => {
            let (proc, target) = (c("proc"), c(TARGET));
            let code = sys::mount(&proc, &target, &proc, PROC_FLAGS).err().map_or(0, |e| e.0);
            sys::exit_group(code)
        }
        Ok(pid) => {
            let mut status = 0;
            match sys::wait4(pid, &mut status) {
                Ok(_) => from_status(status),
                Err(e) => unmade("wait4 for the child of the PID namespace", e),
            }
        }
        Err(e) => unmade("clone(CLONE_NEWPID) in the user namespace", e),
    }
}

/// The row from the wait status of the child of [`in_pid_namespace`]: exit
/// 0 is `ok`, another exit code is the errno of the mount, and an end by a
/// signal is a skip.
pub(super) fn from_status(status: i32) -> Outcome {
    let (signal, code) = (status & 0x7f, (status >> 8) & 0xff);
    if signal != 0 {
        return Outcome::skip(None, format!("the child of the PID namespace ended with signal {signal}"));
    }
    match code {
        0 => Outcome::ok(),
        n => refused("mounting proc in the PID namespace", Errno(n)),
    }
}
