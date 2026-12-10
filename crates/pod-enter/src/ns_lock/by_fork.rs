//! The maps of a nested user namespace that a fork of the child writes
//! (T-1925). The kernel takes a map of more than one id only from a
//! holder of `CAP_SETUID` and `CAP_SETGID` in the parent of the namespace,
//! and only where the writer is in that parent or in the namespace itself.
//! Where the user namespace of the rung is the identity of a host root,
//! the parent of the fork is in the initial namespace, two levels up: the
//! kernel refuses its write. A fork of the child stays in the namespace of
//! the rung with each capability there, and writes the maps of the child
//! through the child's descriptor of `/proc/self`.
//!
//! Where the child is the init of a PID namespace (`ns_pid`), the writer
//! takes pid 2, and the payload would then be pid 3: the payload of the
//! namespace is pid 2 (`$$` of a shell). So the writer sets `ns_last_pid`
//! of the namespace back before it ends ([`give_back_pid`]). A join does
//! not depend on it: it finds the payload as the child of the init that
//! started first (`ns_join::payload_of`).

use pod_hostprobe::sys;
use pod_hostprobe::userns::Maps;

use super::{Refused, ask_writer, nested_byte, retry};
use crate::caps::{DUMPABLE_AT, IDS_STEP};
use crate::ns_user::NS_NESTED_UID_MAP_STEP;

/// In the child: fork the writer, `unshare(CLONE_NEWUSER)` (a refusal is
/// the step `unshare`), ask the writer for `maps`, and wait for its end.
/// `proc_self` is a descriptor of `/proc/self` of the child: a descriptor
/// of a directory of `/proc` names one process, and the kernel opens a map
/// of the namespace that the process is in at the time of the open.
///
/// With `first`, the child changes to these ids after the fork and before
/// the unshare: the groups, the gid, the uid, then not dumpable
/// (`caps::change_ids`). A join of a caller that the namespace of the run
/// does not map (PodUtils/podvm#826) and the uid 0 of a range of host root
/// (`ns_range`) take it. The writer keeps the ids of the caller, which own
/// the files of `/proc` of the child while it is not dumpable, so the child
/// is never dumpable with new ids: a process of those ids cannot read its
/// descriptors of the caller. The writer refuses a child that shows as
/// dumpable ([`dumpable`]). A refusal is the step of the ids
/// (`caps::IDS_STEP`) with its call in the third field, and the payload
/// does not run. Async-signal-safe.
pub(super) fn enter(proc_self: i64, maps: &Maps, unshare: u8, first: Option<(u32, u32)>) -> Result<(), Refused> {
    let failed = |e| (NS_NESTED_UID_MAP_STEP, e, None);
    let mut ask = [0i32; 2];
    let mut answer = [0i32; 2];
    sys::pipe2(&mut ask, sys::O_CLOEXEC).map_err(failed)?;
    if let Err(e) = sys::pipe2(&mut answer, sys::O_CLOEXEC) {
        let _ = (sys::close(i64::from(ask[0])), sys::close(i64::from(ask[1])));
        return Err(failed(e));
    }
    let [ask_r, ask_w, answer_r, answer_w] = [ask[0], ask[1], answer[0], answer[1]].map(i64::from);
    let pid = match unsafe { sys::clone_fork(sys::SIGCHLD) } {
        Ok(0) => {
            let _ = (sys::close(ask_w), sys::close(answer_r));
            write_when_asked(proc_self, maps, first.map(|ids| ids.0), ask_r, answer_w)
        }
        Ok(pid) => pid,
        Err(e) => {
            for fd in [ask_r, ask_w, answer_r, answer_w] {
                let _ = sys::close(fd);
            }
            return Err(failed(e));
        }
    };
    let _ = (sys::close(ask_r), sys::close(answer_w));
    let changed = first.map_or(Ok(()), crate::caps::change_ids).map_err(|(step, e, at)| (step, e, Some(at)));
    let out = changed.and_then(|()| {
        sys::unshare(sys::CLONE_NEWUSER).map_err(|e| (unshare, e, None))?;
        let at = |step| (step == IDS_STEP).then_some(DUMPABLE_AT);
        ask_writer(ask_w, answer_r, NS_NESTED_UID_MAP_STEP).map_err(|(step, e)| (step, e, at(step)))
    });
    // The writer reads the end of the file where the child did not ask,
    // and ends.
    let _ = (sys::close(ask_w), sys::close(answer_r));
    let mut status = 0i32;
    let _ = retry(|| sys::wait4(pid, &mut status));
    out
}

/// In the writer: wait for the ask, write `maps` through `proc_self`, give
/// the answer, and end. An end of the file on `ask` is a child that
/// stopped before it asked: nothing to write. Where the child changed to
/// the uid `first` ([`enter`]), a child that shows as dumpable gets no
/// maps: the step of the ids.
fn write_when_asked(proc_self: i64, maps: &Maps, first: Option<u32>, ask: i64, answer: i64) -> ! {
    let mut b = [0u8; 1];
    if retry(|| sys::read(ask, &mut b)) != Ok(1) {
        sys::exit_group(0)
    }
    let checked = match first.map(|uid| dumpable(proc_self, uid)) {
        Some(Ok(true)) => Err((IDS_STEP, sys::EPERM)),
        Some(Err(e)) => Err((IDS_STEP, e)),
        _ => Ok(()),
    };
    let written = checked.and_then(|()| {
        pod_hostprobe::userns::write_maps_at(proc_self, maps).map_err(|(step, e)| (nested_byte(step), e))
    });
    let reply = match written {
        Ok(()) => [0, 0, 0],
        Err((step, e)) => [step, (e.0 & 0xff) as u8, ((e.0 >> 8) & 0xff) as u8],
    };
    give_back_pid(proc_self);
    let _ = retry(|| sys::write(answer, &reply));
    sys::exit_group(0)
}

/// Does the process of the directory `proc` of `/proc`, which changed to
/// the uid `uid`, show as dumpable to this process? The kernel gives its
/// `uid_map` the euid of a dumpable process as its owner, else the root of
/// the user namespace of its memory, which is the caller of the entry and
/// so this writer. An owner of `uid` that is not the euid of this process
/// is a dumpable child. A uid that both show alike (the overflow id) tells
/// nothing, and the change of the ids sets the flag to 0 there too.
/// Async-signal-safe.
pub(crate) fn dumpable(proc: i64, uid: u32) -> Result<bool, sys::Errno> {
    let owner = sys::owner_at(proc, b"uid_map\0")?;
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    Ok(owner == uid && owner != euid)
}

/// In the writer, where its parent is pid 1 (the init of a PID namespace):
/// set `ns_last_pid` to the pid before the pid of the writer, so that the
/// next fork of the init, after the end of the writer, gets the pid of the
/// writer again. The kernel sets the value of the PID namespace of the
/// writer, and only for a holder of `CAP_SYS_ADMIN` over its owner: the
/// writer stays in the user namespace of the rung, which owns the PID
/// namespace. The file is opened through `proc_self` (a proc of before the
/// change of root), as the `/proc/sys` of the image can be read-only. A
/// refusal changes nothing: the payload is then pid 3. Async-signal-safe.
fn give_back_pid(proc_self: i64) {
    let pid = sys::getpid();
    if sys::getppid() != 1 || pid < 2 {
        return;
    }
    const PATH: &[u8] = b"../sys/kernel/ns_last_pid\0";
    // SAFETY: a literal path with its NUL; the kernel gives a descriptor or
    // an errno.
    let flags = sys::O_WRONLY | sys::O_CLOEXEC;
    let Ok(fd) = (unsafe { sys::sys(sys::SYS_OPENAT, [proc_self as u64, PATH.as_ptr() as u64, flags, 0, 0, 0]) })
    else {
        return;
    };
    let mut buf = [0u8; 10];
    let _ = retry(|| sys::write(fd, crate::entry::decimal((pid - 1) as u32, &mut buf)));
    let _ = sys::close(fd);
}
