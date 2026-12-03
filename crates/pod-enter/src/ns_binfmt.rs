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
//! A caller in the initial user namespace (a host root) gets a user
//! namespace of the rung for the registration: a registration in the
//! initial one changes the whole machine. A join of a run registers
//! nothing: it joins the user namespace of the run, whose instance holds
//! the registration of the run. Each other entry refuses the plan, and the
//! namespace rung does not fall back to chroot with it: a foreign payload
//! never runs with no interpreter.

use std::path::PathBuf;

use pod_core::Class;
use pod_hostprobe::binfmt::SELF_HEADER;
use pod_hostprobe::sys::Errno;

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

/// The registration of the qemu of `plan`, built before the fork, as
/// `PRODUCT-qemu-NAME` (for example `podvm-qemu-riscv64`). Err where the
/// architecture is the one of this process (each exec of the payload would
/// go to qemu), or the interpreter is not an absolute path of a file.
pub(crate) fn prepare(plan: &Plan) -> Result<Option<Prepared>> {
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
pub(crate) fn apply(p: &Prepared) -> std::result::Result<(), (u8, Errno, u8)> {
    p.apply().map_err(|(step, e)| (NS_BINFMT_STEP, e, STEPS.iter().position(|s| *s == step).unwrap_or(0) as u8))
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
    let text = match ns {
        Some(NsEntry::Own(m)) => m.binfmt.as_ref().map(|p| p.refusal((step, errno))),
        _ => None,
    }
    .unwrap_or_else(|| format!("the registration in binfmt_misc: {} ({})", errno.name(), errno.0));
    let class = if errno.0 == 0 { Class::Unavailable } else { crate::errno_class(errno) };
    Some(Error::runtime(class, format!("the qemu of the plan: {text}; the payload did not run")))
}

#[cfg(test)]
mod tests;
