//! The root of the namespace rung (PodUtils/podvm#695): a mount of its own,
//! the change of root with `pivot_root(2)`, and the read-only root of
//! [`Plan::read_only_root`].
//!
//! Right after `/` is private, the child binds the root path onto itself
//! (an overlay root is a mount already), and each mount of the rung goes
//! on top of it. After the mounts it enters it with `pivot_root(".", ".")`
//! and detaches the old root: the mount namespace of the payload then holds
//! no path of the host, so a way out of a `chroot(2)` of the payload ends at
//! the root of the image. A `chroot(2)` of the tree would keep the host's
//! `/` under it. A refused bind or pivot is a setup step of the rung.
//!
//! With [`Plan::read_only_root`], the bind of the root is not recursive (a
//! mount under the tree would stay writable under a read-only root), `/dev`
//! of the tree gets a tmpfs of its own (`ns_devfs`, docker's `/dev`), and
//! after the mounts the root mount is remounted read-only with each flag
//! that a user namespace locks ([`crate::volume_remount_flags`]). The
//! mounts on top keep their own flags. A refusal stops the payload: it
//! never runs on a writable root.
//!
//! The masks of `/proc` for a payload of kuid 0 (`ns_mask`) and the `/tmp`
//! of the image as a mount point name their refusals here too.
//!
//! The default seccomp profile of Docker gives `EPERM` to each
//! `pivot_root(2)`, also with `CAP_SYS_ADMIN` and in a nested user
//! namespace (T-3864, PodUtils/podvm#809). Where the payload is in the
//! range of its plan (`ns_range`) and the range holds no id 0 of the
//! parent user namespace of the caller ([`moves_root`]: both maps), the
//! child covers each sysfs and proc of the host (`ns_cover`), moves the
//! root mount onto `/` with `MS_MOVE` and does `chroot(".")`. No path
//! reaches the old root: `..` of the root mount ends at the root mount,
//! as its mount point is the root of the old root, and the kernel does not
//! count such a root as a `chroot(2)` (`current_chrooted`). The nested
//! lock namespace (`ns_lock`) then locks the root mount on the old root
//! and the covers: the payload cannot unmount or move them. The payload is
//! a host id that is not 0, so it has no capability over the mounts and
//! the processes of the host. Each other payload keeps the `EPERM` of the
//! pivot (call C2280 of `docs/decisions.md`).
//!
//! This is not the isolation of a pivot. Two risks stay, accepted in call
//! C2280. The old tree of the host stays in the mount namespace of the
//! payload: on Linux 6.8 and later the payload, which holds
//! `CAP_SYS_ADMIN` over its nested mount namespace, lists each hidden
//! mount of the host with `listmount(2)` and `statmount(2)` (the mount
//! points, the types and the sources; no content of a file). And the
//! namespace holds a reference to each mount of the host for the life of
//! the run: an unmount on the host detaches the mount there, and its
//! superblock stays busy (a device cannot be ejected or checked) until the
//! payload ends.
use pod_core::Class;
use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::{Error, Plan, Result, RootDir};

/// The bind of the root path onto itself.
pub const NS_ROOT_BIND_STEP: u8 = 53;
/// `chdir` to the root path and `pivot_root(".", ".")`.
pub const NS_PIVOT_STEP: u8 = 54;
/// The detach of the old root.
pub const NS_OLD_ROOT_STEP: u8 = 55;
/// The move of the root mount onto `/` with `MS_MOVE`, where
/// `pivot_root` gave `EPERM` ([`moves_root`]).
pub const NS_MOVE_STEP: u8 = 66;
/// `chroot(".")` and `chdir("/")` after the move of the root mount.
pub const NS_MOVE_CHROOT_STEP: u8 = 67;
/// The read-only remount of the root, and its check.
pub const NS_READ_ONLY_STEP: u8 = 56;
/// The tmpfs on `/dev` of the tree, for a read-only root (`ns_devfs`).
pub const NS_DEV_KEEP_STEP: u8 = 57;
/// The `/tmp` of the image as a mount point: a link or a file there.
pub const NS_TMP_POINT_STEP: u8 = 71;

/// The root mount of one fork, built before it.
pub(crate) struct RootMount {
    path: CBuf,
    /// The tmpfs of `/dev`, where the root is read-only.
    dev: Option<crate::ns_devfs::DevFs>,
    /// The root path, for the covers of `ns_cover`.
    text: String,
    /// The covers of the host's sysfs and proc where the root mount moves
    /// onto `/` ([`RootMount::arm_move`]); `None`: no move.
    covers: Option<crate::ns_cover::Covers>,
    /// The masks of `/proc` for a payload of kuid 0.
    mask: crate::ns_mask::ProcMask,
    read_only: bool,
    empty: CBuf,
    dot: CBuf,
    slash: CBuf,
}

/// The name of a setup step of this module, for [`crate::ns_setup_step`].
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    match byte {
        NS_ROOT_BIND_STEP => Some("binding the root onto itself"),
        NS_PIVOT_STEP => Some("pivot_root into the root"),
        NS_OLD_ROOT_STEP => Some("detaching the old root"),
        NS_MOVE_STEP => Some("moving the root mount onto / (pivot_root gave EPERM)"),
        NS_MOVE_CHROOT_STEP => Some("chroot into the moved root mount"),
        crate::ns_cover::NS_COVER_STEP => Some("covering a sysfs or a proc of the host before the move of the root"),
        _ => None,
    }
}

/// Does the child of `m` move the root mount onto `/` where `pivot_root`
/// gives `EPERM`: the user namespace of the rung is the range of the plan
/// (`ns_range`), and its maps hold no id 0 of the parent user namespace of
/// the caller ([`holds_no_root`])? Built before the fork.
pub(crate) fn moves_root(m: &crate::entry::NsMount) -> bool {
    let Some(user) = m.user.as_ref().filter(|_| m.ranged) else { return false };
    let read = |name: &str| std::fs::read_to_string(format!("/proc/self/{name}")).ok();
    let (Some(uid_map), Some(gid_map)) = (read("uid_map"), read("gid_map")) else { return false };
    moves_with(user, &uid_map, &gid_map)
}

/// [`moves_root`] for the maps `user` of the range and the maps of the
/// caller: both the uids and the gids hold no id 0 of the parent.
fn moves_with(user: &pod_hostprobe::userns::Maps, uid_map: &str, gid_map: &str) -> bool {
    let lossy = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    holds_no_root(&lossy(user.uid_line()), uid_map) && holds_no_root(&lossy(user.gid_line()), gid_map)
}

/// Does the map `range` of the rung (its outside ids are ids of the
/// namespace of the caller) hold no id that `caller` (the map of the
/// caller, `/proc/self/uid_map` or `gid_map`) gives as id 0 of the parent
/// namespace? Where the caller is in the initial user namespace, or in a
/// child of it, that is the kernel id 0. A map that does not read, or a
/// line past the last id, gives false.
pub(crate) fn holds_no_root(range: &str, caller: &str) -> bool {
    let (Some(lines), Some(caller)) = (crate::ns_lock::map_lines(range), crate::ns_lock::map_lines(caller)) else {
        return false;
    };
    // The id of the caller's namespace that is id 0 of its parent.
    let zero: Vec<u32> =
        caller.iter().filter(|(_, out, n)| *out == 0 && *n > 0).map(|(inside, _, _)| *inside).collect();
    lines.iter().all(|(_, out, n)| out.checked_add(*n).is_some_and(|end| !zero.iter().any(|z| (*out..end).contains(z))))
}

/// The end of the refusal of a payload of uid 0 where `cause` is the
/// `EPERM` of `pivot_root`: the likely cause, and the form that runs such
/// a payload there. Empty for each other cause.
pub(crate) fn seccomp_hint(cause: &str) -> &'static str {
    let pivot = step_name(NS_PIVOT_STEP).unwrap_or_default();
    match cause.contains(&format!("{pivot} (EPERM")) {
        true => {
            ". A seccomp filter, as the default profile of Docker, gives EPERM to pivot_root, also in a nested \
             user namespace. A payload of uid 0 runs on such a host only in a range of ids of the plan that does \
             not hold the host uid 0"
        }
        false => "",
    }
}

/// Is the root of this process the root of the entry `n`: the same device
/// and file as the descriptor `root_fd`, or an overlay over it? `slash`
/// is `/`, `empty` the empty path. Async-signal-safe.
pub(crate) fn landed(n: &crate::entry::NsEntry<'_>, root_fd: i64, empty: &CBuf, slash: &CBuf) -> bool {
    let anchored = sys::fstatat(root_fd, empty, sys::AT_EMPTY_PATH).ok();
    match anchored {
        Some(a) if n.overlay() => crate::ns_overlay::landed(&a, slash),
        Some(a) => sys::fstatat(sys::AT_FDCWD as i64, slash, 0).is_ok_and(|b| crate::chroot_landed(&a, &b)),
        None => false,
    }
}

impl RootMount {
    /// The root mount of `root` for `plan`.
    pub(crate) fn of(plan: &Plan, root: &RootDir) -> Result<RootMount> {
        let path =
            CBuf::new(&root.path).ok_or_else(|| Error::runtime(Class::Usage, "the root path contains a NUL byte"))?;
        let dev = plan.read_only_root.then(|| crate::ns_devfs::DevFs::of(root, &plan.names));
        let mask = crate::ns_mask::ProcMask::of(&root.path);
        let lit = |s: &str| CBuf::new(s).expect("a literal");
        let (empty, dot, slash) = (sys::cempty(), lit("."), lit("/"));
        let text = root.path.clone();
        Ok(RootMount { path, dev, text, covers: None, mask, read_only: plan.read_only_root, empty, dot, slash })
    }

    /// Before the fork: the root mount moves onto `/` where `pivot_root`
    /// gives `EPERM`, for the mounts `m` ([`moves_root`]) where each sysfs
    /// and proc of the host can be covered (`ns_cover`).
    pub(crate) fn arm_move(&mut self, m: &crate::entry::NsMount) {
        self.covers = moves_root(m).then(|| crate::ns_cover::Covers::of(&self.text)).flatten();
    }

    /// In the child, right after `/` is private (and the overlay, where
    /// `overlay`): the bind of the root onto itself, then the tmpfs of
    /// `/dev` for a read-only root. Async-signal-safe.
    pub(crate) fn bind(&self, overlay: bool) -> std::result::Result<(), (u8, Errno, u8)> {
        if !overlay {
            // Not recursive for a read-only root: its remount is not.
            let rec = if self.read_only { 0 } else { sys::MS_REC };
            sys::mount(&self.path, &self.path, &self.empty, sys::MS_BIND | rec)
                .map_err(|e| (NS_ROOT_BIND_STEP, e, 0))?;
        }
        self.dev.as_ref().map_or(Ok(()), crate::ns_devfs::DevFs::mount)
    }

    /// In the child, after the optional mounts: the masks of `/proc`, and
    /// the devices of the tmpfs of `/dev` where `ns_optional` does not bind
    /// them (`user`: a user namespace owns the mount namespace, and
    /// `ns_optional` binds them). Async-signal-safe.
    pub(crate) fn after_optional(&self, user: bool) -> std::result::Result<(), (u8, Errno, u8)> {
        self.mask.apply()?;
        if let Some(dev) = self.dev.as_ref().filter(|_| !user) {
            dev.bind_devices();
        }
        Ok(())
    }

    /// In the child, after each mount of the rung: the read-only remount
    /// of the root where the plan asks for it, and its check. `Err` gives
    /// the step, the errno, and 1 where the remount passed and the root is
    /// still writable. Async-signal-safe.
    pub(crate) fn seal(&self) -> std::result::Result<(), (u8, Errno, u8)> {
        if !self.read_only {
            return Ok(());
        }
        let refused = |e| (NS_READ_ONLY_STEP, e, 0);
        let st = sys::statfs(&self.path).map_err(refused)?;
        sys::mount(&self.empty, &self.path, &self.empty, crate::ns_volume::remount_flags(st.f_flags))
            .map_err(refused)?;
        // Fail safe: a root that does not read as read-only stops the run.
        match sys::statfs(&self.path).map(|s| s.flag(sys::ST_RDONLY)) {
            Ok(Some(true)) => Ok(()),
            Ok(_) => Err((NS_READ_ONLY_STEP, sys::EROFS, 1)),
            Err(e) => Err(refused(e)),
        }
    }

    /// In the child, after the mounts: `pivot_root` into the root and the
    /// detach of the old one. The working directory and the root are then
    /// the root of the tree. Where the move is armed ([`RootMount::arm_move`])
    /// and `pivot_root` gives `EPERM` (a seccomp filter), the root mount
    /// moves onto `/` instead. `Err` gives the step, the errno and the
    /// index of a cover. Async-signal-safe.
    pub(crate) fn pivot(&self) -> std::result::Result<(), (u8, Errno, u8)> {
        sys::chdir(&self.path).map_err(|e| (NS_PIVOT_STEP, e, 0))?;
        // `pivot_root(".", ".")` stacks the old root on the new one; the
        // detach of "." then removes it, with each mount under it.
        match unsafe { sys::sys(sys::SYS_PIVOT_ROOT, [self.dot.ptr(), self.dot.ptr(), 0, 0, 0, 0]) } {
            Ok(_) => {}
            Err(e) if e == sys::EPERM => match &self.covers {
                Some(covers) => return self.move_root(covers),
                None => return Err((NS_PIVOT_STEP, e, 0)),
            },
            Err(e) => return Err((NS_PIVOT_STEP, e, 0)),
        }
        sys::umount_detach(&self.dot).map(drop).map_err(|e| (NS_OLD_ROOT_STEP, e, 0))
    }

    /// The change of root with no `pivot_root` (T-3864): the covers of the
    /// host's sysfs and proc (`ns_cover`), then the root mount (the working
    /// directory) moves onto `/` of the mount namespace, then
    /// `chroot(".")`. The old root stays under it, and `..` of the root
    /// mount ends at the root mount, as the old root is its mount point.
    /// Each step reports its own byte. Async-signal-safe.
    fn move_root(&self, covers: &crate::ns_cover::Covers) -> std::result::Result<(), (u8, Errno, u8)> {
        covers.apply()?;
        sys::mount(&self.dot, &self.slash, &self.empty, sys::MS_MOVE).map_err(|e| (NS_MOVE_STEP, e, 0))?;
        sys::chroot(&self.dot).map_err(|e| (NS_MOVE_CHROOT_STEP, e, 0))?;
        sys::chdir(&self.slash).map(drop).map_err(|e| (NS_MOVE_CHROOT_STEP, e, 1))
    }
}

/// The refusal of the read-only root, or `None` where `byte` is another
/// step. These steps never fall back: the payload does not run on a
/// writable root.
pub(crate) fn failure(byte: u8, errno: Errno, at: u8) -> Option<Error> {
    let failed = |what: &str| format!("{what} failed with {} ({})", errno.name(), errno.0);
    let text = match byte {
        NS_READ_ONLY_STEP if at == 1 => {
            "the read-only root of the plan: the root does not read as read-only after its read-only remount"
                .to_string()
        }
        NS_READ_ONLY_STEP => format!("the read-only root of the plan: {}", failed("remounting the root read-only")),
        NS_DEV_KEEP_STEP => format!("the read-only root of the plan: {}", failed(dev_part(at))),
        crate::ns_mask::NS_PROC_MASK_STEP => {
            let name =
                crate::ns_mask::PROC_READ_ONLY.iter().chain(crate::ns_mask::PROC_MASKED.iter()).nth(usize::from(at));
            failed(&format!("the mask of /proc/{} for a payload of uid 0 of the host", name.unwrap_or(&"?")))
        }
        NS_TMP_POINT_STEP => format!(
            "the /tmp of the image is not a directory, and the entry does not fall back to chroot: {}",
            failed("opening it with no link followed")
        ),
        _ => return None,
    };
    Some(Error::runtime(crate::errno_class(errno), format!("{text}; the payload did not run")))
}

/// The part of the tmpfs of `/dev` that the byte `at` of a refusal names
/// (`ns_devfs::DevFs::mount`).
fn dev_part(at: u8) -> &'static str {
    match at {
        1 => "opening /dev of the root with no link followed",
        2 => "mounting the tmpfs on /dev",
        3 => "making /dev/pts",
        4 => "mounting the tmpfs on /dev/shm",
        _ => "making the links of /dev",
    }
}

#[cfg(test)]
mod tests;
