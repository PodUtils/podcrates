//! The rows of the subordinate ids: the range of the caller and of root
//! in `/etc/subuid` and `/etc/subgid`, and the tools that write a map of
//! a range. The rows read files only: no child makes a namespace.

use super::*;
use crate::subid;
use crate::verdict::items;

/// The row of the user `name` with the id `uid`: both files, and `usable 1`
/// where each file gives a range.
fn range_row(name: Option<&str>, uid: u32) -> Outcome {
    let (uids, gids) = (subid::word(subid::SUBUID, name, uid), subid::word(subid::SUBGID, name, uid));
    let usable = |w: &str| w.contains(':');
    let flag = if usable(&uids) && usable(&gids) { "1" } else { "0" };
    Outcome::ok_with(items(&[("uid", &uid.to_string()), ("subuid", &uids), ("subgid", &gids), ("usable", flag)]))
}

pub(super) fn p_subid_caller() -> Outcome {
    let uid = crate::identity::read().uid as u32;
    let passwd = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    range_row(subid::user_name(&passwd, uid).as_deref(), uid)
}

pub(super) fn p_subid_root() -> Outcome {
    range_row(Some("root"), 0)
}

/// The state of the tool `name` on `PATH` (the fixed directories where it
/// is not set): `state present+setuid`, `present+caps`, `present`, or
/// `missing`. The path is not in the reason: it can name a directory of
/// the user.
fn tool_row(name: &str) -> Outcome {
    use std::os::unix::fs::MetadataExt;
    let state = subid::tool(name, std::env::var_os("PATH").as_deref())
        .and_then(|path| {
            let meta = std::fs::metadata(&path).ok()?;
            let attr = CBuf::new(&path.to_string_lossy()).zip(CBuf::new("security.capability"));
            let caps = attr.is_some_and(|(p, n)| sys::lgetxattr(&p, &n, &mut [0u8; 32]).is_ok_and(|len| len > 0));
            Some(subid::tool_state(meta.mode(), meta.uid(), caps))
        })
        .unwrap_or("missing");
    Outcome::ok_with(items(&[("state", state)]))
}

pub(super) fn p_newuidmap() -> Outcome {
    tool_row(subid::NEWUIDMAP)
}

pub(super) fn p_newgidmap() -> Outcome {
    tool_row(subid::NEWGIDMAP)
}
