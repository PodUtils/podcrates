//! The foreground process group of the terminal of a payload.
//!
//! The payload of a plan with `Fds::ctty` leads its own session
//! (`ctty`). A terminal signal that the waiter or the relay gets is not for
//! the payload alone: a shell with job control puts each job in a group of
//! its own and makes that group the foreground group of the terminal, and
//! only that group gets `^C`. `TIOCGPGRP` on the slave gives `ENOTTY` to a
//! process of another session, so the group comes from the field `tpgid` of
//! `/proc/PID/stat` (the foreground group of the controlling terminal of
//! the process, in the PID namespace of the reader).

use pod_hostprobe::sys;

/// The decimal digits of `v` at the end of `out` from `at`: the new `at`.
fn put_decimal(out: &mut [u8], mut at: usize, v: u64) -> usize {
    let mut digits = [0u8; 20];
    let (mut d, mut v) = (digits.len(), v);
    loop {
        d -= 1;
        digits[d] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for &b in &digits[d..] {
        out[at] = b;
        at += 1;
    }
    at
}

/// `tpgid` of the text of a `stat` file, or `None`. The name of the
/// command (field 2) can hold a space and a parenthesis: the fields start
/// after the last parenthesis.
pub(crate) fn tpgid_of(stat: &[u8]) -> Option<i64> {
    let after = &stat[stat.iter().rposition(|&b| b == b')')? + 1..];
    // The state, the parent, the group, the session, the terminal, then
    // the foreground group.
    let field = after.split(|&b| b == b' ' || b == b'\n').filter(|f| !f.is_empty()).nth(5)?;
    let (neg, digits) = match field.split_first() {
        Some((b'-', rest)) => (true, rest),
        _ => (false, field),
    };
    if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let v = digits.iter().try_fold(0i64, |a, &d| a.checked_mul(10)?.checked_add(i64::from(d - b'0')))?;
    Some(if neg { -v } else { v })
}

/// The foreground group of the terminal of the process `pid`, or `None`
/// where the process has no controlling terminal or `/proc` has no answer.
/// Async-signal-safe: a stack buffer and raw system calls.
pub(crate) fn foreground_of(pid: i64) -> Option<i64> {
    let mut path = [0u8; 40];
    path[..6].copy_from_slice(b"/proc/");
    let at = put_decimal(&mut path, 6, u64::try_from(pid).ok()?);
    path[at..at + 6].copy_from_slice(b"/stat\0");
    // SAFETY: `path` is a NUL-terminated string that lives over the call.
    let fd =
        unsafe { sys::sys(sys::SYS_OPENAT, [sys::AT_FDCWD, path.as_ptr() as u64, sys::O_CLOEXEC, 0, 0, 0]) }.ok()?;
    let mut buf = [0u8; 512];
    let got = sys::read(fd, &mut buf);
    let _ = sys::close(fd);
    let pgrp = tpgid_of(&buf[..got.ok()? as usize])?;
    (pgrp > 0).then_some(pgrp)
}

/// Give the signal `signo` to the foreground group of the terminal of
/// `payload`. `false` where the group is not known, is the group of this
/// process, or the kill failed: the caller then gives the signal to the
/// payload alone. Async-signal-safe.
pub(crate) fn to_foreground(payload: i64, signo: i64) -> bool {
    match foreground_of(payload) {
        // The group of this process: the payload has no terminal of its
        // own (its `TIOCSCTTY` failed), and a kill would hit the sender.
        Some(group) if group != sys::getpgrp() => sys::kill(-group, signo).is_ok(),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
