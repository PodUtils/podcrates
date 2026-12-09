//! The namespace rung of a caller with no capabilities
//! (PodUtils/podvm#406): a user namespace first, as `unshare -Ur` makes it,
//! then the steps of the rung as for root.
//!
//! The kernel gives `unshare(CLONE_NEWNS)` only to a holder of
//! `CAP_SYS_ADMIN` in its own user namespace. A caller with no capabilities
//! gets `EPERM` there, and holds each capability in a user namespace that it
//! makes. So the entry tries the rung as now, and at that `EPERM` tries it
//! again in a user namespace ([`spawn_own`]); only then does it fall back.
//!
//! In the child, first in the rung: `unshare(CLONE_NEWUSER)`, `deny` into
//! `/proc/self/setgroups`, one line in `uid_map` and in `gid_map` (the
//! effective ids of the caller to the ids of [`Plan::userns_ids`], 0 by
//! default), all of [`pod_hostprobe::userns`], the sequence of the probe
//! leg too. A host root with a qemu and no ids gets the identity of each
//! id instead, which the parent writes ([`rung_maps`]). The maps come before each mount: a directory that the overlay
//! root makes needs a mapped owner. The files of the caller show as owned
//! by the ids inside in the payload, each other owner as the overflow id
//! (65534).
//!
//! The child holds each capability in the namespace that it makes, also
//! with ids inside that are not 0, so each mount of the rung is the same.
//! Only the caller's ids are mapped, so each file that the child makes
//! (a mount point, the root of the overlay) gets the caller's ids. The
//! `execve` of a uid that is not 0 clears the permitted and the effective
//! capabilities: the payload of a user of its image holds none.
//!
//! A caller that is uid 0 of a user namespace that is not the initial one
//! (podvm's foreground run, PodUtils/podvm#452) makes the mount namespace
//! with no user namespace of the rung. Where its plan names ids, the child
//! opens a nested user namespace (`ns_lock`) after each mount: the maps
//! are `<uid> 0 1` and `<gid> 0 1` ([`nested_ids`]). A host root (the
//! initial namespace) keeps the ids of the caller (T-791), or gets the
//! range of its plan (`ns_range`). With no ids,
//! the payload of uid 0 of the rung gets a nested namespace too, with the
//! identity of the maps, which locks the mounts of the rung (`ns_lock`).

use std::io::Write;

use pod_core::Class;
use pod_hostprobe::select::Rung;
use pod_hostprobe::sys::{self, Errno};
use pod_hostprobe::userns::{Maps, Step};

use crate::entry::{NsEntry, NsMount, ns_setup_step};
use crate::launch::spawn_with;
use crate::{Child, Error, Plan, Result, RootDir};

/// The step bytes of the user namespace, one for each call.
pub const NS_USER_STEP: u8 = 23;
pub const NS_SETGROUPS_STEP: u8 = 24;
pub const NS_UID_MAP_STEP: u8 = 25;
pub const NS_GID_MAP_STEP: u8 = 26;

/// The byte of a step of [`pod_hostprobe::userns::enter`].
pub(crate) fn step_byte(step: Step) -> u8 {
    match step {
        Step::Unshare => NS_USER_STEP,
        Step::Setgroups => NS_SETGROUPS_STEP,
        Step::UidMap => NS_UID_MAP_STEP,
        Step::GidMap => NS_GID_MAP_STEP,
    }
}

/// The name of a step byte of the user namespace, for
/// [`crate::ns_setup_step`].
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    let step = match byte {
        NS_USER_STEP => Step::Unshare,
        NS_SETGROUPS_STEP => Step::Setgroups,
        NS_UID_MAP_STEP => Step::UidMap,
        NS_GID_MAP_STEP => Step::GidMap,
        _ => return None,
    };
    Some(step.name())
}

/// In the child, before each other step of the rung. Async-signal-safe:
/// `maps` was built before the fork.
pub(crate) fn enter(maps: &Maps) -> std::result::Result<(), (u8, Errno)> {
    pod_hostprobe::userns::enter(maps).map_err(|(step, e)| (step_byte(step), e))
}

/// [`enter`], or the maps alone where the clone of the child made the user
/// namespace (`cloned`, with a PID namespace: `ns_pid`). The parent writes
/// maps that need privilege (the identity of a host root): the child asks
/// it through `pipes` ([`crate::ns_lock::Pipes::ask`]).
pub(crate) fn enter_with(
    maps: &Maps,
    cloned: bool,
    pipes: &crate::ns_lock::Pipes,
) -> std::result::Result<(), (u8, Errno)> {
    if maps.needs_privilege() {
        if !cloned {
            sys::unshare(sys::CLONE_NEWUSER).map_err(|e| (NS_USER_STEP, e))?;
        }
        return pipes.ask(NS_UID_MAP_STEP);
    }
    if !cloned {
        return enter(maps);
    }
    pod_hostprobe::userns::write_maps(maps).map_err(|(step, e)| (step_byte(step), e))
}

/// The maps of the user namespace that the rung makes for a caller with a
/// qemu: the identity for a host root with no ids of the plan, so each
/// owner of the image keeps its id (T-1925); else the effective ids of the
/// caller to the ids of the plan. A root in a user namespace that is not
/// the initial one cannot map each id: it gets the second form. The
/// registration then goes to an instance of `binfmt_misc` that ends with
/// the run, not to the instance of the caller.
pub(crate) fn rung_maps(plan: &Plan, ids: (u32, u32), euid: u32, caller_userns: bool) -> Maps {
    if euid == 0 && plan.userns_ids.is_none() && !caller_userns {
        Maps::identity()
    } else {
        Maps::of_caller_inside(ids)
    }
}

/// Does this refusal of the rung call for the form with a user namespace?
/// Only `EPERM` of `unshare(CLONE_NEWNS)` or of `clone(CLONE_NEWPID)`: the
/// answer of the kernel to a caller with no `CAP_SYS_ADMIN` in its own user
/// namespace. Each other refusal has another cause, which a user namespace
/// does not remove.
pub fn calls_for_user_namespace(step: &str, errno: Errno) -> bool {
    let pid = ns_setup_step(crate::ns_pid::NS_PID_STEP);
    (Some(step) == ns_setup_step(7) || Some(step) == pid) && errno == sys::EPERM
}

/// The refusal of the rung in its two forms, for a fallback line: the
/// first refusal, then the one in a user namespace.
pub fn both_refused(first: &str, errno: Errno, step: &str, again: Errno) -> String {
    format!(
        "{first} ({} ({})), and in a user namespace at {step} ({} ({}))",
        errno.name(),
        errno.0,
        again.name(),
        again.0
    )
}

/// The outcome of [`spawn_own`]: the child, or the refusal of the last
/// form that the entry tried, and the first refusal where the entry tried
/// the form with a user namespace after it.
pub(crate) struct Own {
    pub(crate) result: Result<Child>,
    pub(crate) first: Option<(&'static str, Errno)>,
}

/// The ids inside the user namespace of `plan`: 0 where it names none.
/// `u32::MAX` is `(uid_t)-1`, and the kernel refuses a map of it: the
/// refusal comes before the fork, not as a fallback to chroot.
pub(crate) fn userns_ids(plan: &Plan) -> Result<(u32, u32)> {
    let ids = plan.userns_ids.unwrap_or((0, 0));
    if ids.0 == u32::MAX || ids.1 == u32::MAX {
        return Err(Error::runtime(
            Class::Usage,
            format!("the ids {}:{} inside the user namespace: the kernel maps no id {}", ids.0, ids.1, u32::MAX),
        ));
    }
    Ok(ids)
}

/// The step bytes of the nested user namespace, one for each call. A
/// refusal stops the payload and names its call: these are not setup steps
/// of the rung, so the entry does not fall back to chroot and run as 0.
pub const NS_NESTED_USER_STEP: u8 = 37;
pub const NS_NESTED_SETGROUPS_STEP: u8 = 38;
pub const NS_NESTED_UID_MAP_STEP: u8 = 39;
pub const NS_NESTED_GID_MAP_STEP: u8 = 40;

/// The ids of a nested user namespace for the ids `ids` of a plan, a
/// caller of the effective uid `euid` and the read of its `uid_map`: the
/// ids where the caller is uid 0 of a namespace that is not the initial
/// one, `None` where no nested namespace is necessary. A map that cannot
/// be read is refused: the payload does not run as 0 by a guess.
pub(crate) fn nested_ids(
    ids: Option<(u32, u32)>,
    euid: u32,
    uid_map: impl FnOnce() -> std::io::Result<String>,
) -> Result<Option<(u32, u32)>> {
    let Some(ids) = ids.filter(|_| euid == 0) else { return Ok(None) };
    match uid_map() {
        Ok(map) if pod_hostprobe::userns::is_initial_map(&map) => Ok(None),
        Ok(_) => Ok(Some(ids)),
        Err(e) => Err(Error::runtime(
            Class::Unavailable,
            format!(
                "the ids {}:{} of the plan: /proc/self/uid_map cannot be read ({e}), so the entry cannot tell \
                 whether uid 0 is the root of the host or of a user namespace",
                ids.0, ids.1
            ),
        )),
    }
}

/// Does the user namespace of this process map the ids `ids` of a plan,
/// so that the child changes to them with `setgroups`, `setresgid` and
/// `setresuid` before the exec, with no nested namespace
/// (PodUtils/podvm#754)? `read` gives a file of `/proc/self`. Only a uid
/// that is not 0 (uid 0 keeps the nested namespace, which locks the mounts
/// of the rung), each id in a line of its map, and `setgroups` `allow`
/// (with `deny` the payload would keep the groups of the caller). A file
/// that cannot be read keeps the nested namespace.
pub(crate) fn maps_ids(ids: (u32, u32), read: &dyn Fn(&str) -> std::io::Result<String>) -> bool {
    let (Ok(uid_map), Ok(gid_map), Ok(setgroups)) = (read("uid_map"), read("gid_map"), read("setgroups")) else {
        return false;
    };
    holds_ids(ids, &uid_map, &gid_map, &setgroups)
}

/// [`maps_ids`] on the texts of the three files.
pub(crate) fn holds_ids(ids: (u32, u32), uid_map: &str, gid_map: &str, setgroups: &str) -> bool {
    let holds = |map: &str, id: u32| {
        crate::ns_lock::map_lines(map).is_some_and(|lines| {
            lines.iter().any(|&(inside, _, count)| id >= inside && u64::from(id) < u64::from(inside) + u64::from(count))
        })
    };
    ids.0 != 0 && setgroups.trim() == "allow" && holds(uid_map, ids.0) && holds(gid_map, ids.1)
}

/// Enter the namespace rung with the mounts of `mount`, and, at `EPERM` of
/// `unshare(CLONE_NEWNS)`, again in a user namespace of its own. `banner`
/// is the banner of the first try; the second try writes none.
pub(crate) fn spawn_own(root: &RootDir, plan: &Plan, mount: &mut NsMount, banner: bool, err: &mut dyn Write) -> Own {
    let ids = match userns_ids(plan) {
        Ok(ids) => ids,
        Err(e) => return Own { result: Err(e), first: None },
    };
    // A qemu of the plan registers in a user namespace that is not the
    // initial one: a caller in the initial one gets the rung's at once.
    mount.binfmt = match crate::ns_binfmt::prepare(plan, &root.path) {
        Ok(p) => p,
        Err(e) => return Own { result: Err(e), first: None },
    };
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    // A caller that is uid 0 gets the range of its plan: a user namespace
    // although it holds `CAP_SYS_ADMIN` (`ns_range`).
    match crate::ns_range::rung_maps(plan, ids, euid) {
        Ok(Some(maps)) => {
            mount.user = Some(maps);
            mount.ranged = true;
            mount.devices = Some(crate::ns_dev_bind::devices(root, &plan.names, plan.read_only_root));
        }
        Ok(None) => {}
        Err(e) => return Own { result: Err(e), first: None },
    }
    if mount.binfmt.is_some() && mount.user.is_none() {
        mount.user = Some(rung_maps(plan, ids, euid, crate::ns_overlay::caller_in_user_namespace()));
        mount.devices = Some(crate::ns_dev_bind::devices(root, &plan.names, plan.read_only_root));
    }
    let word = Rung::Namespace.word();
    // A caller in a user namespace makes the mount namespace in it: that
    // namespace owns it, so the image holds no device node either
    // (PodUtils/podvm#689).
    mount.caller_userns = crate::ns_overlay::caller_in_user_namespace();
    if mount.caller_userns {
        mount.devices = Some(crate::ns_dev_bind::devices(root, &plan.names, plan.read_only_root));
    }
    crate::ns_proc_mode::arm(plan, mount);
    match spawn_with(root, plan, word, None, None, None, Some(NsEntry::Own(mount)), banner, err) {
        Err(Error::NsSetup { step, errno }) if calls_for_user_namespace(step, errno) => {
            if mount.devices.is_none() {
                mount.devices = Some(crate::ns_dev_bind::devices(root, &plan.names, plan.read_only_root));
            }
            // The subordinate range of the caller where it has one
            // (`ns_subid`), else, or where its tools fail, one id.
            let id = |nr| unsafe { sys::syscall6(nr, 0, 0, 0, 0, 0, 0) } as u32;
            let ranged = crate::ns_subid::rung_maps(ids, (id(sys::SYS_GETEUID), id(sys::SYS_GETEGID)));
            let subid = ns_setup_step(crate::ns_subid::NS_SUBID_STEP);
            let tried = ranged.and_then(|maps| {
                mount.user = Some(maps);
                crate::ns_proc_mode::arm(plan, mount);
                match spawn_with(root, plan, word, None, None, None, Some(NsEntry::Own(mount)), false, err) {
                    Err(Error::NsSetup { step: s, errno: e }) if Some(s) == subid => {
                        Err(format!("{s} failed ({} ({}))", e.name(), e.0))
                    }
                    result => Ok(result),
                }
            });
            let result = tried.unwrap_or_else(|why| {
                let _ = writeln!(err, "{}", crate::ns_subid::one_id_line(plan.names.product, &why));
                mount.user = Some(Maps::of_caller_inside(ids));
                crate::ns_proc_mode::arm(plan, mount);
                spawn_with(root, plan, word, None, None, None, Some(NsEntry::Own(mount)), false, err)
            });
            Own { result, first: Some((step, errno)) }
        }
        result => Own { result, first: None },
    }
}

#[cfg(test)]
pub(crate) mod tests;
