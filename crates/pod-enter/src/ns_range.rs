//! The mapped range of a caller that is uid 0 (PodUtils/podcrates#318).
//!
//! A caller that is uid 0 holds `CAP_SYS_ADMIN`, so the rung makes no user
//! namespace for it, and the payload would be uid 0 of the caller. A plan
//! that names a range ([`Plan::userns_range`]) gets a user namespace on
//! purpose: the parent writes `0 START COUNT` into `uid_map` and `gid_map`
//! of the child as uid 0 (`setgroups` stays `allow`), so the payload is
//! uid 0 inside and holds no id of the caller. A file of the caller shows
//! as owned by the overflow id (65534). The range must lie in the map of
//! the caller. The tools `newuidmap` and `newgidmap` are not used: uid 0
//! holds `CAP_SETUID` and `CAP_SETGID` where its namespace holds them, and
//! a write that the kernel refuses stops the payload at the step of the
//! map. The nested lock namespace (`ns_lock`) maps the identity of the
//! range again, so the mounts of the rung stay locked.
//!
//! A caller that is not uid 0 ignores the field: `ns_subid` reads its
//! range of `/etc/subuid`.

use pod_core::Class;
use pod_hostprobe::userns::Maps;

use crate::{Error, Plan, Result};

/// Does the range of `plan` apply to a caller of the effective uid `euid`?
pub(crate) fn applies(plan: &Plan, euid: u32) -> bool {
    euid == 0 && plan.userns_range.is_some()
}

/// The maps of the user namespace of a caller that is uid 0, for the ids
/// `ids` of the plan inside, or `None` where the range does not apply.
/// The ids and the range are checked before the fork.
pub(crate) fn rung_maps(plan: &Plan, ids: (u32, u32), euid: u32) -> Result<Option<Maps>> {
    let Some(range) = plan.userns_range.filter(|_| applies(plan, euid)) else { return Ok(None) };
    let refuse = |why: String| {
        Err(Error::runtime(Class::Usage, format!("the range {}:{} of the plan: {why}", range.start, range.count)))
    };
    if range.count == 0 || range.start.checked_add(range.count).is_none() {
        return refuse("it holds no id, or it goes past the last id".to_string());
    }
    // A payload of uid 0 takes the gid 0 of the lock of the mounts.
    if ids.0 >= range.count || ids.1 >= range.count || (ids.0 == 0 && ids.1 != 0) {
        return refuse(format!("the ids {}:{} of the plan are not in it", ids.0, ids.1));
    }
    let line = format!("0 {} {}\n", range.start, range.count).into_bytes();
    Ok(Some(Maps::of_lines(line.clone(), line)))
}

/// In the child, after the pivot: change to the uid 0 and the gid 0 inside.
/// The child that made the namespace keeps the ids of the caller, which the
/// range does not map: it would show as the overflow id, and the kernel
/// refuses a user namespace under it. It holds each capability of the
/// namespace, so `setresuid` is allowed. `Err` gives the step, the errno
/// and the call. Async-signal-safe.
pub(crate) fn become_root() -> std::result::Result<(), (u8, pod_hostprobe::sys::Errno, u8)> {
    use pod_hostprobe::sys::{SYS_SETGROUPS, SYS_SETRESGID, SYS_SETRESUID, sys};
    for (at, nr) in [SYS_SETGROUPS, SYS_SETRESGID, SYS_SETRESUID].into_iter().enumerate() {
        unsafe { sys(nr, [0; 6]) }.map_err(|e| (crate::caps::IDS_STEP, e, at as u8))?;
    }
    // A change of the uid clears the flag, and the files of `/proc/self`
    // then belong to root: the maps of the nested namespace need them.
    pod_hostprobe::sys::set_dumpable(true).map_err(|e| (crate::caps::IDS_STEP, e, 3))?;
    Ok(())
}

/// The refusal of the fallback of the namespace rung to chroot: the chroot
/// rung has no user namespace for the range.
pub(crate) fn refuse_fallback(plan: &Plan, cause: &str) -> Result<()> {
    match plan.userns_range {
        Some(r) => Err(Error::runtime(
            Class::Unsupported,
            format!("the range {}:{} of the plan needs the namespace rung, and {cause}", r.start, r.count),
        )),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests;
