//! The leg of Syscall User Dispatch (PodUtils/podvm#731): the child of the
//! row arms `prctl(PR_SET_SYSCALL_USER_DISPATCH)`, then disarms. A fork
//! and an exec reset dispatch to off, so the arm of the disposable child
//! of the row reaches no other process.
//!
//! The kernel can refuse each new arm by the sysctl
//! `kernel.syscall_user_dispatch` (0); a task that armed keeps it, and a
//! disarm is always allowed. A host can change the value during a run, so
//! the row gives the errno of the arm, and the value of the sysctl beside
//! it: `sysctl 0`, `sysctl 1`, or `sysctl absent` on a kernel with no such
//! sysctl.

use crate::sys::{self, Errno};
use crate::verdict::{Outcome, items};

/// The name of the row.
pub const DISPATCH: &str = "prctl(PR_SET_SYSCALL_USER_DISPATCH)";

/// The sysctl that allows a new arm.
pub const SYSCTL: &str = "/proc/sys/kernel/syscall_user_dispatch";

const PR_SET_SYSCALL_USER_DISPATCH: u64 = 59;
const PR_SYS_DISPATCH_OFF: u64 = 0;
const PR_SYS_DISPATCH_ON: u64 = 1;
/// The selector byte that lets each call through: the armed child runs on.
const SYSCALL_DISPATCH_FILTER_ALLOW: u8 = 0;
/// The length of the exempt range from the start of the body of the row.
const EXEMPT_LEN: u64 = 4096;

/// The word of the value of the sysctl: its digits, `absent` where the
/// kernel has no such file, `unreadable` for another error of the read,
/// and `unparsed` for a text that is not one decimal number.
pub fn sysctl_word(read: Result<&str, std::io::ErrorKind>) -> String {
    match read {
        Ok(text) => {
            let t = text.trim();
            if !t.is_empty() && t.len() <= 20 && t.bytes().all(|b| b.is_ascii_digit()) {
                t.to_string()
            } else {
                "unparsed".to_string()
            }
        }
        Err(std::io::ErrorKind::NotFound) => "absent".to_string(),
        Err(_) => "unreadable".to_string(),
    }
}

/// `prctl(PR_SET_SYSCALL_USER_DISPATCH, mode, offset, len, selector)`.
fn dispatch(mode: u64, offset: u64, len: u64, selector: *const u8) -> sys::Sysres {
    // SAFETY: the kernel reads the selector byte while dispatch is on; the
    // caller keeps it alive until the disarm.
    unsafe { sys::sys(sys::SYS_PRCTL, [PR_SET_SYSCALL_USER_DISPATCH, mode, offset, len, selector as u64, 0]) }
}

/// The body of the row, in its disposable child: the value of the sysctl,
/// the arm with an exempt range that holds the code of this body and a
/// selector that lets each call through, then the disarm. `ok` where the
/// arm passed, `denied` with its errno (`EPERM`: the sysctl is 0, or a
/// policy), and `skip` with `EINVAL` where the kernel has no dispatch
/// (before Linux 5.11, or an architecture with no generic entry).
pub(super) fn p_syscall_user_dispatch() -> Outcome {
    let read = std::fs::read_to_string(SYSCTL);
    let value = sysctl_word(read.as_deref().map_err(std::io::Error::kind));
    let selector = std::hint::black_box(SYSCALL_DISPATCH_FILTER_ALLOW);
    let start = p_syscall_user_dispatch as *const () as u64;
    let armed = dispatch(PR_SYS_DISPATCH_ON, start, EXEMPT_LEN, &selector);
    let disarmed = armed.ok().map(|_| dispatch(PR_SYS_DISPATCH_OFF, 0, 0, std::ptr::null()));
    std::hint::black_box(&selector);
    outcome(armed.map(drop), disarmed.map(|d| d.map(drop)), &value)
}

/// The outcome of an arm and of its disarm, with the value of the sysctl.
pub fn outcome(armed: Result<(), Errno>, disarmed: Option<Result<(), Errno>>, sysctl: &str) -> Outcome {
    let mut pairs = vec![("sysctl", sysctl.to_string())];
    if let Some(Err(e)) = disarmed {
        pairs.push(("disarm", e.name()));
    }
    let shown: Vec<(&str, &str)> = pairs.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let reason = items(&shown);
    match armed {
        Ok(()) => Outcome::ok_with(reason),
        Err(e) if e == sys::EINVAL => Outcome::skip(
            Some(e),
            format!("{reason}; the kernel has no Syscall User Dispatch here (before Linux 5.11, or no generic entry)"),
        ),
        Err(e) => Outcome { reason, ..Outcome::denied(e) },
    }
}

#[cfg(test)]
mod tests;
