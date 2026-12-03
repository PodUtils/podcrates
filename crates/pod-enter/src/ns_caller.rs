//! The mounts of the caller under the tree (PodUtils/podvm#737).
//!
//! A caller can bind a directory of its own on a path of the tree before
//! the entry: podvm binds the host directory of `-v DIR:/dev` there. The
//! entry makes no file and no directory in a mount that it did not make:
//! not the mount point of a device or of `/dev/ptmx` (`ns_dev_bind`), and
//! not a missing component of the guest path of a volume or of a tmpfs
//! (`ns_volume::walk`).
//!
//! The check runs in the child, after the overlay root and the bind of the
//! root onto itself, where the child makes the file: the directory and the
//! root must be on one mount ([`same_mount`], `statx(2)` with
//! `STATX_MNT_ID`). An overlay root shows no mount of the caller, as
//! overlayfs does not cross a mount of its lower layer, and the bind of a
//! read-only root is not recursive. Before the fork, [`free_from`] gives
//! the depth of a guest path from which a mount of the entry holds it (the
//! tmpfs on `/tmp`, the tmpfs of `/dev` of a read-only root, a tmpfs of the
//! plan, a volume before it): there the child makes a mount point with no
//! check.

use pod_hostprobe::sys::{self, CBuf, Errno};

/// `STATX_MNT_ID` (`include/uapi/linux/stat.h`, Linux 5.8).
const STATX_MNT_ID: u64 = 0x1000;
/// The offsets in `struct statx` of `stx_mask`, `stx_dev_major`,
/// `stx_dev_minor` and `stx_mnt_id`.
const MASK_AT: usize = 0;
const DEV_MAJOR_AT: usize = 136;
const DEV_MINOR_AT: usize = 140;
const MNT_ID_AT: usize = 144;

/// The buffer of `statx(2)`: the kernel writes at most 256 bytes.
#[repr(C, align(8))]
struct Raw([u8; 256]);

/// The mount of a file: its mount id, or, from a kernel older than 5.8,
/// its device number. Compare two keys of the same kernel only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountKey {
    Id(u64),
    Device(u32, u32),
}

fn word(raw: &Raw, at: usize) -> u32 {
    u32::from_ne_bytes([raw.0[at], raw.0[at + 1], raw.0[at + 2], raw.0[at + 3]])
}

/// The mount of the file of the descriptor `fd`. No allocation.
pub fn mount_of(fd: i64) -> Result<MountKey, Errno> {
    let mut raw = Raw([0; 256]);
    let empty = [0u8];
    let args = [fd as u64, empty.as_ptr() as u64, sys::AT_EMPTY_PATH, STATX_MNT_ID, raw.0.as_mut_ptr() as u64, 0];
    unsafe { sys::sys(sys::SYS_STATX, args)? };
    if u64::from(word(&raw, MASK_AT)) & STATX_MNT_ID == 0 {
        return Ok(MountKey::Device(word(&raw, DEV_MAJOR_AT), word(&raw, DEV_MINOR_AT)));
    }
    let mut id = [0u8; 8];
    id.copy_from_slice(&raw.0[MNT_ID_AT..MNT_ID_AT + 8]);
    Ok(MountKey::Id(u64::from_ne_bytes(id)))
}

/// Are the files of `root` and `dir` on one mount? `Err` where either
/// `statx` failed. No allocation.
pub fn same_mount(root: i64, dir: i64) -> Result<bool, Errno> {
    Ok(mount_of(root)? == mount_of(dir)?)
}

/// May the child make a missing component in the directory `dir` of the
/// guest path, at the depth `at` (the count of the components of `dir`
/// under the root `root`)? From `free_from` on, a mount of the entry
/// holds `dir`. Else `dir` must be on the mount of the root: `EXDEV`
/// where it is a mount of the caller. No allocation.
pub(crate) fn may_make(root: i64, dir: i64, at: usize, free_from: usize) -> Result<(), Errno> {
    if at == 0 || at >= free_from {
        return Ok(());
    }
    match same_mount(root, dir)? {
        true => Ok(()),
        false => Err(sys::EXDEV),
    }
}

/// The depth of the guest path `parts` from which a mount in `mounts` (the
/// guest paths of the mounts of the entry, as components) holds it: the
/// fewest components of such a mount at or above `parts`. A directory of
/// `parts` at that depth or below is in that mount. `usize::MAX`: no mount
/// of the entry holds the path.
pub fn free_from<S: AsRef<str>>(parts: &[&str], mounts: &[Vec<S>]) -> usize {
    let holds = |m: &Vec<S>| m.len() <= parts.len() && m.iter().zip(parts).all(|(a, b)| a.as_ref() == *b);
    mounts.iter().filter(|m| !m.is_empty() && holds(m)).map(Vec::len).min().unwrap_or(usize::MAX)
}

/// The guest paths of the mounts that the namespace rung makes before the
/// tmpfs mounts and the volumes of `plan`: the tmpfs on `/tmp`, and the
/// tmpfs of `/dev` of a read-only root (`ns_devfs`).
pub(crate) fn rung_mounts(plan: &crate::Plan) -> Vec<Vec<&'static str>> {
    let mut out = vec![vec!["tmp"]];
    if plan.read_only_root {
        out.push(vec!["dev"]);
    }
    out
}

/// The root of the tree by its path, opened in the child (a descriptor of
/// the mount namespace of the caller is not on a mount of the child).
pub(crate) fn open_root(path: &CBuf) -> Result<i64, Errno> {
    sys::open(path, sys::O_PATH | sys::O_DIRECTORY | sys::O_NOFOLLOW | sys::O_CLOEXEC, 0)
}

#[cfg(test)]
pub(crate) mod tests;
