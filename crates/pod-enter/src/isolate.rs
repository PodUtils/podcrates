//! The isolation of the payload (PodUtils/podvm#828): a network namespace
//! with `lo` alone ([`Net::Loopback`]), an IPC namespace ([`Plan::ipc`])
//! and a seccomp deny filter with no Landlock ([`Plan::seccomp`]).
//!
//! The child of the namespace rung makes the network and the IPC namespaces
//! after its mount namespace (`ns_own`): a refusal of `unshare(CLONE_NEWNS)`
//! then still calls for the user namespace of the rung (`ns_user`), and
//! that user namespace owns the new namespaces. An abstract Unix socket
//! belongs to the network namespace, so the payload reaches no abstract
//! socket of the host either. A join of a run enters the network and the
//! IPC namespaces of the run in its one `setns` (`ns_join`). A refusal of
//! each step stops the entry: the chroot rung has no such namespace, and
//! the payload never runs in the network or the IPC of the host instead.
//!
//! The filter goes in on each entry, after the nested user namespace of
//! the payload (`ns_lock`, which the list refuses) and before the
//! capability sets and the change of the ids (`caps::apply`). There the
//! child holds `CAP_SYS_ADMIN` in its user namespace on the namespace
//! rung, so the kernel takes the filter with no `no_new_privs`: it stays
//! across the `execve` of a set-uid file of the image (`sudo`). Where the
//! plan sets `no_new_privs` (or a confinement, which sets it), the child
//! sets it first, so an entry with no capability takes the filter too. A
//! refused filter stops the payload with the call and its errno.

use pod_core::Class;
use pod_hostprobe::sys::{self, Errno, SockFilter};

use crate::entry::NsEntry;
use crate::{Error, Plan, Result};

/// The step bytes of the namespace rung: `unshare(CLONE_NEWNET)`, `lo` up,
/// `unshare(CLONE_NEWIPC)`.
pub const NS_NET_STEP: u8 = 81;
pub const NS_LO_STEP: u8 = 82;
pub const NS_IPC_STEP: u8 = 83;
/// The step byte of a refused filter; the byte after it is 0 for
/// `seccomp(2)` and 1 for the `no_new_privs` before it.
pub(crate) const SECCOMP_STEP: u8 = 84;

/// The network of the payload ([`Plan::net`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Net {
    /// The network namespace of the caller: each address and each abstract
    /// socket of the host.
    #[default]
    Host,
    /// A network namespace of its own on the namespace rung, with `lo` up
    /// and no other interface (`--network none`). Each other entry refuses
    /// it, and the namespace rung does not fall back to chroot with it.
    Loopback,
}

/// The network of a payload that started ([`Isolation::net`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetOutcome {
    /// The network namespace of the caller.
    Host,
    /// A network namespace of its own with `lo` alone.
    Loopback,
    /// The network namespace of the run that a join entered.
    Joined,
}

impl NetOutcome {
    /// `host`, `none` (docker's word for `lo` alone) or `joined`.
    pub fn word(self) -> &'static str {
        match self {
            NetOutcome::Host => "host",
            NetOutcome::Loopback => "none",
            NetOutcome::Joined => "joined",
        }
    }
}

/// The IPC namespace of a payload that started ([`Isolation::ipc`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcOutcome {
    /// The IPC namespace of the caller.
    Host,
    /// An IPC namespace of its own.
    Private,
    /// The IPC namespace of the run that a join entered.
    Joined,
}

impl IpcOutcome {
    /// `host`, `private` or `joined`.
    pub fn word(self) -> &'static str {
        match self {
            IpcOutcome::Host => "host",
            IpcOutcome::Private => "private",
            IpcOutcome::Joined => "joined",
        }
    }
}

/// What the entry gave the payload for its isolation ([`crate::Child::isolation`]).
/// Each part that the plan asks for holds, or the payload did not start:
/// a refusal is an error of the entry that names the call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Isolation {
    pub net: NetOutcome,
    pub ipc: IpcOutcome,
    /// The deny filter of [`Plan::seccomp`] is in the payload. False: the
    /// plan has none (the opt-out of the caller).
    pub seccomp: bool,
}

impl Isolation {
    /// The word of the filter: `on` or `off`.
    pub fn seccomp_word(&self) -> &'static str {
        if self.seccomp { "on" } else { "off" }
    }
}

impl std::fmt::Display for Isolation {
    /// `net none, ipc private, seccomp on`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "net {}, ipc {}, seccomp {}", self.net.word(), self.ipc.word(), self.seccomp_word())
    }
}

/// The isolation that the namespace rung of its own gives `plan`, before
/// the banner: each part that the plan asks for holds where the payload
/// starts. A join gives `joined` where the run has the namespace.
pub fn isolation_of(plan: &Plan) -> Isolation {
    let net = if plan.net == Net::Loopback { NetOutcome::Loopback } else { NetOutcome::Host };
    let ipc = if plan.ipc { IpcOutcome::Private } else { IpcOutcome::Host };
    Isolation { net, ipc, seccomp: plan.seccomp.is_some() }
}

/// The isolation of one entry, decided before the fork.
pub(crate) struct Prepared {
    pub(crate) outcome: Isolation,
    /// The child of the namespace rung makes a network namespace.
    pub(crate) net: bool,
    /// The child of the namespace rung makes an IPC namespace.
    pub(crate) ipc: bool,
    filter: Option<Vec<SockFilter>>,
    no_new_privs_first: bool,
}

/// The isolation of `plan` on the entry `ns` (`entry` names an entry with
/// no mount namespace of its own). A plan with a network or an IPC
/// namespace is refused on an entry with none, and on a join of a run that
/// has none: the payload never shares them with the host instead.
pub(crate) fn prepare(plan: &Plan, ns: Option<&NsEntry<'_>>, entry: Option<&str>) -> Result<Prepared> {
    let filter = plan.seccomp.as_deref().map(pod_confine::deny::program).transpose()?;
    let no_new_privs_first = plan.no_new_privs || plan.confine.is_some();
    let mut outcome = isolation_of(plan);
    let own = matches!(ns, Some(NsEntry::Own(_)));
    if let Some(NsEntry::Join(j, _)) = ns {
        let refuse = |what: &str| {
            Error::runtime(
                Class::Unsupported,
                format!(
                    "the {what} namespace of the plan: the run shares the {what} namespace of the caller, so a join \
                     would run in it"
                ),
            )
        };
        outcome.net = match (j.net, plan.net) {
            (true, _) => NetOutcome::Joined,
            (false, Net::Host) => NetOutcome::Host,
            (false, Net::Loopback) => return Err(refuse("network")),
        };
        outcome.ipc = match (j.ipc, plan.ipc) {
            (true, _) => IpcOutcome::Joined,
            (false, false) => IpcOutcome::Host,
            (false, true) => return Err(refuse("IPC")),
        };
    } else if let Some(entry) = entry {
        refuse_without(plan, &format!("{entry} has none of its own"))?;
    }
    let (net, ipc) = (own && plan.net == Net::Loopback, own && plan.ipc);
    Ok(Prepared { outcome, net, ipc, filter, no_new_privs_first })
}

/// Refuse a plan with a network or an IPC namespace: `why` says why the
/// entry has none.
fn refuse_without(plan: &Plan, why: &str) -> Result<()> {
    let what = match (plan.net, plan.ipc) {
        (Net::Loopback, _) => "the network namespace of the plan",
        (Net::Host, true) => "the IPC namespace of the plan",
        (Net::Host, false) => return Ok(()),
    };
    Err(Error::runtime(Class::Unsupported, format!("{what} needs the namespace rung, and {why}")))
}

/// The fallback of the namespace rung to chroot: refused for a plan with a
/// network or an IPC namespace. `cause` is the refusal of the rung.
pub(crate) fn refuse_fallback(plan: &Plan, cause: &str) -> Result<()> {
    refuse_without(plan, cause)
}

/// The fallback of a refused join to a namespace rung of its own: refused
/// where the run has a network (`net`) or an IPC (`ipc`) namespace that is
/// not the caller's and the plan does not ask for one. The fallback cannot
/// enter the namespace of the run, so the payload would run in the network
/// or the IPC of the caller. `cause` is the refusal of the join.
pub(crate) fn refuse_join_fallback(plan: &Plan, net: bool, ipc: bool, cause: &str) -> Result<()> {
    let what = match (net && plan.net == Net::Host, ipc && !plan.ipc) {
        (true, _) => "network",
        (false, true) => "IPC",
        (false, false) => return Ok(()),
    };
    Err(Error::runtime(
        Class::Unsupported,
        format!(
            "the join of a run with a {what} namespace of its own was refused at {cause}; a mount namespace of its \
             own would run the payload in the {what} namespace of the caller"
        ),
    ))
}

impl Prepared {
    /// In the child, after the private remount of the mount namespace of
    /// the rung: the network namespace with `lo` up, then the IPC
    /// namespace. Async-signal-safe.
    pub(crate) fn enter(&self) -> std::result::Result<(), (u8, Errno)> {
        if self.net {
            sys::unshare(sys::CLONE_NEWNET).map_err(|e| (NS_NET_STEP, e))?;
            pod_hostprobe::wire::loopback_up().map_err(|e| (NS_LO_STEP, e))?;
        }
        if self.ipc {
            sys::unshare(sys::CLONE_NEWIPC).map_err(|e| (NS_IPC_STEP, e))?;
        }
        Ok(())
    }

    /// In the child, before the capability sets and the change of the ids:
    /// `no_new_privs` where the plan sets it, then the filter. `Err` gives
    /// the step, the errno and the call. Async-signal-safe.
    pub(crate) fn install(&self) -> std::result::Result<(), (u8, Errno, u8)> {
        let Some(filter) = &self.filter else { return Ok(()) };
        if self.no_new_privs_first {
            sys::set_no_new_privs().map_err(|e| (SECCOMP_STEP, e, 1))?;
        }
        sys::seccomp_set_filter(filter, 0).map(drop).map_err(|e| (SECCOMP_STEP, e, 0))
    }
}

/// The name of a step of the namespace rung, for [`crate::ns_setup_step`].
pub(crate) fn step_name(byte: u8) -> Option<&'static str> {
    match byte {
        NS_NET_STEP => Some("unshare(CLONE_NEWNET)"),
        NS_LO_STEP => Some("bringing lo of the network namespace up (SIOCSIFFLAGS)"),
        NS_IPC_STEP => Some("unshare(CLONE_NEWIPC)"),
        _ => None,
    }
}

/// The error of a refused filter, or `None` for another step.
pub(crate) fn failure(step: u8, errno: Errno, at: u8) -> Option<Error> {
    if step != SECCOMP_STEP {
        return None;
    }
    let call = if at == 1 { "prctl(PR_SET_NO_NEW_PRIVS)" } else { "seccomp(SECCOMP_SET_MODE_FILTER)" };
    let hint = if errno == sys::EACCES {
        "; the child holds no CAP_SYS_ADMIN in its user namespace and the plan sets no no_new_privs"
    } else {
        ""
    };
    let text = format!(
        "the payload could not be started: the seccomp filter of the plan: {call}: {} ({}){hint}",
        errno.name(),
        errno.0
    );
    Some(Error::runtime(crate::errno_class(errno), text))
}

#[cfg(test)]
mod tests;
