//! The capability sets of a payload ([`Plan::caps`], PodUtils/podvm#751):
//! a set of capabilities by number, the names of the kernel, and the apply
//! in the child after the root change, next to `no_new_privs` and the
//! change of the ids of the plan where no nested namespace maps them
//! (PodUtils/podvm#754).
//!
//! The child drops each capability out of the set from the bounding set
//! (`PR_CAPBSET_DROP`), sets the permitted and the effective sets to the
//! set (and the permitted set of now), empties the inheritable set, as
//! docker does, and clears the ambient set ([`pod_confine::keep_caps`]).
//! An `execve` as uid 0 then gives the bounding set, which is the set; an
//! `execve` as another uid gives no capability. A refused call stops the
//! payload with the call and its errno: the payload never runs with more
//! than the plan gives.

use pod_confine::{Call, Refusal};
use pod_hostprobe::sys::{self, Errno};

use crate::{Error, Plan};

/// A set of capabilities: bit `n` is capability `n` of the kernel
/// (`CAP_CHOWN` is 0). A bit past the last capability of the kernel gives
/// nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct CapSet(u64);

impl CapSet {
    /// No capability: docker's `--cap-drop ALL`.
    pub const EMPTY: CapSet = CapSet(0);

    /// docker's default set ([`pod_confine::DOCKER_CAPS`]).
    pub const DOCKER: CapSet = CapSet(pod_confine::DOCKER_CAPS);

    /// Each capability that [`NAMES`] names: docker's `--cap-add ALL`.
    pub const ALL: CapSet = CapSet((1 << NAMES.len()) - 1);

    /// The set of the mask `bits`.
    pub const fn from_bits(bits: u64) -> CapSet {
        CapSet(bits)
    }

    /// The mask of the set.
    pub const fn bits(self) -> u64 {
        self.0
    }

    /// The set with the capability `cap` too. A number past 63 adds
    /// nothing.
    pub const fn with(self, cap: u32) -> CapSet {
        CapSet(self.0 | bit(cap))
    }

    /// The set with no capability `cap`.
    pub const fn without(self, cap: u32) -> CapSet {
        CapSet(self.0 & !bit(cap))
    }

    /// Does the set hold the capability `cap`?
    pub const fn contains(self, cap: u32) -> bool {
        self.0 & bit(cap) != 0
    }
}

const fn bit(cap: u32) -> u64 {
    if cap < 64 { 1 << cap } else { 0 }
}

/// The names of the capabilities of Linux, by number, with no `CAP_`
/// prefix, as docker's `--cap-add` and `--cap-drop` take them.
pub const NAMES: [&str; 41] = [
    "CHOWN",
    "DAC_OVERRIDE",
    "DAC_READ_SEARCH",
    "FOWNER",
    "FSETID",
    "KILL",
    "SETGID",
    "SETUID",
    "SETPCAP",
    "LINUX_IMMUTABLE",
    "NET_BIND_SERVICE",
    "NET_BROADCAST",
    "NET_ADMIN",
    "NET_RAW",
    "IPC_LOCK",
    "IPC_OWNER",
    "SYS_MODULE",
    "SYS_RAWIO",
    "SYS_CHROOT",
    "SYS_PTRACE",
    "SYS_PACCT",
    "SYS_ADMIN",
    "SYS_BOOT",
    "SYS_NICE",
    "SYS_RESOURCE",
    "SYS_TIME",
    "SYS_TTY_CONFIG",
    "MKNOD",
    "LEASE",
    "AUDIT_WRITE",
    "AUDIT_CONTROL",
    "SETFCAP",
    "MAC_OVERRIDE",
    "MAC_ADMIN",
    "SYSLOG",
    "WAKE_ALARM",
    "BLOCK_SUSPEND",
    "AUDIT_READ",
    "PERFMON",
    "BPF",
    "CHECKPOINT_RESTORE",
];

/// The number of the capability `name`: `CHOWN`, `CAP_CHOWN` or
/// `cap_chown`, as docker reads it. `None` for a name that Linux does not
/// have.
pub fn number(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let bare = upper.strip_prefix("CAP_").unwrap_or(&upper);
    NAMES.iter().position(|n| *n == bare).map(|i| i as u32)
}

/// The step byte of a refused drop from the bounding set; the capability
/// follows it.
pub(crate) const CAPS_BOUNDING_STEP: u8 = 76;
/// The step byte of a refused `capget`, `capset` or clear of the ambient
/// set; the code of the call ([`Call::code`]) follows it.
pub(crate) const CAPS_STEP: u8 = 77;
/// The step byte of a refused change of the ids of the payload; the call
/// follows it ([`ID_CALLS`]).
pub(crate) const IDS_STEP: u8 = 78;
/// The calls of the change of the ids, by the byte after [`IDS_STEP`].
const ID_CALLS: [&str; 5] = [
    "setgroups(0, NULL)",
    "setresgid",
    "setresuid",
    "prctl(PR_SET_DUMPABLE)",
    "the check of the writer of the nested maps that the child is not dumpable",
];
/// The byte after [`IDS_STEP`] of a child that shows as dumpable to the
/// writer of its nested maps (`ns_lock::by_fork`).
pub(crate) const DUMPABLE_AT: u8 = 4;
/// The step byte of a refused `no_new_privs`.
const NO_NEW_PRIVS_STEP: u8 = 13;

/// In the child, after the root change and the `chdir`, before the
/// confinement and the exec: `no_new_privs`, the drop from the bounding
/// set of [`Plan::caps`], the ids `ids` (`setgroups`, `setresgid`,
/// `setresuid`) where the user namespace of the child maps the ids of the
/// plan (`ns_lock::Nested::drop`), then the other sets of [`Plan::caps`].
/// The bounding set goes first, as its drop needs `CAP_SETPCAP`, which a
/// change to a uid that is not 0 clears. A thread with no `CAP_SETPCAP`
/// keeps a bounding set that it cannot drop only where `no_new_privs`
/// comes before the exec (the plan's own, or the one of its confinement);
/// else that is a refusal. `Err` gives the step, the errno and the byte
/// after the step. Async-signal-safe.
pub(crate) fn apply(plan: &Plan, ids: Option<(u32, u32)>) -> Result<(), (u8, Errno, u8)> {
    if plan.no_new_privs {
        sys::set_no_new_privs().map_err(|e| (NO_NEW_PRIVS_STEP, e, 0))?;
    }
    let strict = !plan.no_new_privs && plan.confine.is_none();
    if let Some(set) = plan.caps {
        pod_confine::drop_bounding(set.bits(), strict).map_err(step_of)?;
    }
    if let Some(ids) = ids {
        change_ids(ids)?;
    }
    let Some(set) = plan.caps else { return Ok(()) };
    pod_confine::keep_caps(set.bits(), strict).map_err(step_of)
}

/// Change to the ids `(uid, gid)`: no groups, then the gid, then the uid,
/// then not dumpable. A change of the effective ids sets the flag to
/// `fs.suid_dumpable`, and 1 there lets a process of the namespace trace a
/// join, which holds descriptors of the caller until its `execve`. The
/// `execve` sets the flag again. `Err` gives the step, the errno and the
/// call. Async-signal-safe.
pub(crate) fn change_ids((uid, gid): (u32, u32)) -> Result<(), (u8, Errno, u8)> {
    sys::drop_groups().map_err(|e| (IDS_STEP, e, 0))?;
    sys::set_gid_all(gid).map_err(|e| (IDS_STEP, e, 1))?;
    sys::set_uid_all(uid).map_err(|e| (IDS_STEP, e, 2))?;
    sys::set_dumpable(false).map_err(|e| (IDS_STEP, e, 3))?;
    Ok(())
}

fn step_of(r: Refusal) -> (u8, Errno, u8) {
    match r.call {
        Call::CapBoundingDrop => (CAPS_BOUNDING_STEP, r.errno, r.index as u8),
        call => (CAPS_STEP, r.errno, call.code()),
    }
}

/// The error of a step of [`apply`] that the child reported, or `None`
/// for another step.
pub(crate) fn failure(plan: &Plan, step: u8, errno: Errno, at: u8) -> Option<Error> {
    let what = match step {
        CAPS_BOUNDING_STEP => {
            let name = NAMES.get(usize::from(at)).map_or_else(|| format!("{at}"), |n| format!("CAP_{n}"));
            format!("the capability sets of the plan: prctl(PR_CAPBSET_DROP) of {name}")
        }
        CAPS_STEP => {
            let call = Call::from_code(at).map_or_else(|| format!("the call {at}"), |c| c.name().to_string());
            format!("the capability sets of the plan: {call}")
        }
        IDS_STEP => {
            let call = ID_CALLS.get(usize::from(at)).copied().unwrap_or("the change of the ids");
            match (plan.userns_ids, plan.userns_range) {
                (Some((uid, gid)), _) => format!("the ids {uid}:{gid} of the plan: {call}"),
                (None, Some(r)) => format!("the uid 0 of the range {}:{} of the plan: {call}", r.start, r.count),
                // A join with no ids takes the ids of its run (`ns_join::joined_ids`).
                (None, None) => format!("the ids of the joined run: {call}"),
            }
        }
        _ => return None,
    };
    let text = format!("the payload could not be started: {what}: {} ({})", errno.name(), errno.0);
    Some(Error::runtime(crate::errno_class(errno), text))
}

#[cfg(test)]
mod tests;
