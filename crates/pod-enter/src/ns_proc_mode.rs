//! The choice between a PID namespace and a bound `/proc` ([`ProcMode`]).
//!
//! A host that refuses a fresh procfs in each namespace (an LSM that
//! answers `EACCES`) gives a payload a PID namespace or a `/proc`, not
//! both: the host's `/proc` is wrong in a PID namespace (`ns_proc_bind`).
//! The choice comes before the clone of the child, because the clone makes
//! the PID namespace. [`arm`] makes it for each try of the rung
//! (`ns_user::spawn_own`), and it needs two facts:
//!
//! * The payload is in a user namespace, and its kernel user id is not 0.
//!   A bound host `/proc` shows the processes of the host, so a payload of
//!   host uid 0 never gets it from this choice. Each other payload keeps
//!   its plan: its fresh proc is refused with the line of `ns_optional`.
//! * For [`ProcMode::Auto`], the kernel refuses a fresh procfs in the
//!   namespaces of the plan. A short-lived child of the entry tries that
//!   mount ([`fresh_proc_refused`]): it makes the same namespaces and
//!   mounts the proc over its own `/proc`, after `/` is private, so the
//!   host sees nothing of it. The payload's own child cannot be the probe:
//!   its clone makes the namespaces.

use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::entry::NsMount;
use crate::ns_optional::calls_for_bind;
use crate::{Plan, ProcMode};

/// What the entry does with the PID namespace in one try.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Choice {
    /// The plan as it is.
    AsPlan,
    /// No PID namespace: the child tries a fresh proc, and binds the host's
    /// at `EPERM` or `EACCES` (`ns_optional`).
    DropPid,
    /// No PID namespace and no fresh try.
    BindOnly,
}

/// The choice for `mode`. `pid`: the plan has a PID namespace; `userns`: the
/// payload is in a user namespace; `host_uid`: the kernel user id of the
/// caller (`None`: not known); `probe`: the errno of a fresh proc in the
/// namespaces of the plan, if the kernel refuses it. The probe runs only
/// where its answer decides.
pub(crate) fn choose(
    mode: ProcMode,
    pid: bool,
    userns: bool,
    host_uid: Option<u32>,
    probe: impl FnOnce() -> Option<Errno>,
) -> Choice {
    if !userns || host_uid.is_none_or(|uid| uid == 0) {
        return Choice::AsPlan;
    }
    match mode {
        ProcMode::Fresh => Choice::AsPlan,
        ProcMode::Bind => Choice::BindOnly,
        // With no PID namespace the child binds at the refusal already.
        ProcMode::Auto if !pid => Choice::AsPlan,
        ProcMode::Auto => match probe() {
            Some(e) if calls_for_bind(e, true, false) => Choice::DropPid,
            _ => Choice::AsPlan,
        },
    }
}

/// The kernel user id of the id `id` of a namespace whose `uid_map` is
/// `map`; `None` where the map holds no line for it.
pub(crate) fn host_uid(id: u32, map: &str) -> Option<u32> {
    map.lines().find_map(|line| {
        let w: Vec<u64> = line.split_whitespace().filter_map(|w| w.parse().ok()).collect();
        let [inside, outside, count] = w[..] else { return None };
        let at = u64::from(id).checked_sub(inside).filter(|at| *at < count)?;
        u32::try_from(outside + at).ok()
    })
}

/// Set `m.pid` and `m.bind_only` for the next try of the rung with the
/// mounts `m`: the call comes after the user namespace of the try is set in
/// `m.user`.
pub(crate) fn arm(plan: &Plan, m: &mut NsMount) {
    m.pid = plan.pid_namespace;
    m.bind_only = false;
    if plan.proc == ProcMode::Fresh {
        return;
    }
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    let uid = std::fs::read_to_string("/proc/self/uid_map").ok().and_then(|map| host_uid(euid, &map));
    let own_user = m.user.is_some();
    match choose(plan.proc, plan.pid_namespace, m.userns(), uid, || fresh_proc_refused(own_user)) {
        Choice::AsPlan => {}
        Choice::DropPid => m.pid = false,
        Choice::BindOnly => (m.pid, m.bind_only) = (false, true),
    }
}

/// The exit code of the probe child that did not reach the mount.
const NOT_TRIED: i32 = 255;

/// Does the kernel refuse a fresh proc in a new PID namespace, and in a new
/// user namespace where `user`? It gives the errno. `None`: the mount worked,
/// or the probe could not run (it proves nothing then).
pub(crate) fn fresh_proc_refused(user: bool) -> Option<Errno> {
    let lit = |s: &str| CBuf::new(s).expect("a literal");
    let (proc_path, fstype, empty, slash) = (lit("/proc"), lit("proc"), sys::cempty(), lit("/"));
    let flags = sys::CLONE_NEWPID | if user { sys::CLONE_NEWUSER } else { 0 };
    // The child allocates nothing: each buffer exists before the clone.
    match unsafe { sys::clone_fork(sys::SIGCHLD | flags) } {
        Ok(0) => {
            if sys::unshare(sys::CLONE_NEWNS).is_err()
                || sys::mount(&empty, &slash, &empty, sys::MS_REC | sys::MS_PRIVATE).is_err()
            {
                sys::exit_group(NOT_TRIED);
            }
            let flags = sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
            let code = match sys::mount(&fstype, &proc_path, &fstype, flags) {
                Ok(_) => 0,
                Err(e) => e.0.clamp(1, NOT_TRIED - 1),
            };
            sys::exit_group(code)
        }
        Ok(pid) => {
            let mut status = 0;
            loop {
                match sys::wait4(pid as i64, &mut status) {
                    Ok(_) => break,
                    Err(e) if e == sys::EINTR => {}
                    Err(_) => return None,
                }
            }
            let exited = status & 0x7f == 0;
            let code = (status >> 8) & 0xff;
            (exited && code != 0 && code != NOT_TRIED).then_some(Errno(code))
        }
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests;
