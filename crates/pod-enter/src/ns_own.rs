//! The steps of the child on the namespace rung with a mount namespace of
//! its own ([`crate::entry::NsEntry::Own`]), from the user namespace of the
//! rung to the change of root (`ns_root`). The order: the user namespace
//! where the rung needs one (`ns_user`), the mount namespace with `/`
//! private, the network and the IPC namespaces of the plan (`isolate`),
//! the registration of the qemu of a foreign image
//! (`ns_binfmt`), the root mount (the overlay, or a bind of the root onto
//! itself, and the tmpfs of `/dev` of a read-only root), the tmpfs on
//! `/tmp`, the optional mounts, the mount of the instance of the qemu on
//! the proc of the tree (`ns_binfmt`), the masks of `/proc` for a payload of kuid
//! 0, the tmpfs mounts and the volumes of the plan, the host name, the
//! read-only remount of the root, and the pivot (or the move of the root
//! mount onto `/`, `ns_root`). The nested user namespace
//! of the payload comes after it (`ns_lock`).

use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::entry::NsMount;
use crate::ns_root::RootMount;
use crate::ns_volume::Volumes;

/// What the child needs for the steps, built before the fork.
pub(crate) struct OwnSteps<'a> {
    pub(crate) m: &'a NsMount,
    pub(crate) root: RootMount,
    pub(crate) volumes: &'a Volumes,
    pub(crate) hostname: Option<&'a CBuf>,
    pub(crate) hostname_len: usize,
    /// The clone of the child made the user namespace (`ns_pid`).
    pub(crate) cloned_user: bool,
    /// The network and the IPC namespaces of the plan (`isolate`).
    pub(crate) isolate: Option<&'a crate::isolate::Prepared>,
    pub(crate) root_fd: i64,
    /// The write end of the outcome pipe of the proc step, or -1.
    pub(crate) outcome_fd: i64,
    pub(crate) rootpath: &'a CBuf,
    pub(crate) empty: CBuf,
    pub(crate) slash: CBuf,
    pub(crate) tmpfs: CBuf,
}

impl<'a> OwnSteps<'a> {
    /// The steps of `m` for the root `root`.
    pub(crate) fn new(m: &'a NsMount, mut root: RootMount, volumes: &'a Volumes, rootpath: &'a CBuf) -> OwnSteps<'a> {
        // The move of the root mount where `pivot_root` gives `EPERM`.
        root.arm_move(m);
        let lit = |s: &str| CBuf::new(s).expect("a literal");
        OwnSteps {
            m,
            root,
            volumes,
            hostname: None,
            hostname_len: 0,
            cloned_user: false,
            isolate: None,
            root_fd: -1,
            outcome_fd: -1,
            rootpath,
            empty: sys::cempty(),
            slash: lit("/"),
            tmpfs: lit("tmpfs"),
        }
    }

    /// In the child: each step to the pivot. `Err` gives the step, the
    /// errno and the index of a volume or a tmpfs. `pipes` go to the
    /// parent where it writes the maps of the user namespace.
    /// Async-signal-safe.
    pub(crate) fn run(&self, pipes: &crate::ns_lock::Pipes) -> std::result::Result<(), (u8, Errno, u8)> {
        let m = self.m;
        let one = |(step, e): (u8, Errno)| (step, e, 0);
        // A user namespace first, where the rung needs one (`ns_user`).
        if let Some(u) = &m.user {
            crate::ns_user::enter_with(u, self.cloned_user, pipes).map_err(one)?;
        }
        // The lower layer of an overlay is the working directory: the
        // unshare moves it into the new namespace, and a descriptor of the
        // old one does not mount there.
        if m.overlay.is_some() {
            sys::fchdir(self.root_fd).map_err(|e| (crate::ns_overlay::NS_OVERLAY_STEP, e, 0))?;
        }
        sys::unshare(sys::CLONE_NEWNS).map_err(|e| (7, e, 0))?;
        // `/` private and recursive, so that no mount reaches the host.
        sys::mount(&self.empty, &self.slash, &self.empty, sys::MS_REC | sys::MS_PRIVATE).map_err(|e| (8, e, 0))?;
        // The network and the IPC namespaces of the plan, in the user
        // namespace of the rung (`isolate`).
        if let Some(i) = self.isolate {
            i.enter().map_err(one)?;
        }
        // The qemu of a foreign image (`ns_binfmt`): in the user namespace,
        // before the pivot, so that the kernel opens it in the host's root.
        if let Some(p) = &m.binfmt {
            crate::ns_binfmt::apply(p)?;
        }
        // The root mount, before each mount under it.
        if let Some(o) = &m.overlay {
            crate::ns_overlay::mount(o, self.rootpath, m.user.is_some()).map_err(one)?;
        }
        self.root.bind(m.overlay.is_some())?;
        // `/tmp` of the image: made where it is missing, with no link
        // followed, so the image cannot send the rung to chroot (T-1637).
        let tmp = crate::ns_devfs::point_dir(&m.tmp_target).map_err(|e| (crate::ns_root::NS_TMP_POINT_STEP, e, 0))?;
        let mounted = crate::ns_dev_bind::mount_data_on_fd(&self.tmpfs, tmp, &self.tmpfs, 0, 0);
        let _ = sys::close(tmp);
        mounted.map_err(|e| (9, e, 0))?;
        // `/proc`, `/dev/pts` and the host's devices: a refused one writes
        // one line and the rung goes on.
        let proc = crate::ns_optional::mount_each(m);
        crate::proc_outcome::send(self.outcome_fd, proc);
        if m.proc_required {
            crate::proc_predict::require(proc)?;
        }
        // The instance of the qemu in the tree, so that the detach of the
        // old root does not end it (`ns_binfmt`).
        if let Some(q) = &m.binfmt {
            crate::ns_binfmt::hold(q)?;
        }
        self.root.after_optional(m.userns())?;
        // The volumes of the plan, after each mount of the rung: a refused
        // one stops the payload (`ns_volume`).
        crate::ns_volume::bind_each(self.volumes, m.userns())?;
        if let Some(name) = self.hostname {
            crate::uts::enter(name, self.hostname_len).map_err(one)?;
        }
        self.root.seal()?;
        self.root.pivot()
    }
}
