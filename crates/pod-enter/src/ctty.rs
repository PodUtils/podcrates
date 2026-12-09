//! The controlling terminal of the payload (`Fds::ctty`,
//! PodUtils/podvm#584).
//!
//! A terminal that the caller passes (the slave of a pty) is not the
//! controlling terminal of the payload, because the payload is in the
//! session of the caller. Then `tcgetpgrp(0)` gives `ENOTTY`, the line
//! discipline sends no SIGINT for `^C`, and the job control of a shell
//! does not work. The payload starts a new session (`setsid`) and makes
//! the terminal its controlling terminal (`TIOCSCTTY`), as docker does for
//! `-t`. The payload does it, not the init or the relay of a PID
//! namespace: it then leads its session and its process group.

use pod_hostprobe::sys::{self, Errno};

use crate::Plan;

/// `TIOCSCTTY` of `asm-generic/ioctls.h`. mips has its own number.
pub(crate) const TIOCSCTTY: u64 = if cfg!(any(target_arch = "mips", target_arch = "mips64")) { 0x5480 } else { 0x540E };

/// The terminal of the plan, and the start of each line of a refusal, made
/// before the fork: the child does not allocate.
pub(crate) struct Ctty {
    fd: i64,
    setsid: Vec<u8>,
    ioctl: Vec<u8>,
}

impl Ctty {
    /// The terminal of `plan` (`Fds::ctty`), or `None`.
    pub(crate) fn of(plan: &Plan) -> Option<Ctty> {
        let fd = plan.fds.ctty?;
        let start = format!("{}: the payload has no controlling terminal:", plan.names.product);
        Some(Ctty {
            fd,
            setsid: format!("{start} setsid() failed with errno ").into_bytes(),
            ioctl: format!("{start} ioctl({fd}, TIOCSCTTY) failed with errno ").into_bytes(),
        })
    }

    /// In the payload, after the passed descriptors and the split of a PID
    /// namespace, before the exec: a new session, then the terminal as its
    /// controlling terminal. A refusal writes one line to the standard
    /// error of the payload, and the payload runs on. Async-signal-safe.
    pub(crate) fn take(&self) {
        // `nohup` ignores SIGHUP, and a caller in the background of a shell
        // ignores SIGINT and SIGQUIT; `execve` keeps each of them. The payload
        // of a terminal needs the hangup, the interrupt and the quit of its
        // terminal. The call fails only on a bad signal number.
        for sig in [sys::SIGHUP, sys::SIGINT, sys::SIGQUIT] {
            let _ = sys::sigdfl(sig);
        }
        if let Err(e) = sys::setsid() {
            return say(&self.setsid, e);
        }
        // SAFETY: an ioctl with an integer argument; a bad descriptor or a
        // descriptor that is no terminal gives an errno.
        if let Err(e) = unsafe { sys::sys(sys::SYS_IOCTL, [self.fd as u64, TIOCSCTTY, 0, 0, 0, 0]) } {
            say(&self.ioctl, e);
        }
    }
}

/// `start`, the decimal errno and a newline, in one write to descriptor 2.
/// No allocation.
fn say(start: &[u8], e: Errno) {
    let mut line = [0u8; 256];
    let n = start.len().min(line.len() - 12);
    line[..n].copy_from_slice(&start[..n]);
    let mut digits = [0u8; 10];
    let (mut v, mut d) = (e.0.unsigned_abs(), digits.len());
    loop {
        d -= 1;
        digits[d] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    let end = n + digits.len() - d;
    line[n..end].copy_from_slice(&digits[d..]);
    line[end] = b'\n';
    let _ = sys::write(2, &line[..=end]);
}

#[cfg(test)]
mod tests;
