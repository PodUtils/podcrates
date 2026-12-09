//! The id maps of the user namespace of a child, written by the parent.
//!
//! The caller gives the maps as [`Maps`] of `pod-hostprobe`, the type that
//! `pod-enter` uses. [`Maps::with_inside`] is a map of one id with
//! `setgroups` denied, which a task with no privilege writes for itself:
//! the default ([`default_maps`]). [`Maps::of_lines`] and
//! [`Maps::identity`] give lines of ranges with `setgroups` allowed; the
//! parent writes them only as a holder of `CAP_SETUID` and `CAP_SETGID` in
//! the parent namespace (root). [`Maps::of_range`] names `newuidmap` and
//! `newgidmap`, which write the ranges of a caller with a line in
//! `/etc/subuid` and `/etc/subgid`.

use std::path::Path;

use pod_core::{Class, Failure};
use pod_hostprobe::subid;
use pod_hostprobe::userns::Maps;

use crate::failure;

/// The map of one id that the default of the hold writes: `uid` and `gid`
/// to themselves, `setgroups` denied.
pub fn default_maps(uid: u32, gid: u32) -> Maps {
    Maps::with_inside((uid, gid), uid, gid)
}

/// The files that a direct write puts in `/proc/PID/`, in order, with
/// their bytes: `setgroups` only where the maps deny it.
pub fn plan(maps: &Maps) -> Vec<(&'static str, Vec<u8>)> {
    let deny = (!maps.needs_privilege()).then(|| ("setgroups", b"deny".to_vec()));
    let lines = [("uid_map", maps.uid_line().to_vec()), ("gid_map", maps.gid_line().to_vec())];
    deny.into_iter().chain(lines).collect()
}

/// Write the maps of the child `pid`: by the tools of `maps` when it has
/// them, else by a direct write ([`write_in`]).
pub fn write_maps(pid: u32, maps: &Maps) -> Result<(), Failure> {
    match maps.tools() {
        Some(tools) => subid::write(tools, i64::from(pid), (maps.uid_line(), maps.gid_line())).map_err(|e| {
            failure::host(
                Class::Permission,
                format!("{} or {} for the pid {pid}: {}", subid::NEWUIDMAP, subid::NEWGIDMAP, e.name()),
            )
        }),
        None => write_in(Path::new(&format!("/proc/{pid}")), maps),
    }
}

/// The direct write of [`plan`] into the directory `dir`.
pub fn write_in(dir: &Path, maps: &Maps) -> Result<(), Failure> {
    for (name, bytes) in plan(maps) {
        let path = dir.join(name);
        std::fs::write(&path, bytes)
            .map_err(|e| failure::host(Class::of_io(e.kind()), format!("write {}: {e}", path.display())))?;
    }
    Ok(())
}
