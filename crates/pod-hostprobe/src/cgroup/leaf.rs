//! The directory where a run makes the cgroup leaf of its payload, or why
//! it makes none.
//!
//! The limits of a run (`memory.max`, `cpu.max`, `pids.max`) and the
//! `cgroup` key of a probe report take this one decision, so that a caller
//! reads one verdict and not a copy of the rule. [`super::probe`] finds the
//! nearest directory that passes the write test; this module puts the leaf
//! there, or in its parent where the directory holds a process (cgroup v2
//! gives no controller to the child of a cgroup with a process).
//!
//! The run enables the controllers (a write of `cgroup.subtree_control`).
//! The probe writes nothing: it reads `cgroup.subtree_control` and opens it
//! for write ([`dry_enable`]).

use std::io;
use std::path::{Path, PathBuf};

use super::{Delegation, Leg, ROOT, Reason, WANTED, words_in};
use crate::sys::{self, Errno};

/// Why a run makes no leaf. [`Why::word`] is the value of `why` in a
/// report: a word stays the same across releases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// `statfs(2)` of `/sys/fs/cgroup` failed.
    NoMount,
    /// `/sys/fs/cgroup` is not cgroup2: cgroup v1, or a hybrid.
    CgroupV1,
    /// `/proc/self/cgroup` has no clean line `0::PATH`.
    NoMembership,
    /// No directory at or above the cgroup of the process passes the write
    /// test.
    NoWrite,
    /// The directory offers no controller that the limits need.
    MissingControllers,
    /// The nearest writable directory is the root of the hierarchy.
    Root,
    /// The directory and its parent hold a process.
    HoldsProcess,
    /// The directory refuses this user a write of `cgroup.subtree_control`
    /// (`EACCES` or `EPERM`): it belongs to another owner.
    OtherOwner,
    /// The write of `cgroup.subtree_control` failed for another reason.
    ControllersRefused,
}

impl Why {
    /// Each value, in the order of the documentation.
    pub const ALL: [Why; 9] = [
        Why::NoMount,
        Why::CgroupV1,
        Why::NoMembership,
        Why::NoWrite,
        Why::MissingControllers,
        Why::Root,
        Why::HoldsProcess,
        Why::OtherOwner,
        Why::ControllersRefused,
    ];

    /// The word of the value: lowercase ASCII with `-`.
    pub fn word(self) -> &'static str {
        match self {
            Why::NoMount => "no-mount",
            Why::CgroupV1 => "cgroup-v1",
            Why::NoMembership => "no-membership",
            Why::NoWrite => "no-write",
            Why::MissingControllers => "missing-controllers",
            Why::Root => "root",
            Why::HoldsProcess => "holds-process",
            Why::OtherOwner => "other-owner",
            Why::ControllersRefused => "controllers-refused",
        }
    }

    fn of(r: &Reason) -> Why {
        match r {
            Reason::NoMount(_) => Why::NoMount,
            Reason::NotCgroup2 { .. } => Why::CgroupV1,
            Reason::NoMembership => Why::NoMembership,
            Reason::NotWritable { .. } => Why::NoWrite,
            Reason::MissingControllers { .. } => Why::MissingControllers,
        }
    }
}

/// Make the controllers reach a child of a directory, or give the reason
/// why not.
pub type Enable<'a> = dyn FnMut(&Path, &[&str]) -> Result<(), (Why, String)> + 'a;

/// No leaf: the reason as a word and as one line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub why: Why,
    pub detail: String,
}

/// The leaf goes in `dir`; `home` is the cgroup of this process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub dir: PathBuf,
    pub home: PathBuf,
    /// The controllers of the limits that a leaf in `dir` gets.
    pub controllers: Vec<String>,
}

/// Does the cgroup `dir` hold a process that this process can see?
pub fn holds_process(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("cgroup.procs")).is_ok_and(|s| !s.trim().is_empty())
}

/// The reason of a refused write of `words` to `control`, from its errno.
pub fn refused_write(control: &Path, words: &str, e: &io::Error) -> (Why, String) {
    let at = control.display();
    match e.raw_os_error().map(Errno) {
        Some(n) if n == sys::EACCES || n == sys::EPERM => (
            Why::OtherOwner,
            format!(
                "{at} refused {words:?} ({e}): the directory belongs to another owner, \
                 and this user cannot enable a controller in it"
            ),
        ),
        Some(n) if n == sys::EBUSY => (
            Why::HoldsProcess,
            format!(
                "{at} refused {words:?} ({e}): a cgroup that holds a process gives no controller to a child (cgroup v2)"
            ),
        ),
        _ => (Why::ControllersRefused, format!("{at} refused {words:?} ({e})")),
    }
}

/// The decision: the directory of the leaf for the controllers `needed`,
/// or the refusal. `root` is the root of the hierarchy. `holds` tells if a
/// directory holds a process; `enable` makes the controllers reach a child
/// of a directory (a run writes them, a probe checks that it can).
pub fn decide(
    leg: &Leg,
    root: &Path,
    needed: &[&str],
    holds: &dyn Fn(&Path) -> bool,
    enable: &mut Enable,
) -> Result<Place, Refusal> {
    // A directory that lacks only controllers that the caller does not
    // need serves too (systemd delegates memory and pids by default).
    let path = match &leg.verdict {
        Delegation::Delegated { path, .. } => path,
        Delegation::None(Reason::MissingControllers { path, missing, .. })
            if !missing.iter().any(|m| needed.contains(&m.as_str())) =>
        {
            path
        }
        Delegation::None(r) => return Err(Refusal { why: Why::of(r), detail: leg.verdict.words() }),
    };
    let own = leg.own.as_deref().unwrap_or("/");
    let home = root.join(own.trim_start_matches('/'));
    let mut why = Why::Root;
    let mut said = Vec::new();
    for dir in [Some(path.as_path()), path.parent()].into_iter().flatten() {
        if !dir.starts_with(root) || dir == root {
            said.push(format!("{} is the root of the cgroup hierarchy, and a run makes no leaf there", dir.display()));
            break;
        }
        // Not by the controllers alone: `pids` and `cpu` enable on a cgroup
        // that holds a process, and the move into its child then fails with
        // EOPNOTSUPP. The cgroup of this process holds a process;
        // `cgroup.procs` names the others that this PID namespace can see.
        if dir == home || holds(dir) {
            why = Why::HoldsProcess;
            said.push(format!("{} holds a process", dir.display()));
            continue;
        }
        match enable(dir, needed) {
            Ok(()) => {
                let controllers = needed.iter().map(|s| s.to_string()).collect();
                return Ok(Place { dir: dir.to_path_buf(), home, controllers });
            }
            Err((w, line)) => {
                why = w;
                said.push(line);
            }
        }
    }
    Err(Refusal { why, detail: said.join("; ") })
}

/// The decision of a probe: the controllers of [`WANTED`] that the nearest
/// writable directory offers, or all of them where it offers none.
pub fn assess(leg: &Leg, root: &Path, holds: &dyn Fn(&Path) -> bool, enable: &mut Enable) -> Result<Place, Refusal> {
    let offered: &[String] = match &leg.verdict {
        Delegation::Delegated { controllers, .. } => controllers,
        Delegation::None(Reason::MissingControllers { offered, .. }) => offered,
        Delegation::None(_) => &[],
    };
    let usable: Vec<&str> = WANTED.iter().copied().filter(|w| offered.iter().any(|o| o == w)).collect();
    let needed = if usable.is_empty() { WANTED.to_vec() } else { usable };
    decide(leg, root, &needed, holds, enable)
}

/// The probe of this host: [`super::probe`] (with its write test), then
/// [`assess`] with [`dry_enable`]. It writes no controller.
pub fn probe() -> Result<Place, Refusal> {
    let leg = super::probe();
    assess(&leg, Path::new(ROOT), &holds_process, &mut |d: &Path, n: &[&str]| dry_enable(d, n))
}

/// Can a run enable `needed` for a child of `dir`? Yes where they are on
/// in `cgroup.subtree_control`, or where `cgroup.controllers` offers them
/// and `cgroup.subtree_control` opens for write. Nothing is written.
pub fn dry_enable(dir: &Path, needed: &[&str]) -> Result<(), (Why, String)> {
    let control = dir.join("cgroup.subtree_control");
    let on = words_in(&control);
    let missing: Vec<&str> = needed.iter().copied().filter(|n| !on.iter().any(|w| w == n)).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let list = dir.join("cgroup.controllers");
    let offered = words_in(&list);
    let absent: Vec<&str> = missing.iter().copied().filter(|m| !offered.iter().any(|o| o == m)).collect();
    if !absent.is_empty() {
        return Err((Why::MissingControllers, format!("{} has no controller {}", list.display(), absent.join(", "))));
    }
    let plus: Vec<String> = missing.iter().map(|m| format!("+{m}")).collect();
    std::fs::OpenOptions::new()
        .write(true)
        .open(&control)
        .map(drop)
        .map_err(|e| refused_write(&control, &plus.join(" "), &e))
}

#[cfg(test)]
mod tests;
