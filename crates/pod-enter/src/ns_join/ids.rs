//! The ids that a join changes to before its exec (T-2400, T-2761).
//!
//! A join that enters a user namespace that does not map the effective uid
//! of the caller (host root into a run of `Plan::userns_range`,
//! PodUtils/podvm#826) changes to the ids of its plan, else to the ids of
//! the process of the run, else to uid 0 of that namespace. With no change
//! the command would run as the overflow id with no capability. Where these
//! ids are not uid 0 and the namespace maps uid 0, the child makes the
//! nested lock of `ns_lock` first: a setuid-root file of the image then
//! gives no euid 0 over the mounts of the run.

use pod_hostprobe::sys;

use super::{Join, pid_of};
use crate::ns_lock::{identity, map_lines, without_id};
use crate::{Plan, Result};

/// The change of the ids of a join.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Change {
    /// The ids inside the namespace of the command.
    pub(crate) ids: (u32, u32),
    /// The lines of `uid_map` and of `gid_map` of the nested lock of a
    /// caller that the namespace of the run does not map: the identity of
    /// the lines of the run without the id 0. The child changes to `ids`
    /// in the namespace of the run, then makes the lock.
    pub(crate) lock: Option<(Vec<u8>, Vec<u8>)>,
}

impl Change {
    fn of(ids: (u32, u32)) -> Change {
        Change { ids, lock: None }
    }
}

/// The ids that a join changes to before its exec, or `None` (T-2400). A
/// payload in the user namespace of a caller that is uid 0 of a namespace
/// that maps its ids changed to them with no nested namespace
/// (`ns_user::maps_ids`). A join of it enters no user namespace, so it
/// changes to ids itself: the ids of its plan, else the ids of the process
/// of the run. A run of uid 0, a caller that is not uid 0 and host root
/// keep the ids of the caller. A join that enters the user namespace of
/// the run goes through [`entered_ids`].
pub(crate) fn joined_ids(plan: &Plan, j: &Join) -> Result<Option<Change>> {
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    if j.user {
        return entered_ids(plan, j.pidfd, euid);
    }
    if euid != 0 {
        return Ok(None);
    }
    let ids = match plan.userns_ids {
        Some(_) => Some(crate::ns_user::userns_ids(plan)?),
        None => run_ids(j.pidfd),
    };
    let read = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}"));
    Ok(joined_change(ids, euid, &read)?.map(Change::of))
}

/// The ids of a join of the effective uid `euid` that enters the user
/// namespace of the process of `pidfd`. After `setns` the join holds each
/// capability there. Where the namespace maps the subordinate range of the
/// rung (`ns_subid`), a payload of other ids changed to them with no
/// nested namespace, and uid 0 owns each id of the range: the join then
/// changes to the ids of its plan, else to the ids of the process of the
/// run ([`entered_change`]). A map of one id keeps the ids of the join:
/// the caller is the id inside, and the `execve` of an id that is not 0
/// drops the capabilities. The pid is read again after the files.
fn entered_ids(plan: &Plan, pidfd: i64, euid: u32) -> Result<Option<Change>> {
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
    Ok(entered_change(plan_ids, effective_ids(&status), euid, &uid_map, &gid_map))
}

/// [`entered_ids`] on the texts: the maps of the namespace of the run as
/// this process reads them (the ids of this namespace on the right), the
/// effective ids `run` of the process of the run in this namespace, and
/// the effective uid `euid` of the caller.
///
/// A caller that the maps hold: `None` for maps of one id each and for ids
/// that are 0 inside. A caller that the maps do not hold changes always
/// (PodUtils/podvm#826): to the ids of the plan, else of the run, else to
/// 0:0; with the lock where the ids are not uid 0 and the maps hold uid 0.
pub(crate) fn entered_change(
    plan_ids: Option<(u32, u32)>,
    run: Option<(u32, u32)>,
    euid: u32,
    uid_map: &str,
    gid_map: &str,
) -> Option<Change> {
    let (uids, gids) = (map_lines(uid_map)?, map_lines(gid_map)?);
    let inside = |lines: &[(u32, u32, u32)], id: u32| {
        lines.iter().find_map(|&(first, lower, count)| {
            (id >= lower && u64::from(id) < u64::from(lower) + u64::from(count)).then(|| first + (id - lower))
        })
    };
    let ids = plan_ids.or_else(|| run.and_then(|(u, g)| Some((inside(&uids, u)?, inside(&gids, g)?))));
    if inside(&uids, euid).is_none() {
        let ids = ids.unwrap_or((0, 0));
        let maps_root = uids.iter().any(|&(first, _, _)| first == 0);
        let lock = (ids.0 != 0 && maps_root).then(|| {
            let g = if ids.1 == 0 { gids.clone() } else { without_id(&gids, 0) };
            (identity(&without_id(&uids, 0)), identity(&g))
        });
        return Some(Change { ids, lock });
    }
    let one = |lines: &[(u32, u32, u32)]| matches!(lines, [(_, _, 1)]);
    if one(&uids) && one(&gids) {
        return None;
    }
    ids.filter(|ids| ids.0 != 0).map(Change::of)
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
pub(super) fn effective_ids(text: &str) -> Option<(u32, u32)> {
    let id = |key: &str| text.lines().find_map(|l| l.strip_prefix(key))?.split_whitespace().nth(1)?.parse().ok();
    Some((id("Uid:")?, id("Gid:")?))
}
