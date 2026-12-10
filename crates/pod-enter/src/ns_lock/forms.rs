//! The forms of the nested lock namespace of a caller, of a subordinate
//! range and of a join ([`super::nested_for`]).

use pod_core::Class;
use pod_hostprobe::userns::Maps;

use super::{Nested, identity, map_lines, without_id};
use crate::ns_join::Change;
use crate::{Error, Result};

/// The nested namespace of a join that changes to the ids of `change`
/// (T-3395). A join of the user namespace of the run (`entered`) changes in
/// the namespace that owns the mounts of the run, which took its own lock.
/// A join in the user namespace of the caller takes the lock of the caller
/// ([`of_caller`]): the copy of the mounts that a new mount namespace makes
/// is locked, so a setuid-root file gives no euid 0 over them. A caller
/// that the namespace of the run does not map and whose ids are not uid 0
/// takes the lock of `change` (PodUtils/podvm#826): a fork of the child
/// writes its maps, and the child changes to the ids before the unshare
/// (the kernel refuses a user namespace to an id that the parent does not
/// map).
pub(super) fn joined(
    change: Option<Change>,
    entered: bool,
    read: &dyn Fn(&str) -> std::io::Result<String>,
) -> Result<Option<Nested>> {
    let Some(Change { ids, lock }) = change else { return Ok(None) };
    if !entered {
        return of_caller(ids, true, read).map(Some);
    }
    let child = lock.map(|(uids, gids)| Maps::of_lines(uids, gids));
    let (fork, mount, first) = (child.is_some(), child.is_some(), child.as_ref().map(|_| ids));
    Ok(Some(Nested { child, fork, parent_lines: None, mount, host_root: false, ids: true, drop: Some(ids), first }))
}

/// The nested namespace for a caller that is uid 0 of a user namespace that
/// is not the initial one, with the ids `ids` of the plan. `read` gives a
/// file of `/proc/self`.
pub(super) fn of_caller(ids: (u32, u32), own: bool, read: &dyn Fn(&str) -> std::io::Result<String>) -> Result<Nested> {
    // The namespace of the caller maps the ids: the payload changes to
    // them. On the namespace rung a nested namespace with the identity
    // of that map locks the mounts first: a setuid-root file of the
    // image gives no euid 0 over them (T-3394).
    let held = crate::ns_user::maps_ids(ids, read);
    let drop = held.then_some(ids);
    let parent_lines = match held && own {
        true => {
            let lines = |name| read(name).ok().as_deref().and_then(map_lines);
            let (u, g) = lines("uid_map").zip(lines("gid_map")).ok_or_else(|| {
                let what = "the lock of the mounts of the rung: the maps of this process do not read as maps";
                Error::runtime(Class::Unavailable, what.to_string())
            })?;
            // No uid 0 inside for a payload of another uid, and no gid 0 for
            // another gid: a setuid-root file then has no owner.
            let g = if ids.1 == 0 { g } else { without_id(&g, 0) };
            Some((identity(&without_id(&u, 0)), identity(&g)))
        }
        false => None,
    };
    let child = (!held).then(|| Maps::of_caller_inside(ids));
    Ok(Nested { child, fork: false, parent_lines, mount: own, host_root: false, ids: true, drop, first: None })
}

/// The nested namespace where the user namespace of the rung maps the
/// subordinate range of the caller (`ns_subid`) or the range of a caller of
/// uid 0 (`ns_range`, `root`): the lock with the identity of the lines of
/// the range, which a fork of the child writes, for a payload of uid 0;
/// else no namespace, and the child changes to the ids, which the range
/// holds. With `root`, the child changes to the uid 0 inside after the fork
/// of the writer (`first`): the range does not map the ids of the caller,
/// and the kernel refuses a user namespace under an unmapped id. The writer
/// keeps the ids of the caller, so the child stays not dumpable (T-4502).
pub(super) fn of_range(user: &Maps, ids: (u32, u32), root: bool) -> Nested {
    let ident = |line: &[u8], skip: bool| {
        let lines = map_lines(&String::from_utf8_lossy(line)).unwrap_or_default();
        identity(&if skip { without_id(&lines, 0) } else { lines })
    };
    // A payload of another uid maps no uid 0 (as `of_caller`).
    let ranged = ids.0 != 0;
    let child = Maps::of_lines(ident(user.uid_line(), ranged), ident(user.gid_line(), ranged && ids.1 != 0));
    let drop = ranged.then_some(ids);
    Nested {
        child: Some(child),
        fork: true,
        parent_lines: None,
        mount: true,
        host_root: false,
        ids: false,
        drop,
        first: root.then_some((0, 0)),
    }
}
