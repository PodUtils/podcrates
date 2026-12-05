//! The join of the mounts of a running payload ([`crate::spawn_joined`]).
//!
//! A payload of the namespace rung in a user namespace of its own (a
//! caller with no capabilities, `ns_user`) has a mount namespace that this
//! user namespace owns. The kernel gives `setns(CLONE_NEWNS)` only to a
//! holder of `CAP_SYS_ADMIN` over that owner and in the user namespace of
//! the caller, so the caller with no capabilities gets `EPERM`. The owner
//! of a user namespace holds each capability in it: the child joins the
//! user namespace and the mount namespace in one call,
//! `setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)`. Where the payload is in
//! the user namespace of the caller (a run as root), the join is
//! `CLONE_NEWNS` alone: the kernel refuses a join of the own user
//! namespace with `EINVAL`.
//!
//! A payload in a PID namespace of its own (`ns_pid`) adds `CLONE_NEWPID`
//! to the same call. It sets the PID namespace of the children of the
//! child, not of the child: the child forks the payload of the exec into
//! it and stays as its relay (`ns_pid`).
//!
//! The kernel checks `CAP_SYS_ADMIN` over the owner of the mount namespace
//! with the credentials from before the call. Where the mount namespace of
//! the run belongs to a user namespace that is neither the one of the
//! payload nor the one of this process (a payload in a nested user
//! namespace whose mounts its parent namespace made, PodUtils/podvm#695),
//! the child joins that owner first ([`mount_owner`]), then the payload.
//!
//! The init of such a namespace is not dumpable (`title`, T-1113), and the
//! kernel gives its namespaces only to a holder of `CAP_SYS_PTRACE` over
//! the user namespace of the caller of the run. A caller with no such
//! capability joins the payload of the run in its place ([`joinable`]).
//!
//! A caller that joined the user namespace of the run itself (podvm's
//! start again in it) has no `CAP_SYS_PTRACE` over the memory of such an
//! init any more, and the kernel refuses `setns(pidfd, CLONE_NEWNS)` with
//! `EPERM`. Such a caller opens the mount namespace before its own join
//! ([`mount_ns`]) and gives the descriptor to [`spawn_joined_mount_ns`]: the
//! kernel checks the right to trace at the open, and `setns` of the
//! descriptor checks only the capabilities over the owner of the mounts.

use std::io::Write;
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd};
use std::os::unix::fs::MetadataExt;

use pod_hostprobe::select::Rung;
use pod_hostprobe::sys::{self, Errno};

use crate::entry::{NS_JOIN_STEP, NsEntry};
use crate::{Child, Error, Plan, Result, Root};

/// The step byte of `setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS)`.
pub const NS_JOIN_USER_STEP: u8 = 27;

/// The step bytes of the two joins with `CLONE_NEWPID`.
pub const NS_JOIN_PID_STEP: u8 = 43;
pub const NS_JOIN_USER_PID_STEP: u8 = 44;

/// The step byte of the join of the owner of the mount namespace of the run.
pub const NS_JOIN_OWNER_STEP: u8 = 60;

/// The step bytes of the join by a descriptor of the mount namespace of the
/// run ([`spawn_joined_mount_ns`]), and of the join of its PID namespace
/// after it.
pub const NS_JOIN_MNT_STEP: u8 = 64;
pub const NS_JOIN_PID_ONLY_STEP: u8 = 65;

/// `NS_GET_USERNS` of `<linux/nsfs.h>`: `_IO(0xb7, 0x1)`, the owner of a
/// namespace.
const NS_GET_USERNS: u64 = 0xb701;

/// The join, decided before the fork.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Join {
    pub(crate) pidfd: i64,
    /// The root of the run is an overlay: the landing check asks for one.
    pub(crate) overlay: bool,
    /// The payload is in a user namespace that is not the one of the
    /// caller: the child joins it too.
    pub(crate) user: bool,
    /// The payload is in a PID namespace that is not the one of the
    /// caller: the child joins it for its children.
    pub(crate) pid: bool,
    /// A descriptor of the owner of the mount namespace of the run, which
    /// the child joins first ([`mount_owner`]); the caller holds it open.
    pub(crate) owner: Option<i64>,
    /// A descriptor of the mount namespace of the run that the caller
    /// opened before its own join of the user namespace of the run
    /// ([`mount_ns`]); the caller holds it open.
    pub(crate) mnt: Option<i64>,
}

impl Join {
    /// The join of the payload of `pidfd`. It reads the user and the PID
    /// namespaces here, before the fork.
    pub(crate) fn of(pidfd: i64, overlay: bool) -> Join {
        let (user, pid) = (other_user_namespace(pidfd), other_namespace(pidfd, "pid"));
        Join { pidfd, overlay, user, pid, owner: None, mnt: None }
    }

    /// The namespaces of the call.
    pub(crate) fn flags(&self) -> u64 {
        let user = if self.user { sys::CLONE_NEWUSER } else { 0 };
        let pid = if self.pid { sys::CLONE_NEWPID } else { 0 };
        user | sys::CLONE_NEWNS | pid
    }

    /// The step byte of the call.
    pub(crate) fn step(&self) -> u8 {
        match (self.user, self.pid) {
            (false, false) => NS_JOIN_STEP,
            (true, false) => NS_JOIN_USER_STEP,
            (false, true) => NS_JOIN_PID_STEP,
            (true, true) => NS_JOIN_USER_PID_STEP,
        }
    }

    /// In the child, first after the death signal: not dumpable, then the
    /// owner of the mount namespace where it is another one, then one call:
    /// a pidfd with several flags joins all of them, or none. With a
    /// descriptor of the mount namespace and no user namespace to join, the
    /// descriptor joins the mounts, and the pidfd the PID namespace only.
    /// Async-signal-safe.
    ///
    /// The child holds the descriptors of the caller (the root of the
    /// entry is a directory of the mount namespace of the caller) until
    /// its `execve`. After the join the payload of the run holds each
    /// capability of the child in its user namespace: only the dumpable
    /// flag keeps it out of `/proc/PID/fd` of the child. The `execve` of
    /// the payload sets the flag again.
    pub(crate) fn enter(&self) -> std::result::Result<(), (u8, Errno)> {
        sys::set_dumpable(false).map_err(|e| (self.step(), e))?;
        if let Some(owner) = self.owner {
            sys::setns(owner, sys::CLONE_NEWUSER).map_err(|e| (NS_JOIN_OWNER_STEP, e))?;
        }
        // With a user namespace to join, one call: the kernel checks the
        // owner of the mounts with the credentials from before it.
        let Some(mnt) = self.mnt.filter(|_| !self.user) else {
            return sys::setns(self.pidfd, self.flags()).map(drop).map_err(|e| (self.step(), e));
        };
        sys::setns(mnt, sys::CLONE_NEWNS).map_err(|e| (NS_JOIN_MNT_STEP, e))?;
        if self.pid {
            sys::setns(self.pidfd, sys::CLONE_NEWPID).map_err(|e| (NS_JOIN_PID_ONLY_STEP, e))?;
        }
        Ok(())
    }
}

/// [`crate::spawn_joined_root`] with a descriptor of the mount namespace of
/// the run that the caller opened before its own join of the user
/// namespace of the run ([`mount_ns`]). Where the child has no user
/// namespace to join, it joins the mounts by that descriptor and not by
/// the pidfd. `None` is [`crate::spawn_joined_root`].
pub fn spawn_joined_mount_ns(
    root: Root<'_>,
    plan: &Plan,
    pidfd: i64,
    mount_ns: Option<BorrowedFd<'_>>,
    err: &mut dyn Write,
) -> Result<Child> {
    // The pidfd of the payload stays open until the child joined.
    let member = joinable(pidfd);
    let target = member.as_ref().map_or(pidfd, |m| i64::from(m.pidfd.as_raw_fd()));
    // The owner of the mounts of the run stays open until the child joined.
    let owner = mount_owner(target);
    let mut j = Join::of(target, matches!(root, Root::Overlay { .. }));
    j.owner = owner.as_ref().map(|o| i64::from(o.as_raw_fd()));
    j.mnt = mount_ns.map(|m| i64::from(m.as_raw_fd()));
    let join = NsEntry::Join(j, root.upper_dir());
    match crate::launch::spawn_with(root.dir(), plan, Rung::Namespace.word(), None, None, None, Some(join), true, err) {
        Err(Error::NsSetup { step, errno }) => {
            let cause = format!("{step} ({} ({}))", errno.name(), errno.0);
            let _ = writeln!(err, "{}", crate::ns_join_fallback_line(&plan.names, &cause));
            crate::ns_overlay::namespace_root_entry(root, plan, false, err)
        }
        other => other,
    }
}

/// The pid in a `/proc/self/fdinfo` text of a pidfd, where it is a pid of
/// the PID namespace of the reader: the kernel writes 0 for a process
/// outside it and -1 for a process that ended.
pub fn fdinfo_pid(text: &str) -> Option<i64> {
    let line = text.lines().find_map(|l| l.strip_prefix("Pid:"))?;
    line.trim().parse::<i64>().ok().filter(|&p| p > 0)
}

/// The numbers of the line `key:` of a text of `/proc` (`Pid`, `PPid`,
/// `NSpid`); `None` where the line is absent or holds no number.
pub fn ids_of(text: &str, key: &str) -> Option<Vec<i64>> {
    let line = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
    let ids: Option<Vec<i64>> = line.split_whitespace().map(|w| w.parse().ok()).collect();
    ids.filter(|v| !v.is_empty())
}

/// The pid and the pids of each PID namespace of the process of `pidfd`,
/// from its fdinfo: `None` for a process that ended.
fn pidfd_ids(pidfd: i64) -> Option<(i64, Vec<i64>)> {
    let text = std::fs::read_to_string(format!("/proc/self/fdinfo/{pidfd}")).ok()?;
    Some((fdinfo_pid(&text)?, ids_of(&text, "NSpid")?))
}

/// The parent and the pids of each PID namespace of the process `pid` of
/// `/proc` (`self` for this process).
fn status_ids(pid: &str) -> Option<(i64, Vec<i64>)> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    Some((*ids_of(&text, "PPid")?.first()?, ids_of(&text, "NSpid")?))
}

/// The payload of a run, which a join opens in place of its init
/// ([`joinable`]).
#[derive(Debug)]
pub struct Member {
    /// Its pid in the PID namespace of `/proc`.
    pub pid: i64,
    /// Its pidfd.
    pub pidfd: OwnedFd,
}

/// The payload of the init of `pidfd`, where the process of `pidfd` is pid
/// 1 of a PID namespace under the one of `/proc` and this process cannot
/// open the namespaces of that init. `None` where a join opens the process
/// of `pidfd`.
///
/// The init of `Plan::pid_namespace` is not dumpable (T-1113): the kernel
/// opens its namespaces (`setns` on its pidfd, `/proc/PID/ns/*`,
/// `/proc/PID/root`) only for a holder of `CAP_SYS_PTRACE` over the user
/// namespace of its memory, the one of the caller of the run. A caller
/// with no capabilities opens the payload: the child of the init that
/// started first ([`payload_of`]), in the namespaces of the run while it
/// does not change them. A payload that is not dumpable refuses such a join
/// too.
pub fn joinable(pidfd: i64) -> Option<Member> {
    let (init, ns) = pidfd_ids(pidfd).filter(|(_, ns)| ns.len() > 1 && ns.last() == Some(&1))?;
    // A caller with the right opens the init: the payload can change its
    // own namespaces, the init cannot.
    if std::fs::metadata(format!("/proc/{init}/ns/pid")).is_ok() {
        return None;
    }
    let pids: Vec<i64> = match std::fs::read_to_string(format!("/proc/{init}/task/{init}/children")) {
        Ok(text) => text.split_whitespace().filter_map(|w| w.parse().ok()).collect(),
        // A kernel with no `CONFIG_PROC_CHILDREN`: each process of `/proc`.
        Err(_) => std::fs::read_dir("/proc")
            .ok()?
            .flatten()
            .filter_map(|e| e.file_name().to_str().and_then(|n| n.parse().ok()))
            .collect(),
    };
    let (c, of_c, start) = payload_of(init, ns.len(), pids)?;
    // `pidfd_open` takes a pid of the PID namespace of this process, which
    // is under the one of `/proc` after a join of the PID namespace of the
    // run.
    let depth = status_ids("self")?.1.len();
    let fd = sys::pidfd_open(*of_c.get(depth.checked_sub(1)?)?).ok()?;
    // SAFETY: `pidfd_open` gave the descriptor, and nothing else owns it.
    let member = Member { pid: c, pidfd: unsafe { OwnedFd::from_raw_fd(fd as i32) } };
    // After the open: the descriptor names `c` before and after a new read
    // of `c`, which is still the child of the init with the same start, and
    // the init lives, so no other process took either pid between the reads.
    let names = |fd: i64, pid: i64| pidfd_ids(fd).is_some_and(|(p, _)| p == pid);
    let same = || status_ids(&c.to_string()).is_some_and(|(p, _)| p == init) && start_of(c) == Some(start);
    (names(fd, c) && same() && names(fd, c) && names(pidfd, init)).then_some(member)
}

/// The payload among `pids`, the children of `init`: its pid of `/proc`,
/// its pids of each PID namespace (`depth` of them) and its start time.
///
/// The payload is not always pid 2 of the namespace: under the lock of a
/// range a forked writer of the maps takes pid 2 first (`ns_lock`), and
/// where the kernel refuses its write of `ns_last_pid` the payload is pid
/// 3. The writer ends before the fork of the payload. Each other child of
/// the init is an orphan of the tree of the payload, which the init
/// adopted, and which started after the payload. So the payload is the
/// child that started first; at the same tick, the one with the lowest pid
/// of the namespace.
pub(crate) fn payload_of(init: i64, depth: usize, pids: Vec<i64>) -> Option<(i64, Vec<i64>, u64)> {
    pids.into_iter()
        .filter_map(|c| {
            let (parent, of_c) = status_ids(&c.to_string())?;
            (parent == init && of_c.len() == depth).then_some(())?;
            Some((c, of_c, start_of(c)?))
        })
        .min_by_key(|(_, of_c, start)| (*start, of_c.last().copied()))
}

/// The start time of the process `pid` of `/proc`, in clock ticks after the
/// boot: field 22 of its `stat`, which the kernel shows also for a process
/// that is not dumpable.
fn start_of(pid: i64) -> Option<u64> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // The name in parentheses can hold spaces: the fields start after the
    // last `)`, at field 3.
    text.rsplit_once(')')?.1.split_whitespace().nth(19)?.parse().ok()
}

/// The ids that a join changes to before its exec, or `None` (T-2400). A
/// payload in the user namespace of a caller that is uid 0 of a namespace
/// that maps its ids changed to them with no nested namespace
/// (`ns_user::maps_ids`). A join of it enters no user namespace, so it
/// changes to ids itself: the ids of its plan, else the ids of the process
/// of the run. A run of uid 0, a caller that is not uid 0 and host root
/// keep the ids of the caller. A join that enters the user namespace of
/// the run goes through [`entered_ids`].
pub(crate) fn joined_ids(plan: &Plan, j: &Join) -> Result<Option<(u32, u32)>> {
    if j.user {
        return entered_ids(plan, j.pidfd);
    }
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    if euid != 0 {
        return Ok(None);
    }
    let ids = match plan.userns_ids {
        Some(_) => Some(crate::ns_user::userns_ids(plan)?),
        None => run_ids(j.pidfd),
    };
    joined_change(ids, euid, &|name| std::fs::read_to_string(format!("/proc/self/{name}")))
}

/// The ids of a join that enters the user namespace of the process of
/// `pidfd`. After `setns` the join is the owner of that namespace, uid 0
/// with each capability. Where the namespace maps the subordinate range of
/// the rung (`ns_subid`), a payload of other ids changed to them with no
/// nested namespace, and uid 0 owns each id of the range: the join then
/// changes to the ids of its plan, else to the ids of the process of the
/// run ([`entered_change`]). A map of one id keeps the ids of the join:
/// the caller is the id inside, and the `execve` of an id that is not 0
/// drops the capabilities. The pid is read again after the files.
fn entered_ids(plan: &Plan, pidfd: i64) -> Result<Option<(u32, u32)>> {
    let plan_ids = match plan.userns_ids {
        Some(_) => Some(crate::ns_user::userns_ids(plan)?),
        None => None,
    };
    let Some(pid) = pid_of(pidfd) else { return Ok(None) };
    let read = |name: &str| std::fs::read_to_string(format!("/proc/{pid}/{name}"));
    let (Ok(uid_map), Ok(gid_map), Ok(status)) = (read("uid_map"), read("gid_map"), read("status")) else {
        return Ok(None);
    };
    if pid_of(pidfd) != Some(pid) {
        return Ok(None);
    }
    Ok(entered_change(plan_ids, effective_ids(&status), &uid_map, &gid_map))
}

/// [`entered_ids`] on the texts: the maps of the namespace of the run as
/// this process reads them (the ids of this namespace on the right) and the
/// effective ids `run` of the process of the run in this namespace. `None`
/// for maps of one id each, and for ids that are 0 inside.
pub(crate) fn entered_change(
    plan_ids: Option<(u32, u32)>,
    run: Option<(u32, u32)>,
    uid_map: &str,
    gid_map: &str,
) -> Option<(u32, u32)> {
    let (uids, gids) = (crate::ns_lock::map_lines(uid_map)?, crate::ns_lock::map_lines(gid_map)?);
    let one = |lines: &[(u32, u32, u32)]| matches!(lines, [(_, _, 1)]);
    if one(&uids) && one(&gids) {
        return None;
    }
    let inside = |lines: &[(u32, u32, u32)], id: u32| {
        lines.iter().find_map(|&(first, lower, count)| {
            (id >= lower && u64::from(id) < u64::from(lower) + u64::from(count)).then(|| first + (id - lower))
        })
    };
    let ids = match plan_ids {
        Some(ids) => ids,
        None => run.and_then(|(u, g)| Some((inside(&uids, u)?, inside(&gids, g)?)))?,
    };
    (ids.0 != 0).then_some(ids)
}

/// [`joined_ids`] for a join in the user namespace of the caller: `ids`
/// where `read` (a file of `/proc/self`) gives a namespace that is not the
/// initial one and that maps them for a uid that is not 0.
pub(crate) fn joined_change(
    ids: Option<(u32, u32)>,
    euid: u32,
    read: &dyn Fn(&str) -> std::io::Result<String>,
) -> Result<Option<(u32, u32)>> {
    let Some(ids) = crate::ns_user::nested_ids(ids, euid, || read("uid_map"))? else { return Ok(None) };
    Ok(crate::ns_user::maps_ids(ids, read).then_some(ids))
}

/// The effective uid and gid of the process of `pidfd`. The pid is read
/// again after the status, so the ids are not of a process that took the
/// number of an ended one.
fn run_ids(pidfd: i64) -> Option<(u32, u32)> {
    let pid = pid_of(pidfd)?;
    let ids = effective_ids(&std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?)?;
    (pid_of(pidfd) == Some(pid)).then_some(ids)
}

/// The effective uid and gid in a `/proc/PID/status` text.
fn effective_ids(text: &str) -> Option<(u32, u32)> {
    let id = |key: &str| text.lines().find_map(|l| l.strip_prefix(key))?.split_whitespace().nth(1)?.parse().ok();
    Some((id("Uid:")?, id("Gid:")?))
}

/// The pid of the process of `pidfd` in the PID namespace of `/proc`, from
/// its fdinfo: `None` for a process that ended.
fn pid_of(pidfd: i64) -> Option<i64> {
    std::fs::read_to_string(format!("/proc/self/fdinfo/{pidfd}")).ok().as_deref().and_then(fdinfo_pid)
}

/// A descriptor of the mount namespace of the process of `pidfd`
/// (`/proc/PID/ns/mnt`), or `None` where this process cannot open it. The
/// pid of the pidfd is read again after the open, so the descriptor does
/// not name a process that took the number of an ended one. The kernel
/// checks the right to trace the process at the open: a caller opens it
/// before its join of the user namespace of a run, while it holds that
/// right, and gives it to [`spawn_joined_mount_ns`].
pub fn mount_ns(pidfd: i64) -> Option<OwnedFd> {
    let p = pid_of(pidfd)?;
    let mnt = std::fs::File::open(format!("/proc/{p}/ns/mnt")).ok()?;
    (pid_of(pidfd) == Some(p)).then(|| mnt.into())
}

/// The device and inode of a namespace link.
fn ns_id(path: &str) -> Option<(u64, u64)> {
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// Is the process of `pidfd` in a user namespace that is not the one of
/// this process? False where `/proc` does not tell: the join is then the
/// mount namespace alone, as before, and a refusal falls back.
pub fn other_user_namespace(pidfd: i64) -> bool {
    other_namespace(pidfd, "user")
}

/// The name of the step of a join with `CLONE_NEWPID` or of the owner, for
/// [`crate::ns_setup_step`].
pub(crate) fn pid_step_name(byte: u8) -> Option<&'static str> {
    match byte {
        NS_JOIN_PID_STEP => Some("setns(pidfd, CLONE_NEWNS | CLONE_NEWPID)"),
        NS_JOIN_USER_PID_STEP => Some("setns(pidfd, CLONE_NEWUSER | CLONE_NEWNS | CLONE_NEWPID)"),
        NS_JOIN_OWNER_STEP => Some("setns(the owner of the mount namespace of the run, CLONE_NEWUSER)"),
        NS_JOIN_MNT_STEP => Some("setns(the mount namespace of the run, CLONE_NEWNS)"),
        NS_JOIN_PID_ONLY_STEP => Some("setns(pidfd, CLONE_NEWPID)"),
        _ => None,
    }
}

/// The owner of the mount namespace of the process of `pidfd`, where it is
/// a user namespace that is neither the one of that process nor the one
/// of this process: the join enters it first. `None` where `/proc` or the
/// kernel (`NS_GET_USERNS`, Linux 4.9) does not tell: the join then goes
/// as before, and a refusal falls back.
pub fn mount_owner(pidfd: i64) -> Option<OwnedFd> {
    let p = pid_of(pidfd)?;
    let mnt = mount_ns(pidfd)?;
    let theirs = ns_id(&format!("/proc/{p}/ns/user"));
    // SAFETY: an open descriptor of a namespace and a request with no
    // argument; the kernel gives a new descriptor or an errno.
    let fd = unsafe { sys::sys(sys::SYS_IOCTL, [mnt.as_raw_fd() as u64, NS_GET_USERNS, 0, 0, 0, 0]) }.ok()?;
    // SAFETY: the ioctl gave the descriptor, and nothing else owns it.
    let owner = unsafe { OwnedFd::from_raw_fd(fd as i32) };
    let of_owner = std::fs::File::from(owner.try_clone().ok()?).metadata().ok().map(|m| (m.dev(), m.ino()));
    // The pid again: a process that ended between the reads gave its
    // number free.
    let other = of_owner.is_some() && of_owner != theirs && of_owner != ns_id("/proc/self/ns/user");
    (other && pid_of(pidfd) == Some(p)).then_some(owner)
}

/// Is the process of `pidfd` in a namespace of the kind `kind` (a name
/// under `/proc/PID/ns`) that is not the one of this process? False where
/// `/proc` does not tell.
pub fn other_namespace(pidfd: i64, kind: &str) -> bool {
    let Some(p) = pid_of(pidfd) else { return false };
    let (own, theirs) = (ns_id(&format!("/proc/self/ns/{kind}")), ns_id(&format!("/proc/{p}/ns/{kind}")));
    // The pid again: a process that ended between the two reads gave its
    // number free, and the link above can be the one of another process.
    let same = pid_of(pidfd) == Some(p);
    matches!((own, theirs), (Some(a), Some(b)) if same && a != b)
}

#[cfg(test)]
mod tests;
