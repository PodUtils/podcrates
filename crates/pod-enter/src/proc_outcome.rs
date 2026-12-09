//! The outcome of the `/proc` step of the namespace rung, for the parent.
//!
//! The child cannot allocate, so the outcome is four bytes on a pipe of its
//! own (`O_CLOEXEC`): a tag, the errno in two bytes, and a zero. The pipe
//! is apart from the readiness pipe, which carries failures only: the
//! parser of those stays as it is. The parent reads the outcome after a
//! good exec and drops it when the run fails.

use pod_hostprobe::sys::{self, Errno};

use crate::pass_clear::clear_of_passes;
use crate::{Plan, Result, errno_failure};

/// What the `/proc` step gave the payload ([`crate::Child::proc`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcOutcome {
    /// A fresh procfs of the namespace of the rung.
    Fresh,
    /// A recursive bind of the host's `/proc` (after `EPERM` or `EACCES` of
    /// the fresh mount, `ns_proc_bind`).
    Bound,
    /// No `/proc`: the errno of the refusal. The payload got one line on
    /// its standard error.
    None(Errno),
    /// The rung made no proc step: the image has no `/proc` directory.
    NotMade,
}

/// The size of the message of the outcome pipe.
pub(crate) const SIZE: usize = 4;

impl ProcOutcome {
    /// The message for the pipe. No allocation.
    pub(crate) fn encode(self) -> [u8; SIZE] {
        let (tag, e) = match self {
            ProcOutcome::NotMade => (0, 0),
            ProcOutcome::Fresh => (1, 0),
            ProcOutcome::Bound => (2, 0),
            ProcOutcome::None(e) => (3, e.0),
        };
        [tag, (e & 0xff) as u8, ((e >> 8) & 0xff) as u8, 0]
    }

    /// The outcome of a whole message. A short or unknown one gives `None`.
    pub(crate) fn decode(msg: &[u8]) -> Option<ProcOutcome> {
        let [tag, lo, hi, _] = <[u8; SIZE]>::try_from(msg).ok()?;
        match tag {
            0 => Some(ProcOutcome::NotMade),
            1 => Some(ProcOutcome::Fresh),
            2 => Some(ProcOutcome::Bound),
            3 => Some(ProcOutcome::None(Errno(i32::from(lo) | (i32::from(hi) << 8)))),
            _ => None,
        }
    }

    /// The word of the outcome for a report: `fresh`, `bound`, `none` or
    /// `not made`.
    pub fn word(self) -> &'static str {
        match self {
            ProcOutcome::Fresh => "fresh",
            ProcOutcome::Bound => "bound",
            ProcOutcome::None(_) => "none",
            ProcOutcome::NotMade => "not made",
        }
    }
}

/// The outcome pipe (`O_CLOEXEC`, so the exec closes its write end), for
/// the namespace rung (`own`) only: `(-1, -1)` for another one. No end
/// holds a number that a pass of the plan takes. On a failure it closes the
/// readiness pipe `ready` too.
pub(crate) fn pipe(plan: &Plan, own: bool, ready: (i64, i64)) -> Result<(i64, i64)> {
    if !own {
        return Ok((-1, -1));
    }
    let mut fds = [0i32; 2];
    sys::pipe2(&mut fds, sys::O_CLOEXEC).map_err(|e| {
        close(&[ready.0, ready.1]);
        errno_failure("pipe2 for the outcome of the proc step failed", e)
    })?;
    let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
    let r = clear_of_passes(plan, r).inspect_err(|_| {
        close(&[w, ready.0, ready.1]);
    })?;
    let w = clear_of_passes(plan, w).inspect_err(|_| {
        close(&[r, ready.0, ready.1]);
    })?;
    Ok((r, w))
}

/// Close each descriptor of `fds`; a number of -1 is no pipe.
pub(crate) fn close(fds: &[i64]) {
    for &fd in fds {
        let _ = sys::close(fd);
    }
}

/// In the child: write the outcome to the pipe `fd`. A bad `fd` (-1) writes
/// nothing. No allocation.
pub(crate) fn send(fd: i64, outcome: ProcOutcome) {
    if fd >= 0 {
        let _ = sys::write(fd, &outcome.encode());
    }
}

/// In the parent: read the outcome from `fd` where `ok` (the exec
/// happened), and close it. The write ends are closed, so the read ends at
/// the exec or at the end of the child. A pipe of -1 gives `None`.
pub(crate) fn receive(fd: i64, ok: bool) -> Option<ProcOutcome> {
    let mut buf = [0u8; SIZE];
    let mut got = 0usize;
    if ok && fd >= 0 {
        loop {
            match sys::read(fd, &mut buf) {
                Ok(n) => got = usize::try_from(n).unwrap_or(0).min(SIZE),
                Err(e) if e == sys::EINTR => continue,
                Err(_) => {}
            }
            break;
        }
    }
    let _ = sys::close(fd);
    ProcOutcome::decode(&buf[..got])
}

#[cfg(test)]
mod tests;
