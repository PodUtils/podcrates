//! What a rung isolates on this host, read from the rows of a finished run
//! (PodUtils/podcrates#320, ask 4).
//!
//! [`Isolation`] is the answer of a host: what the rung can open here. It
//! is not [`crate::select::Opened`], which is what one entry did open. A
//! consumer compares the two, or prints this answer in its banner and in
//! `doctor --json`, so both read one source.
//!
//! The function [`of_rows`] runs no probe. The namespace rung reads these
//! rows:
//!
//! - `user`: [`User::Range`] where the user namespace can be made and the
//!   caller has a usable range of subordinate ids (root, or both map
//!   tools); [`User::Identity`] where the user namespace can be made and
//!   maps the caller only; else [`User::None`].
//! - `pid`: true where a fresh `/proc` mounts in a new PID namespace. An
//!   entry never opens a PID namespace with the bind of the host's
//!   `/proc`: that shows the processes of another namespace.
//! - `proc`: [`ProcForm::Fresh`] where a fresh mount works, with or
//!   without a PID namespace; [`ProcForm::Bound`] where only the bind of
//!   the host's `/proc` works (the answer then has `pid` false);
//!   else [`ProcForm::None`].
//! - `net`: [`Net::Private`] where the row `netns wire` is `ok` (a TUN or a
//!   veth pair works in a new network namespace of a new user namespace),
//!   else [`Net::Shared`]. A run with no such row falls back to the row
//!   `open(/dev/net/tun, O_RDWR)`.
//!
//! A rung that is a guest (a machine, a container of incus, `runsc`,
//! `rungvx`, `uml`) has a kernel of its own, so it isolates all four. The rungs
//! `chroot`, `userland`, `supervise` and `interpose` isolate none.

use crate::Findings;
use crate::ladder;
use crate::probes::{NETNS_WIRE, PROC_BIND, PROC_USER_NS, PROC_USER_PID, USERNS_LEG};
use crate::select::Rung;
use crate::verdict::Verdict;

/// The kind of user isolation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(feature = "report", serde(rename_all = "snake_case"))]
pub enum User {
    /// The payload keeps the user of the caller.
    None,
    /// A user namespace that maps the caller to one id.
    Identity,
    /// A user namespace with a range of ids.
    Range,
}

/// The form of the `/proc` of the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(feature = "report", serde(rename_all = "snake_case"))]
pub enum ProcForm {
    /// A procfs of its own.
    Fresh,
    /// The `/proc` of the host, bound.
    Bound,
    /// No `/proc`.
    None,
}

/// The network of the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(feature = "report", serde(rename_all = "snake_case"))]
pub enum Net {
    /// The network of the host.
    Shared,
    /// A network of its own, with a wire (`tun` or `veth`).
    Private,
}

/// What a rung isolates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "report", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(any(test, feature = "schema"), derive(schemars::JsonSchema))]
#[cfg_attr(feature = "report", serde(deny_unknown_fields))]
pub struct Isolation {
    pub user: User,
    pub pid: bool,
    pub proc: ProcForm,
    pub net: Net,
}

impl Isolation {
    /// A rung that isolates nothing.
    pub const NONE: Isolation = Isolation { user: User::None, pid: false, proc: ProcForm::None, net: Net::Shared };

    /// A guest: the kernel of its own isolates each of the four.
    pub const GUEST: Isolation = Isolation { user: User::Range, pid: true, proc: ProcForm::Fresh, net: Net::Private };
}

fn ok(f: &Findings, name: &str) -> bool {
    f.get(name).is_some_and(|o| o.verdict == Verdict::Ok)
}

/// A caller that can write a range: root, or the two map tools exist.
fn can_map_range(f: &Findings) -> bool {
    let Some(row) = f.get("subid(caller)").filter(|o| o.verdict == Verdict::Ok) else { return false };
    if row.value("usable") != Some("1") {
        return false;
    }
    let tool = |name| f.get(name).and_then(|o| o.value("state")).is_some_and(|s| s != "missing");
    row.value("uid") == Some("0") || (tool("newuidmap") && tool("newgidmap"))
}

fn user_of(f: &Findings) -> User {
    if !ok(f, USERNS_LEG) && !ok(f, "unshare(CLONE_NEWUSER)") {
        User::None
    } else if can_map_range(f) {
        User::Range
    } else {
        User::Identity
    }
}

/// A private network needs a wire. The row `netns wire` tries the TUN and
/// the veth pair in a new namespace; a run without it (an older probe) has
/// only the row of `/dev/net/tun`.
fn net_of(f: &Findings) -> Net {
    let wire = match f.get(NETNS_WIRE) {
        Some(row) => row.verdict == Verdict::Ok,
        None => ok(f, crate::machine::TUN_LEG),
    };
    if wire { Net::Private } else { Net::Shared }
}

/// What the namespace rung isolates, by the rows of `f`.
fn namespace(f: &Findings) -> Isolation {
    let pid = ok(f, PROC_USER_PID);
    let proc = if pid || ok(f, PROC_USER_NS) {
        ProcForm::Fresh
    } else if ok(f, PROC_BIND) {
        ProcForm::Bound
    } else {
        ProcForm::None
    };
    Isolation { user: user_of(f), pid, proc, net: net_of(f) }
}

/// What `rung` isolates on the host of `f`.
pub fn of_rows(f: &Findings, rung: Rung) -> Isolation {
    match rung {
        Rung::Namespace => namespace(f),
        Rung::Supervise | Rung::Chroot | Rung::Userland | Rung::Interpose | Rung::Unsupported => Isolation::NONE,
    }
}

/// What a rung of the ladder isolates on the host of `f`.
pub fn of_ladder_rung(f: &Findings, rung: ladder::Rung) -> Isolation {
    use ladder::Rung as L;
    match rung {
        L::MachineKvm | L::MachinePvm | L::Tcg | L::Incus | L::Runsc | L::Gvx | L::Uml => Isolation::GUEST,
        L::Namespace => of_rows(f, Rung::Namespace),
        L::OverlayChroot => of_rows(f, Rung::Chroot),
        L::Userland => of_rows(f, Rung::Userland),
    }
}

impl Findings {
    /// What `rung` isolates on this host ([`of_rows`]).
    pub fn isolation(&self, rung: Rung) -> Isolation {
        of_rows(self, rung)
    }
}

#[cfg(test)]
mod tests;
