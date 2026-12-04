//! The subordinate range of the caller in the user namespace of the rung
//! (PodUtils/podvm#754, ask 1).
//!
//! Where the caller has a line in `/etc/subuid` and in `/etc/subgid`
//! (`pod_hostprobe::subid`) and the host has `newuidmap` and `newgidmap`,
//! the parent writes the maps of the user namespace of the rung with them:
//! `0 UID 1` and `1 START COUNT` for the uid and the gid. The payload of
//! uid 0 then owns a range of ids, as with `podman` or `unshare -r` of a
//! user with a range, and a payload with the ids of the plan changes to
//! them before the exec (`caps::apply`). Each other caller keeps the map
//! of one id, and the entry gives one line of the cause. A tool that fails
//! stops that fork at [`NS_SUBID_STEP`] before the payload runs, and the
//! entry makes the namespace again with the map of one id.
//!
//! The tools are found in `/usr/bin`, `/usr/sbin`, `/bin` and `/sbin`: the
//! crate reads no variable of the environment.

use std::process::{Command, Stdio};

use pod_hostprobe::subid::{self, NEWGIDMAP, NEWUIDMAP, SUBGID, SUBUID};
use pod_hostprobe::sys::{self, Errno};
use pod_hostprobe::userns::Maps;

/// The step byte of a refused write of the maps by the tools.
pub const NS_SUBID_STEP: u8 = 79;

/// The name of [`NS_SUBID_STEP`], for `ns_setup_step`.
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    (byte == NS_SUBID_STEP).then_some("the maps of the subordinate range by newuidmap and newgidmap")
}

/// The maps of the range of the caller of the effective ids `caller`, for
/// the ids `ids` of the plan inside, or the words of why there is none.
/// The ids of the plan must be 0 or in the range: each other id keeps the
/// map of one id to it.
pub(crate) fn rung_maps(ids: (u32, u32), caller: (u32, u32)) -> Result<Maps, String> {
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let name = subid::user_name(&passwd, caller.0);
    let uids = subid::read(SUBUID, name.as_deref(), caller.0)?;
    let gids = subid::read(SUBGID, name.as_deref(), caller.0)?;
    let inside = |id: u32, count: u32| id == 0 || id <= count;
    // A payload of uid 0 takes the gid 0 of the lock of the mounts.
    if !inside(ids.0, uids.count) || !inside(ids.1, gids.count) || (ids.0 == 0 && ids.1 != 0) {
        return Err(format!("the ids {}:{} of the plan are not in the subordinate range", ids.0, ids.1));
    }
    let tool =
        |name: &str| subid::tool(name, None).ok_or_else(|| format!("no {name} in {}", subid::TOOL_DIRS.join(", ")));
    Ok(Maps::of_range(caller, [uids, gids], [tool(NEWUIDMAP)?, tool(NEWGIDMAP)?]))
}

/// The line of the cause where the rung maps one id.
pub(crate) fn one_id_line(product: &str, cause: &str) -> String {
    format!("{product}: the user namespace maps one id: {cause}")
}

/// In the parent: the maps of the child `pid` by `tools`, the uid map
/// first. Each word of a line is an argument of the tool after the pid.
/// `Err` gives the errno of a tool that did not start, or `EPERM` for a
/// tool that failed.
pub(crate) fn write(tools: &[std::path::PathBuf; 2], pid: i64, lines: (&[u8], &[u8])) -> Result<(), Errno> {
    for (tool, line) in tools.iter().zip([lines.0, lines.1]) {
        let words = String::from_utf8_lossy(line).split_whitespace().map(str::to_string).collect::<Vec<_>>();
        let status = Command::new(tool)
            .arg(pid.to_string())
            .args(words)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .map_err(|e| Errno(e.raw_os_error().unwrap_or(sys::EIO.0)))?;
        if !status.success() {
            return Err(sys::EPERM);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
