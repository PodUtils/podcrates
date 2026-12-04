//! The parent of the fork writes the maps of the child where the child
//! cannot: the identity of a lock, the maps of the rung of a host root,
//! and the subordinate range through `newuidmap` and `newgidmap`
//! (`ns_subid`).

use std::io::Write as _;

use pod_hostprobe::sys::{self, Errno};

use super::{NS_LOCK_PROC_STEP, Served, retry};
use crate::ns_user::{NS_NESTED_GID_MAP_STEP, NS_NESTED_UID_MAP_STEP};

/// In the parent, after the fork, where it writes the maps: wait for the
/// ask of the child `pid` on `ask`, write the lines into its maps, and
/// give the answer on `answer`. An end of file on `ask` is a child that
/// stopped before it asked: nothing to write.
pub(super) fn serve(served: &Served<'_>, pid: i64, ask: i64, answer: i64) {
    let lines = served.lines;
    // A refusal names the map of the rung's user namespace, a setup step
    // of the rung, or of the nested one.
    let (uid_step, gid_step, proc_step) = match served.rung {
        true => (crate::ns_user::NS_UID_MAP_STEP, crate::ns_user::NS_GID_MAP_STEP, crate::ns_user::NS_UID_MAP_STEP),
        false => (NS_NESTED_UID_MAP_STEP, NS_NESTED_GID_MAP_STEP, NS_LOCK_PROC_STEP),
    };
    let mut b = [0u8; 1];
    let asked = loop {
        match sys::read(ask, &mut b) {
            Ok(n) => break n == 1,
            Err(e) if e == sys::EINTR => continue,
            Err(_) => break false,
        }
    };
    if !asked {
        return;
    }
    // The child is a pid of the PID namespace of this process: only a proc
    // of that namespace names it (`ns_proc_bind::host_proc`).
    let ours = sys::readlink(&sys::CBuf::new("/proc/self").expect("a literal"))
        .is_ok_and(|link| crate::proc_of_this_pid_namespace(&link, sys::getpid()));
    let write = |name: &str, bytes: &[u8]| -> std::io::Result<()> {
        if !ours {
            return Err(std::io::Error::from_raw_os_error(sys::EXDEV.0));
        }
        let mut f = std::fs::OpenOptions::new().write(true).open(format!("/proc/{pid}/{name}"))?;
        // The kernel takes a map in one write only.
        match f.write(bytes)? {
            n if n == bytes.len() => Ok(()),
            _ => Err(std::io::Error::from_raw_os_error(sys::EIO.0)),
        }
    };
    let errno = |e: std::io::Error| Errno(e.raw_os_error().unwrap_or(sys::EIO.0));
    let by_files = || match write("uid_map", lines.0) {
        Err(_) if !ours => (proc_step, sys::EXDEV),
        Err(e) => (uid_step, errno(e)),
        Ok(()) => match write("gid_map", lines.1) {
            Err(e) => (gid_step, errno(e)),
            Ok(()) => (0, Errno(0)),
        },
    };
    let (step, e) = match served.tools {
        Some(_) if !ours => (proc_step, sys::EXDEV),
        Some(tools) => crate::ns_subid::write(tools, pid, lines)
            .map_or_else(|e| (crate::ns_subid::NS_SUBID_STEP, e), |()| (0, Errno(0))),
        None => by_files(),
    };
    answer_with_no_sigpipe(answer, &[step, (e.0 & 0xff) as u8, ((e.0 >> 8) & 0xff) as u8]);
}

/// Write `bytes` to the pipe `answer` with SIGPIPE blocked in this thread:
/// a child that ended after its ask closed the read end, and the write
/// then raises SIGPIPE, which ends a caller that did not ignore it. A
/// SIGPIPE that the write raised is taken back before the mask returns.
pub(super) fn answer_with_no_sigpipe(answer: i64, bytes: &[u8]) {
    let pipe = sys::sigbit(sys::SIGPIPE);
    let mut old = 0u64;
    let blocked = sys::sigblock(pipe, &mut old).is_ok();
    let wrote = retry(|| sys::write(answer, bytes));
    if blocked && old & pipe == 0 {
        // The kernel queues a blocked SIGPIPE also where its action is to
        // ignore it; read it from a signalfd of this thread.
        if wrote == Err(sys::EPIPE)
            && let Ok(fd) = sys::signalfd(pipe)
        {
            let mut info = [0u8; 128];
            let _ = sys::read(fd, &mut info);
            let _ = sys::close(fd);
        }
        let _ = sys::sigrestore(old);
    }
}
