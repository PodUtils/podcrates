//! The qemu-user of a foreign image on the namespace rung
//! (PodUtils/podvm#719, ask 3): the child registers it in the
//! `binfmt_misc` instance of its user namespace ([`crate::binfmt::register`])
//! after the user namespace and the private remount of `/`, and before the
//! root mount and the pivot. The registration has the flag `F`, so the
//! kernel opens the interpreter at the registration, in the root of the
//! host, and holds it: the image needs no qemu, and each exec of a foreign
//! ELF file of the payload goes to it. The payload runs in that user
//! namespace or in one nested under it (`ns_lock`), so the kernel finds
//! the registration; the host's instance gets none.
//!
//! The kernel removes each entry of an instance with the last mount of the
//! instance (`bm_evict_inode` of `fs/binfmt_misc.c`), and the pivot
//! detaches the mount on the host's path. So after the proc of the tree,
//! the child mounts the instance read-only on `/proc/sys/fs/binfmt_misc` of
//! the tree and reads the registration back through it ([`hold`]). Where a
//! bind of the host's `/proc` carried the mount of the instance into the
//! tree already, the child remounts that one read-only. A tree with no proc
//! stops the payload: a foreign program would get `ENOEXEC`.
//!
//! A caller in the initial user namespace (a host root) gets a user
//! namespace of the rung for the registration: a registration in the
//! initial one changes the whole machine. A join of a run registers
//! nothing: it joins the user namespace of the run, whose instance holds
//! the registration of the run. Each other entry refuses the plan, and the
//! namespace rung does not fall back to chroot with it: a foreign payload
//! never runs with no interpreter.

use std::path::PathBuf;

use pod_core::Class;
use pod_hostprobe::binfmt::{BINFMT_DIR, SELF_HEADER};
use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::binfmt::arch::Arch;
use crate::binfmt::register::{Prepared, Step};
use crate::entry::NsEntry;
use crate::{Error, Plan, Result};

/// The step byte of a refused registration. The byte `at` of the report
/// is the [`Step`] of [`crate::binfmt::register`].
pub const NS_BINFMT_STEP: u8 = 73;

/// The qemu-user of a foreign image ([`Plan::qemu`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qemu {
    /// The architecture of the image: a row of
    /// [`crate::binfmt::arch::ARCHES`] ([`crate::binfmt::by_name`]).
    pub arch: Arch,
    /// The absolute host path of a static qemu-user for `arch`. The
    /// kernel opens it in the root of the host, before the pivot.
    pub interpreter: PathBuf,
}

/// The order of [`Step`], for the byte `at` of a report.
const STEPS: [Step; 5] = [Step::Mount, Step::Open, Step::Write, Step::ReadBack, Step::NotTaken];

/// The byte `at` of a refused mount of the instance in the tree ([`hold`]).
const HOLD: u8 = STEPS.len() as u8;

/// The byte `at` where `/proc` of the tree is not a proc (errno 0).
const NO_PROC: u8 = HOLD + 1;

/// The path of the instance under `/proc`.
const UNDER_PROC: &str = "sys/fs/binfmt_misc";

/// The qemu of a plan on the namespace rung, built before the fork: the
/// registration, and the paths of the mount that holds its instance in the
/// tree after the pivot ([`hold`]).
pub(crate) struct NsQemu {
    prepared: Prepared,
    /// `/proc` of the tree.
    proc: CBuf,
    /// [`UNDER_PROC`], and the registration file in it.
    dir: CBuf,
    entry: CBuf,
    fstype: CBuf,
    empty: CBuf,
}

impl std::fmt::Debug for NsQemu {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.prepared.fmt(f)
    }
}

impl std::ops::Deref for NsQemu {
    type Target = Prepared;
    fn deref(&self) -> &Prepared {
        &self.prepared
    }
}

/// The registration of the qemu of `plan` for the tree at `root`, built
/// before the fork, as `PRODUCT-qemu-NAME` (for example
/// `podvm-qemu-riscv64`). Err where the architecture is the one of this
/// process (each exec of the payload would go to qemu), or the interpreter
/// is not an absolute path of a file.
pub(crate) fn prepare(plan: &Plan, root: &str) -> Result<Option<NsQemu>> {
    let Some(prepared) = prepare_registration(plan)? else { return Ok(None) };
    let c = |s: String| CBuf::new(&s).ok_or_else(|| Error::runtime(Class::Usage, format!("{s:?} contains a NUL byte")));
    Ok(Some(NsQemu {
        proc: c(format!("{}/proc", root.trim_end_matches('/')))?,
        dir: c(UNDER_PROC.to_string())?,
        entry: c(format!("{UNDER_PROC}/{}", prepared.name()))?,
        fstype: c("binfmt_misc".to_string())?,
        empty: sys::cempty(),
        prepared,
    }))
}

fn prepare_registration(plan: &Plan) -> Result<Option<Prepared>> {
    let Some(q) = &plan.qemu else { return Ok(None) };
    let refuse = |why: String| Error::runtime(Class::Usage, format!("the qemu of the plan for {}: {why}", q.arch.oci));
    if q.arch.selects(&SELF_HEADER) {
        return Err(refuse(
            "it is the architecture of this process, and a registration would give each exec of the payload to the \
             interpreter"
                .to_string(),
        ));
    }
    let path = &q.interpreter;
    if !path.is_absolute() {
        return Err(refuse(format!("the interpreter {} is not an absolute path", path.display())));
    }
    match std::fs::metadata(path) {
        Ok(m) if m.is_file() => {}
        Ok(_) => return Err(refuse(format!("the interpreter {} is not a regular file", path.display()))),
        Err(e) => return Err(refuse(format!("the interpreter {}: {e}", path.display()))),
    }
    let prefix = format!("{}-qemu-", plan.names.product);
    Prepared::new(&q.arch, path, &prefix).map(Some).map_err(refuse)
}

/// In the child: the registration. Async-signal-safe ([`Prepared::apply`]).
pub(crate) fn apply(q: &NsQemu) -> std::result::Result<(), (u8, Errno, u8)> {
    q.prepared
        .apply()
        .map_err(|(step, e)| (NS_BINFMT_STEP, e, STEPS.iter().position(|s| *s == step).unwrap_or(0) as u8))
}

/// In the child, after the proc of the tree and before the pivot: a
/// read-only mount of the instance of this user namespace on
/// `/proc/sys/fs/binfmt_misc` of the tree, so that the instance and its
/// registration live after the pivot. No allocation: async-signal-safe.
pub(crate) fn hold(q: &NsQemu) -> std::result::Result<(), (u8, Errno, u8)> {
    let refused = |e| (NS_BINFMT_STEP, e, HOLD);
    let dir = sys::O_PATH | sys::O_DIRECTORY | sys::O_NOFOLLOW | sys::O_CLOEXEC;
    let pfd = sys::open(&q.proc, dir, 0).map_err(refused)?;
    let out = match sys::fstatfs(pfd) {
        Ok(fs) if fs.f_type == sys::PROC_SUPER_MAGIC => hold_in(q, pfd).map_err(refused),
        Ok(_) => Err((NS_BINFMT_STEP, Errno(0), NO_PROC)),
        Err(e) => Err(refused(e)),
    };
    let _ = sys::close(pfd);
    out
}

/// [`hold`] in the proc of the descriptor `pfd`.
fn hold_in(q: &NsQemu, pfd: i64) -> std::result::Result<(), Errno> {
    let fd = sys::openat(pfd, &q.dir, sys::O_PATH | sys::O_DIRECTORY | sys::O_CLOEXEC, 0)?;
    let flags = sys::MS_RDONLY | sys::MS_NOSUID | sys::MS_NODEV | sys::MS_NOEXEC;
    let mounted = match crate::ns_dev_bind::mount_data_on_fd(&q.fstype, fd, &q.fstype, flags, 0) {
        // The instance is the top mount already: a bind of the host's
        // `/proc` (`ns_proc_bind`) carried the mount of the registration.
        Err(sys::EBUSY) => {
            crate::ns_dev_bind::mount_on_fd(&q.empty, fd, sys::MS_REMOUNT | sys::MS_BIND | flags, &q.empty)
        }
        r => r,
    };
    let _ = sys::close(fd);
    mounted?;
    // The registration through the mount of the tree.
    let entry = sys::openat(pfd, &q.entry, sys::O_RDONLY | sys::O_CLOEXEC, 0)?;
    sys::close(entry).map(|_| ())
}

/// A plan with a qemu enters only a mount namespace of its own, or joins
/// a run. A chroot or the entry with no chroot has no user namespace of
/// its own for the registration.
pub(crate) fn refuse_without_namespace(plan: &Plan, ns: Option<&NsEntry<'_>>, entry: &str) -> Result<()> {
    match &plan.qemu {
        Some(q) if !matches!(ns, Some(NsEntry::Join(..))) => Err(Error::runtime(
            Class::Unsupported,
            format!(
                "the qemu of the plan for {} needs the namespace rung; {entry} has no user namespace of its own for \
                 its registration",
                q.arch.oci
            ),
        )),
        _ => Ok(()),
    }
}

/// The refusal of the fallback of the namespace rung to chroot, with its
/// cause.
pub(crate) fn refuse_fallback(plan: &Plan, cause: &str) -> Result<()> {
    match &plan.qemu {
        Some(q) => Err(Error::runtime(
            Class::Unsupported,
            format!("the qemu of the plan for {} needs the namespace rung, and {cause}", q.arch.oci),
        )),
        None => Ok(()),
    }
}

/// The error of a refused registration, with the words of its step.
pub(crate) fn failure(ns: Option<NsEntry<'_>>, byte: u8, errno: Errno, at: u8) -> Option<Error> {
    if byte != NS_BINFMT_STEP {
        return None;
    }
    let step = STEPS.get(usize::from(at)).copied().unwrap_or(Step::Mount);
    let text = match (ns, at) {
        (_, HOLD) => Some(format!(
            "the mount of the instance on {BINFMT_DIR} of the tree, which holds the registration after the pivot: {}",
            errno.name()
        )),
        (_, NO_PROC) => Some(format!(
            "/proc of the tree is not a proc, so no mount on {BINFMT_DIR} holds the registration after the pivot"
        )),
        (Some(NsEntry::Own(m)), _) => m.binfmt.as_ref().map(|p| p.refusal((step, errno))),
        _ => None,
    }
    .unwrap_or_else(|| format!("the registration in binfmt_misc: {} ({})", errno.name(), errno.0));
    let class = if errno.0 == 0 { Class::Unavailable } else { crate::errno_class(errno) };
    Some(Error::runtime(class, format!("the qemu of the plan: {text}; the payload did not run")))
}

#[cfg(test)]
mod tests;
