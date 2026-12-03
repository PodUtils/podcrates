//! The maps of a nested user namespace that a fork of the child writes
//! (T-1925). The kernel takes a map of more than one id only from a
//! holder of `CAP_SETUID` and `CAP_SETGID` in the parent of the namespace,
//! and only where the writer is in that parent or in the namespace itself.
//! Where the user namespace of the rung is the identity of a host root,
//! the parent of the fork is in the initial namespace, two levels up: the
//! kernel refuses its write. A fork of the child stays in the namespace of
//! the rung with each capability there, and writes the maps of the child
//! through the child's descriptor of `/proc/self`.

use pod_hostprobe::sys::{self, Errno};
use pod_hostprobe::userns::Maps;

use super::{ask_writer, nested_byte, retry};
use crate::ns_user::NS_NESTED_UID_MAP_STEP;

/// In the child: fork the writer, `unshare(CLONE_NEWUSER)` (a refusal is
/// the step `unshare`), ask the writer for `maps`, and wait for its end.
/// `proc_self` is a descriptor of `/proc/self` of the child: a descriptor
/// of a directory of `/proc` names one process, and the kernel opens a map
/// of the namespace that the process is in at the time of the open.
/// Async-signal-safe.
pub(super) fn enter(proc_self: i64, maps: &Maps, unshare: u8) -> Result<(), (u8, Errno)> {
    let failed = |e| (NS_NESTED_UID_MAP_STEP, e);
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
            write_when_asked(proc_self, maps, ask_r, answer_w)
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
    let out = match sys::unshare(sys::CLONE_NEWUSER) {
        Ok(_) => ask_writer(ask_w, answer_r, NS_NESTED_UID_MAP_STEP),
        Err(e) => Err((unshare, e)),
    };
    // The writer reads the end of the file where the child did not ask,
    // and ends.
    let _ = (sys::close(ask_w), sys::close(answer_r));
    let mut status = 0i32;
    let _ = retry(|| sys::wait4(pid, &mut status));
    out
}

/// In the writer: wait for the ask, write `maps` through `proc_self`, give
/// the answer, and end. An end of the file on `ask` is a child that
/// stopped before it asked: nothing to write.
fn write_when_asked(proc_self: i64, maps: &Maps, ask: i64, answer: i64) -> ! {
    let mut b = [0u8; 1];
    if retry(|| sys::read(ask, &mut b)) != Ok(1) {
        sys::exit_group(0)
    }
    let reply = match pod_hostprobe::userns::write_maps_at(proc_self, maps) {
        Ok(()) => [0, 0, 0],
        Err((step, e)) => [nested_byte(step), (e.0 & 0xff) as u8, ((e.0 >> 8) & 0xff) as u8],
    };
    let _ = retry(|| sys::write(answer, &reply));
    sys::exit_group(0)
}
