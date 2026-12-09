//! The covers of the sysfs and the proc mounts of the host before the move
//! of the root mount (`ns_root`, T-3864, call C2280).
//!
//! The move keeps the old root of the host in the mount namespace of the
//! payload, under the root mount. The kernel lets a process with
//! `CAP_SYS_ADMIN` over a user namespace mount a new sysfs or proc only
//! where a mount of the same type in its mount namespace is "fully
//! visible" (`mount_too_revealing` and `mnt_already_visible` of
//! `fs/namespace.c`). Such a mount has the root of its superblock as its
//! root, flags that are not stricter than the new mount, and no child
//! mount with `MNT_LOCKED` on a directory that is not a permanently empty
//! one (`is_empty_dir_inode`). The kernel looks at each mount of the
//! namespace, also at one that no path reaches. So a payload of a range
//! in its own network namespace could mount a new sysfs, and in its own
//! PID namespace a new proc, where a pivot gives `EPERM`.
//!
//! Before the move, the child mounts a small read-only tmpfs on one
//! directory of each sysfs ([`UNDER`]: `kernel`) and each proc (`sys`) of
//! the host that the root mount does not hold. The nested lock (`ns_lock`)
//! then copies the namespace into a user namespace with less privilege,
//! and the kernel locks each cover (`lock_mnt_tree` sets `MNT_LOCKED`): no
//! sysfs and no proc of the host is fully visible after it. Where a mount
//! cannot be covered by its path (it is under the root path, or another
//! mount hides its mount point), [`Covers::of`] gives `None` and the root
//! does not move: the `EPERM` of the pivot stays. The table is the one of
//! the caller, read before the fork: the child copies the mount namespace
//! of the caller, and a caller in a `chroot(2)` gets no user namespace
//! for the range, so the table lists each mount.

use std::os::unix::ffi::OsStrExt;

use pod_hostprobe::sys::{self, CBuf, Errno};

/// A refused cover of a sysfs or a proc of the host: a setup step of the
/// rung, and the root does not move.
pub const NS_COVER_STEP: u8 = 68;

/// The directory under the root of each type that the cover hides: a
/// directory of the filesystem, not a permanently empty one.
pub(crate) const UNDER: [(&str, &str); 2] = [("sysfs", "kernel"), ("proc", "sys")];

/// The covers of one fork, built before it.
pub(crate) struct Covers {
    paths: Vec<CBuf>,
    tmpfs: CBuf,
    data: CBuf,
}

/// The fields of a line of mountinfo that the covers use.
struct Line {
    id: u64,
    parent: u64,
    /// The root of the mount is the root of its superblock.
    whole: bool,
    point: Vec<u8>,
    fstype: Vec<u8>,
}

/// One line of mountinfo (`ID PARENT MAJ:MIN ROOT POINT OPTIONS
/// [OPTIONAL...] - FSTYPE SOURCE SUPEROPTIONS`), or `None` where it does
/// not read.
fn line(text: &str) -> Option<Line> {
    let f: Vec<&str> = text.split(' ').collect();
    let sep = 6 + f.get(6..)?.iter().position(|w| *w == "-")?;
    let point = pod_hostprobe::usage::mount_point(f[4].as_bytes())?.as_bytes().to_vec();
    Some(Line {
        id: f[0].parse().ok()?,
        parent: f[1].parse().ok()?,
        whole: f[3] == "/",
        point,
        fstype: f.get(sep + 1)?.as_bytes().to_vec(),
    })
}

/// Is the path `a` the path `b` or a directory above it?
fn at_or_above(a: &[u8], b: &[u8]) -> bool {
    a == b"/" || a == b || (b.starts_with(a) && b.get(a.len()) == Some(&b'/'))
}

/// The paths to cover, from the text `mountinfo` of the caller and the
/// root path `root`. `None` where a whole sysfs or proc cannot be covered
/// by its path: a line does not read, the mount is under the root path, or
/// another mount at or above its mount point is not one of its parents.
pub(crate) fn paths(mountinfo: &str, root: &[u8]) -> Option<Vec<Vec<u8>>> {
    let lines: Vec<Line> = mountinfo.lines().filter(|l| !l.is_empty()).map(line).collect::<Option<_>>()?;
    let root = match root.strip_suffix(b"/") {
        Some(r) if !r.is_empty() => r,
        _ => root,
    };
    let mut out = Vec::new();
    for m in &lines {
        let Some((_, under)) = UNDER.iter().find(|(t, _)| t.as_bytes() == m.fstype) else { continue };
        // The kernel counts only a mount of the root of its superblock.
        if !m.whole {
            continue;
        }
        // The bind of the root holds it: as visible as after a pivot, and
        // a cover by path lands in the root mount, not on it.
        if at_or_above(root, &m.point) {
            return None;
        }
        let mut parents = vec![m.id];
        let mut at = m;
        while let Some(p) = lines.iter().find(|l| l.id == at.parent && !parents.contains(&l.id)) {
            parents.push(p.id);
            at = p;
        }
        if lines.iter().any(|l| !parents.contains(&l.id) && at_or_above(&l.point, &m.point)) {
            return None;
        }
        let mut path = m.point.clone();
        if path != b"/" {
            path.push(b'/');
        }
        path.extend_from_slice(under.as_bytes());
        out.push(path);
    }
    Some(out)
}

impl Covers {
    /// The covers for the root path `root`, from `/proc/self/mountinfo`.
    /// `None` where the table cannot be read or a mount cannot be covered.
    pub(crate) fn of(root: &str) -> Option<Covers> {
        let text = std::fs::read_to_string("/proc/self/mountinfo").ok()?;
        let paths = paths(&text, root.as_bytes())?.iter().map(|p| CBuf::from_bytes(p)).collect::<Option<_>>()?;
        let lit = |s: &str| CBuf::new(s).expect("a literal");
        Some(Covers { paths, tmpfs: lit("tmpfs"), data: lit("mode=0555,size=4k") })
    }

    /// In the child, before the move: a read-only tmpfs on each path.
    /// `Err` gives the step, the errno and the index of the path.
    /// Async-signal-safe.
    pub(crate) fn apply(&self) -> std::result::Result<(), (u8, Errno, u8)> {
        let flags = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
        for (i, p) in self.paths.iter().enumerate() {
            sys::mount_data(&self.tmpfs, p, &self.tmpfs, flags, &self.data)
                .map_err(|e| (NS_COVER_STEP, e, u8::try_from(i).unwrap_or(u8::MAX)))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
