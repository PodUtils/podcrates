//! The descriptors of the entry clear of the passed numbers. The child puts
//! each passed descriptor onto its number first: a descriptor of the entry
//! (the root file system, the memfd of the exec, the readiness pipe) on such
//! a number would be lost. `RootDir::open` takes the lowest free number,
//! which a caller can pass (PodUtils/podvm#422).
//!
//! The passed numbers are the only descriptors of the caller that the
//! payload holds: before its exec, the child closes each other number from
//! 3 up ([`Kept`]).

use pod_hostprobe::sys;

use crate::{Plan, Result, errno_failure};

/// The lowest number above each passed number.
pub(crate) fn above(plan: &Plan) -> i64 {
    plan.fds.pass.iter().map(|&(child_fd, _)| child_fd).max().unwrap_or(0) + 1
}

fn passed(plan: &Plan, fd: i64) -> bool {
    plan.fds.pass.iter().any(|&(child_fd, _)| child_fd == fd)
}

/// Copies of the descriptors of the caller that the entry moved, closed
/// when the parent ends its part of the spawn.
#[derive(Default)]
pub(crate) struct Moved(Vec<i64>);

impl Drop for Moved {
    fn drop(&mut self) {
        for &fd in &self.0 {
            let _ = sys::close(fd);
        }
    }
}

/// `fd` of the caller, or, where it holds a passed number, a close-on-exec
/// copy above each passed number. The caller keeps its own descriptor; the
/// copy closes with `moved`.
pub(crate) fn keep(plan: &Plan, fd: i64, what: &str, moved: &mut Moved) -> Result<i64> {
    if !passed(plan, fd) {
        return Ok(fd);
    }
    match sys::fcntl(fd, sys::F_DUPFD_CLOEXEC, above(plan) as u64) {
        Ok(copy) => {
            moved.0.push(copy);
            Ok(copy)
        }
        Err(e) => Err(errno_failure(
            &format!("a passed descriptor goes onto {fd}, the number of {what} ({}), and the move failed", kind(fd)),
            e,
        )),
    }
}

/// `fd` of the entry itself, or a close-on-exec copy above each passed
/// number; the original closes.
pub(crate) fn clear_of_passes(plan: &Plan, fd: i64) -> Result<i64> {
    if !passed(plan, fd) {
        return Ok(fd);
    }
    let moved = sys::fcntl(fd, sys::F_DUPFD_CLOEXEC, above(plan) as u64);
    let _ = sys::close(fd);
    moved.map_err(|e| errno_failure("moving the readiness pipe clear of the passed descriptors failed", e))
}

/// Put each passed descriptor onto its number, in the child after a join
/// (whose pidfd a pass could replace) and before the mounts.
/// Async-signal-safe.
pub(crate) fn place(plan: &Plan) {
    for &(child_fd, host_fd) in &plan.fds.pass {
        if host_fd != child_fd {
            let _ = sys::dup2(host_fd, child_fd);
            let _ = sys::close(host_fd);
        } else {
            // On its own number there is no `dup2` to clear the
            // close-on-exec flag: clear it, so the payload holds it.
            let _ = sys::fcntl(child_fd, sys::F_SETFD, 0);
        }
    }
}

/// The numbers that stay open in the child at its exec: 0, 1, 2, each
/// passed number, the terminal of the plan, and the descriptors of the
/// entry that the exec needs (the readiness pipe and the memfd, each with
/// close-on-exec). Made before the fork (T-4681, call C2510).
pub(crate) struct Kept {
    numbers: Vec<i64>,
    ceiling: i64,
}

impl Kept {
    pub(crate) fn of(plan: &Plan, entry: &[i64]) -> Kept {
        let passed = plan.fds.pass.iter().map(|&(child_fd, _)| child_fd);
        let mut numbers: Vec<i64> = passed.chain(plan.fds.ctty).chain(entry.iter().copied()).collect();
        numbers.retain(|&fd| fd >= 3);
        numbers.sort_unstable();
        numbers.dedup();
        Kept { numbers, ceiling: sys::descriptor_ceiling() }
    }

    /// The last step of the child before the exec: close each other
    /// descriptor. A descriptor of the caller with no close-on-exec flag
    /// (a socket of the host, a directory out of the root) does not
    /// reach the payload. Async-signal-safe.
    pub(crate) fn close_others(&self) {
        sys::close_except(&self.numbers, self.ceiling);
    }
}

/// The kind of the file of `fd`, for a refusal.
fn kind(fd: i64) -> &'static str {
    let empty = sys::cempty();
    match sys::fstatat(fd, &empty, sys::AT_EMPTY_PATH) {
        Ok(st) => match st.st_mode & sys::S_IFMT {
            0o040000 => "a directory",
            0o140000 => "a socket",
            0o010000 => "a pipe",
            0o100000 => "a regular file or a memfd",
            0o020000 => "a character device",
            _ => "another kind of file",
        },
        Err(_) => "a descriptor that fstat cannot read",
    }
}

#[cfg(test)]
mod tests;
