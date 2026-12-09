//! A `/proc` for the namespace rung in a user namespace (`ns_user`): a
//! recursive bind of the host's `/proc` on the `/proc` of the image.
//!
//! The kernel gives a fresh proc only to a holder of `CAP_SYS_ADMIN` over
//! the user namespace that owns the PID namespace. With no PID namespace
//! of the plan (`ns_pid`), the PID namespace is the host's, so in its own
//! user namespace the mount gets `EPERM`. A Linux security module
//! (AppArmor) can refuse it with `EACCES`. A bind needs only
//! `CAP_SYS_ADMIN` over the mount namespace of the rung. In a PID namespace
//! of the plan, the host's `/proc` is never bound: `ns_optional::binds_host_proc`
//! checks it in `mount_each`, and [`host_proc`] checks the link `/proc/self`
//! as a second guard.
//!
//! What the bind shows: the processes of the PID namespace of the entry,
//! as a fresh proc of the rung as root shows them. The entry binds only a
//! proc whose `/proc/self` is its own pid ([`proc_of_this_pid_namespace`]):
//! a proc of a parent PID namespace would show more processes, and the
//! entry then keeps no `/proc`. The bind keeps the options of the host's
//! proc (`hidepid`, `subset`) and its mounts under it; the kernel locks
//! those mounts in the user namespace, so the payload cannot remove a mask
//! of a container. Each file of the proc checks the credentials of the
//! payload, which hold no capability outside its user namespace. The bind
//! is in the mount namespace of the rung, after `/` became recursively
//! private: it cannot reach the host. A remount adds `nosuid`, `nodev` and
//! `noexec`, as on the fresh proc.

use pod_hostprobe::sys::{self, CBuf};

use crate::entry::ns_setup_step;
use crate::names::Names;
use crate::ns_optional::{NS_PROC_STEP, refused_line, write_errno};
use crate::proc_outcome::ProcOutcome;

/// The step byte of the bind of the host's `/proc`. It names its step but
/// never goes to the readiness pipe, as [`NS_PROC_STEP`].
pub const NS_PROC_BIND_STEP: u8 = 28;

/// The step byte of the remount of that bind, as [`NS_PROC_BIND_STEP`].
pub const NS_PROC_REMOUNT_STEP: u8 = 29;

/// What the child does where the kernel refuses the fresh proc in a user
/// namespace. Built before the fork.
pub(crate) enum Fallback {
    /// Nothing: a mount with no fallback (the bind of `/dev/pts`).
    None,
    /// The bind of the host's `/proc`, the start of the line (it ends at
    /// the errno of the fresh proc) and the ends of the lines of its
    /// refusals.
    Bind { head: Vec<u8>, source: CBuf, empty: CBuf, remount: u64, bind_refused: Vec<u8>, remount_refused: Vec<u8> },
    /// No bind: the host's `/proc` cannot serve. The start and the end of
    /// the line; the errno of the fresh proc goes between them.
    Refused { head: Vec<u8>, tail: Vec<u8> },
}

/// Is a proc whose `/proc/self` link reads `self_link` the proc of the PID
/// namespace of the process `pid`? A proc of a parent PID namespace gives
/// another number, and one of a child PID namespace gives none.
pub fn proc_of_this_pid_namespace(self_link: &str, pid: i64) -> bool {
    self_link.parse::<i64>().is_ok_and(|p| p == pid)
}

/// The flags of the remount of the bind: no set-user-ID, no device and no
/// program, and read-only where the host's proc is read-only (the kernel
/// refuses to clear a flag of a locked mount).
pub fn remount_flags(read_only: bool) -> u64 {
    let ro = if read_only { sys::MS_RDONLY } else { 0 };
    sys::MS_REMOUNT | sys::MS_BIND | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC | ro
}

/// The host's `/proc`: read-only or not, or why the entry does not bind it.
fn host_proc() -> std::result::Result<bool, &'static str> {
    let path = CBuf::new("/proc").expect("a literal");
    let fs = sys::statfs(&path).map_err(|_| "cannot be read")?;
    if fs.f_type != sys::PROC_SUPER_MAGIC {
        return Err("is not a proc");
    }
    let link = sys::readlink(&CBuf::new("/proc/self").expect("a literal")).map_err(|_| "has no /proc/self")?;
    if !proc_of_this_pid_namespace(&link, sys::getpid()) {
        return Err("is not the proc of the PID namespace of the entry");
    }
    Ok(fs.flag(sys::ST_RDONLY) == Some(true))
}

/// The start of the line of a refused fresh proc: it ends at the errno.
fn head_line(names: &Names) -> String {
    format!(
        "{}: the namespace rung runs with no /proc: {} failed with errno ",
        names.product,
        ns_setup_step(NS_PROC_STEP).unwrap_or("the proc mount"),
    )
}

/// The text between the errno of the fresh proc and the errno of the step
/// `step` after it. It names the fallback.
fn then_line(step: u8) -> String {
    format!(", then {} failed with errno ", ns_setup_step(step).unwrap_or("the bind of /proc"))
}

/// The end of the line where the host's `/proc` cannot serve: `why` is the
/// cause.
pub fn not_bound_tail(why: &str) -> String {
    format!(", and the host's /proc {why}, so the entry does not bind it\n")
}

/// The end of the line where the entry makes a PID namespace.
const PID_TAIL: &[u8] = b", and the entry does not bind the host's /proc in a PID namespace\n";

/// The fallback of the proc mount, read and built before the fork.
pub(crate) fn fallback(names: &Names) -> Fallback {
    let head = head_line(names).into_bytes();
    match host_proc() {
        Ok(read_only) => Fallback::Bind {
            head,
            source: CBuf::new("/proc").expect("a literal"),
            empty: sys::cempty(),
            remount: remount_flags(read_only),
            bind_refused: then_line(NS_PROC_BIND_STEP).into_bytes(),
            remount_refused: then_line(NS_PROC_REMOUNT_STEP).into_bytes(),
        },
        Err(why) => Fallback::Refused { head, tail: not_bound_tail(why).into_bytes() },
    }
}

/// In the child, in a PID namespace: the line that says why the entry does
/// not bind the host's `/proc`. `e` is the errno of the fresh proc. No
/// allocation.
pub(crate) fn refuse_in_pid_namespace(f: &Fallback, e: sys::Errno) -> ProcOutcome {
    if let Fallback::Bind { head, .. } | Fallback::Refused { head, .. } = f {
        let _ = sys::write(2, head);
        write_errno(e);
        let _ = sys::write(2, PID_TAIL);
    }
    ProcOutcome::None(e)
}

/// In the child, at `EPERM` or `EACCES` of the fresh proc (`e`): the
/// bind, then its remount. A refused remount removes the bind, so the
/// payload never holds a proc without the flags. It gives the outcome:
/// `Bound`, or `None` with the errno of the refused step (`e` where the
/// host's proc cannot serve). No allocation.
pub(crate) fn bind(f: &Fallback, target: &CBuf, e: sys::Errno) -> ProcOutcome {
    match f {
        Fallback::None => ProcOutcome::NotMade,
        Fallback::Refused { head, tail } => {
            let _ = sys::write(2, head);
            write_errno(e);
            let _ = sys::write(2, tail);
            ProcOutcome::None(e)
        }
        Fallback::Bind { head, source, empty, remount, bind_refused, remount_refused } => {
            if let Err(e2) = sys::mount(source, target, empty, sys::MS_BIND | sys::MS_REC) {
                then_refused(head, e, bind_refused, e2);
                return ProcOutcome::None(e2);
            }
            if let Err(e2) = sys::mount(empty, target, empty, *remount) {
                let _ = sys::umount_detach(target);
                then_refused(head, e, remount_refused, e2);
                return ProcOutcome::None(e2);
            }
            ProcOutcome::Bound
        }
    }
}

/// The line of a refused step after the fresh proc: both errnos.
fn then_refused(head: &[u8], first: sys::Errno, then: &[u8], e: sys::Errno) {
    let _ = sys::write(2, head);
    write_errno(first);
    refused_line(then, e);
}

#[cfg(test)]
mod tests;
