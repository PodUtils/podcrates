//! The ids of this thread: the supplementary groups, then the real, the
//! effective and the saved gid and uid. Each is one system call, so a
//! child between its fork and its exec can call it.

use super::{SYS_SETGROUPS, SYS_SETRESGID, SYS_SETRESUID, Sysres, sys};

/// `setgroups(0, NULL)`: no supplementary group. `EPERM` with no
/// `CAP_SETGID`, or where `/proc/self/setgroups` of the user namespace is
/// `deny`.
pub fn drop_groups() -> Sysres {
    unsafe { sys(SYS_SETGROUPS, [0, 0, 0, 0, 0, 0]) }
}

/// `setresgid(gid, gid, gid)`. `EINVAL` for a gid that the user namespace
/// does not map.
pub fn set_gid_all(gid: u32) -> Sysres {
    let g = u64::from(gid);
    unsafe { sys(SYS_SETRESGID, [g, g, g, 0, 0, 0]) }
}

/// `setresuid(uid, uid, uid)`. `EINVAL` for a uid that the user namespace
/// does not map. A change from uid 0 to another uid clears the permitted
/// and the effective capabilities.
pub fn set_uid_all(uid: u32) -> Sysres {
    let u = u64::from(uid);
    unsafe { sys(SYS_SETRESUID, [u, u, u, 0, 0, 0]) }
}
