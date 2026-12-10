//! The outcome of the `/proc` step of the namespace rung before the fork
//! ([`proc_outcome_of`]), and the refusal of a plan that requires a `/proc`
//! ([`crate::Plan::proc_required`]).
//!
//! The entry writes the banner before the fork, and [`crate::Child::proc`]
//! comes after the exec. A caller that names the outcome on its banner, or
//! that stops a run with no `/proc` before the banner, calls
//! [`proc_outcome_of`] first. It makes the choices of the rung for the
//! plan (the user namespace of `ns_user`, the PID namespace of
//! `ns_proc_mode`), mounts a fresh proc on the `/proc` of the image in a
//! short-lived child with those namespaces (`ns_proc_mode::probe`), and
//! applies the rule of the child ([`proc_rule`]).
//!
//! A prediction can differ from the real outcome: the host can change
//! between the probe and the fork, the probe makes no maps, no overlay
//! root and no confinement, and the bind of the host's `/proc` can fail in
//! the real child. So `Child::proc` stays the truth, and
//! [`crate::Plan::proc_required`] acts on the real outcome: the child stops
//! before the exec, and the entry gives a failure that names the cause. It
//! does not fall back to chroot, where the payload gets no `/proc` either.

use pod_core::Class;
use pod_hostprobe::sys::{self, CBuf, Errno};

use crate::ns_optional::{binds_host_proc, ns_proc_target};
use crate::ns_proc_mode::{Choice, Probe, caller_host_uid, choose, fresh_proc_refused, probe};
use crate::{Error, Plan, ProcOutcome, Result, RootDir};

/// The step byte of a plan that requires a `/proc` where the payload gets
/// none. It is not a setup step: the entry does not fall back to chroot.
pub const NS_PROC_REQUIRE_STEP: u8 = 80;

/// The outcome of the `/proc` step in the child, for the result of the
/// fresh proc `fresh` (`None`: no fresh try, [`crate::ProcMode::Bind`];
/// `Some(Err(e))`: the kernel refused it with `e`). `user`: a user
/// namespace owns the mount namespace of the rung; `pid`: the entry makes
/// a PID namespace; `host_proc`: the host's `/proc` can serve as a bind.
/// The bind itself is taken to work.
pub fn proc_rule(fresh: Option<std::result::Result<(), Errno>>, user: bool, pid: bool, host_proc: bool) -> ProcOutcome {
    let bound = |e: Errno| if host_proc { ProcOutcome::Bound } else { ProcOutcome::None(e) };
    match fresh {
        Some(Ok(())) => ProcOutcome::Fresh,
        None => bound(sys::EPERM),
        // With no user namespace the caller holds `CAP_SYS_ADMIN`.
        Some(Err(e)) if binds_host_proc(e, user, !user, pid) => bound(e),
        Some(Err(e)) => ProcOutcome::None(e),
    }
}

/// The predicted outcome of the `/proc` step of [`crate::spawn_namespace`]
/// for `plan` on `root`, before the banner and the fork. `None`: the probe
/// cannot tell. A probe child makes the namespaces of the rung and mounts
/// a fresh proc on the `/proc` of the image; the host sees nothing of it.
/// [`crate::Child::proc`] gives the real outcome after the exec.
pub fn proc_outcome_of(root: &RootDir, plan: &Plan) -> Option<ProcOutcome> {
    let Some(target) = ns_proc_target(&root.path).and_then(|t| CBuf::new(&t)) else {
        return Some(ProcOutcome::NotMade);
    };
    let euid = unsafe { sys::syscall6(sys::SYS_GETEUID, 0, 0, 0, 0, 0, 0) } as u32;
    // A range or a qemu of the plan gives the rung a user namespace at
    // once (`ns_user::spawn_own`).
    let user = crate::ns_range::applies(plan, euid) || plan.qemu.is_some();
    let caller_userns = crate::ns_overlay::caller_in_user_namespace();
    let host_proc = crate::ns_proc_bind::host_proc().is_ok();
    let form = |user: bool| {
        let userns = user || caller_userns;
        let choice = choose(plan.proc, plan.pid_namespace, userns, caller_host_uid(), || fresh_proc_refused(user));
        let (pid, fresh) = match choice {
            Choice::AsPlan => (plan.pid_namespace, true),
            Choice::DropPid => (false, true),
            Choice::BindOnly => (false, false),
        };
        let fresh = if fresh { Some(probe(user, pid, &target)) } else { None };
        (fresh, userns, pid)
    };
    let (mut fresh, mut userns, mut pid) = form(user);
    // The rung tries again in a user namespace where it cannot make its
    // namespaces in the one of the caller.
    if fresh == Some(Probe::Setup) && !user {
        (fresh, userns, pid) = form(true);
    }
    let fresh = match fresh {
        None => None,
        Some(Probe::Mounted) => Some(Ok(())),
        Some(Probe::Refused(e)) => Some(Err(e)),
        Some(Probe::Setup | Probe::Unknown) => return None,
    };
    Some(proc_rule(fresh, userns, pid, host_proc))
}

/// In the child, after the `/proc` step of a plan that requires a `/proc`:
/// the step, the errno and the cause (0: the step failed; 1: the image
/// has no `/proc` directory) where the payload gets none. No allocation.
pub(crate) fn require(proc: ProcOutcome) -> std::result::Result<(), (u8, Errno, u8)> {
    match proc {
        ProcOutcome::Fresh | ProcOutcome::Bound => Ok(()),
        ProcOutcome::None(e) => Err((NS_PROC_REQUIRE_STEP, e, 0)),
        ProcOutcome::NotMade => Err((NS_PROC_REQUIRE_STEP, sys::ENOENT, 1)),
    }
}

/// The refusal of a plan that requires a `/proc`, or `None` where `byte`
/// is another step.
pub(crate) fn failure(byte: u8, errno: Errno, at: u8) -> Option<Error> {
    if byte != NS_PROC_REQUIRE_STEP {
        return None;
    }
    let why = match at {
        1 => "the image has no /proc directory".to_string(),
        _ => format!("the /proc step failed with {} ({})", errno.name(), errno.0),
    };
    Some(Error::runtime(
        Class::Unsupported,
        format!(
            "the plan requires a /proc, and the namespace rung gives the payload none: {why}; the payload did not run"
        ),
    ))
}

/// The refusal of the fallback to chroot for a plan that requires a
/// `/proc`: the chroot rung mounts none.
pub(crate) fn refuse_fallback(plan: &Plan, cause: &str) -> Result<()> {
    if !plan.proc_required {
        return Ok(());
    }
    Err(Error::runtime(
        Class::Unsupported,
        format!("the plan requires a /proc, which needs the namespace rung, and {cause}"),
    ))
}

#[cfg(test)]
mod tests;
