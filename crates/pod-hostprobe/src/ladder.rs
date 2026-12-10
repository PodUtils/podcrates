//! One assessment of each rung of a box, and the rung that a run selects
//! (GitHub #309).
//!
//! A rung has a grade of isolation, a verdict (available or not), the
//! reason of a refusal and the fix that the user can apply. The module runs
//! no probe: it reads the rows of a finished run ([`Findings`]), the
//! machine legs of those rows ([`machine::assess`]), the backend of
//! `/dev/kvm` ([`kvm::backend`]), the route of the PVM tier
//! ([`pvm::route_of`]), and the facts of the caller for the rungs that no
//! row measures (incus, runsc, gvx, uml: [`Found`]). A consumer
//! (`podvm doctor --json`, `podinfo probe --json`) calls [`Ladder::of`] and
//! prints the result; the feature `report` gives its JSON object
//! (`ladder::wire`).
//!
//! Each reason names the rows that it comes from, in the form of
//! [`machine::Leg::detail`] (`NAME=VERDICT`). Each fix names a capability,
//! a device, a setting of the kernel or a command, never a package manager
//! ([`fix`]).
//!
//! The rank is the grade, strongest first, and then the order of
//! [`Rung::ALL`]. [`Ladder::select`] gives the first available rung at or
//! above a minimum grade. A weaker grade never satisfies a stronger
//! minimum, as in [`crate::select`].

pub mod fix;
pub mod gvx;
#[cfg(feature = "report")]
pub mod wire;

use crate::isolation::{self, Isolation};
use crate::verdict::Verdict;
use crate::{Findings, kvm, machine, probes, pvm};

/// The grade of isolation of a rung, strongest first. The order is the
/// comparison: `Grade::HardwareVm < Grade::PvmVm` means "stronger".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Grade {
    /// A guest under KVM of `kvm_intel`, `kvm_amd`, or the built-in KVM of
    /// a host that is not x86_64.
    HardwareVm,
    /// A guest under KVM whose module `/sys/module` does not name: it is
    /// hardware or PVM, so it satisfies a minimum of `pvm_vm` and not one of
    /// `hardware_vm` ([`kvm::Backend::Unknown`]).
    UnknownVm,
    /// A guest under `kvm_pvm`: no hardware virtualization ([`kvm::says`]).
    PvmVm,
    /// A guest under TCG: the boundary is the emulator process.
    EmulatedVm,
    /// A kernel of its own in user space (gVisor, User Mode Linux) or a
    /// container of a manager (incus): the host kernel is shared.
    IsolatedContainer,
    /// The payload runs on the host kernel with no boundary that holds
    /// against a hostile payload.
    CooperativeOnly,
}

impl Grade {
    /// Each grade, strongest first.
    pub const ALL: [Grade; 6] = [
        Grade::HardwareVm,
        Grade::UnknownVm,
        Grade::PvmVm,
        Grade::EmulatedVm,
        Grade::IsolatedContainer,
        Grade::CooperativeOnly,
    ];

    /// The word of the grade. The VM words are the words of [`kvm::grade`].
    pub fn word(self) -> &'static str {
        match self {
            Grade::HardwareVm => "hardware_vm",
            Grade::UnknownVm => "unknown_vm",
            Grade::PvmVm => "pvm_vm",
            Grade::EmulatedVm => "emulated_vm",
            Grade::IsolatedContainer => "isolated_container",
            Grade::CooperativeOnly => "cooperative_only",
        }
    }

    /// The grade of a word, for a flag of a caller (`--min-grade`).
    pub fn of_word(word: &str) -> Option<Grade> {
        Grade::ALL.into_iter().find(|g| g.word() == word)
    }

    /// True where this grade is at or above `minimum`.
    pub fn meets(self, minimum: Grade) -> bool {
        self <= minimum
    }

    /// The grade of a guest under KVM of the backend `b`.
    pub fn of_backend(b: kvm::Backend) -> Grade {
        match b {
            kvm::Backend::Hardware(_) => Grade::HardwareVm,
            kvm::Backend::Unknown => Grade::UnknownVm,
            kvm::Backend::Pvm => Grade::PvmVm,
        }
    }
}

/// A rung of a box, in the order of the rank for one grade.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rung {
    /// The machine tier with the KVM accelerator: [`machine::Profile::Full`].
    MachineKvm,
    /// The machine tier on a PVM host kernel under TCG ([`pvm`]).
    MachinePvm,
    /// The machine tier with the TCG accelerator: a profile of
    /// [`machine::assess`].
    Tcg,
    /// A container of an incus daemon.
    Incus,
    /// gVisor's `runsc`.
    Runsc,
    /// `rungvx`: the systrap platform of gVisor behind a rootless command
    /// ([`gvx`]).
    Gvx,
    /// A User Mode Linux kernel.
    Uml,
    /// The namespace rung of [`crate::select`].
    Namespace,
    /// A `chroot(2)` into the root file system of the image.
    OverlayChroot,
    /// The payload runs with the root of the host ([`crate::select::Rung::Userland`]).
    Userland,
}

impl Rung {
    /// Each rung, in the order of the rank for one grade.
    pub const ALL: [Rung; 10] = [
        Rung::MachineKvm,
        Rung::MachinePvm,
        Rung::Tcg,
        Rung::Incus,
        Rung::Runsc,
        Rung::Gvx,
        Rung::Uml,
        Rung::Namespace,
        Rung::OverlayChroot,
        Rung::Userland,
    ];

    /// The word of the rung.
    pub fn word(self) -> &'static str {
        match self {
            Rung::MachineKvm => "machine/kvm",
            Rung::MachinePvm => "machine/pvm",
            Rung::Tcg => "tcg",
            Rung::Incus => "incus",
            Rung::Runsc => "runsc",
            Rung::Gvx => "gvx",
            Rung::Uml => "uml",
            Rung::Namespace => "namespace",
            Rung::OverlayChroot => "overlay-chroot",
            Rung::Userland => "userland",
        }
    }

    /// The rung of a word.
    pub fn of_word(word: &str) -> Option<Rung> {
        Rung::ALL.into_iter().find(|r| r.word() == word)
    }
}

/// What the caller found for a rung that no row measures (incus, runsc,
/// gvx, uml). The text names the fact, for example `runsc at /usr/bin/runsc`
/// or `no runsc on PATH`; [`gvx::found`] gives the text of `rungvx`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Yes(String),
    No(String),
    /// The caller did not look.
    NotProbed,
}

/// The facts of one run. The caller fills it from what it measured one
/// time: the module reads them and runs nothing.
pub struct Facts<'a> {
    pub findings: &'a Findings,
    /// [`kvm::backend`] of this host.
    pub backend: kvm::Backend,
    /// [`pvm::route_of`] of the two settings of the caller.
    pub pvm: &'a pvm::Route,
    /// The names of the two settings, for the fix of the PVM tier.
    pub pvm_names: pvm::Names<'a>,
    pub incus: Found,
    pub runsc: Found,
    pub gvx: Found,
    pub uml: Found,
}

/// The assessment of one rung.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assessed {
    pub rung: Rung,
    pub available: bool,
    pub isolation_grade: Grade,
    /// Why the rung is not available: the facts that refuse it. `None`
    /// where it is available.
    pub reason: Option<String>,
    /// What the user can do so that the rung is available. `None` where it
    /// is available.
    pub fix: Option<String>,
    /// What the rung isolates on this host ([`crate::isolation`]). `None`
    /// where the rung is not available, and in a ladder that a writer of an
    /// older version gave.
    pub isolation: Option<Isolation>,
}

impl Assessed {
    fn yes(rung: Rung, grade: Grade) -> Assessed {
        Assessed { rung, available: true, isolation_grade: grade, reason: None, fix: None, isolation: None }
    }

    fn no(rung: Rung, grade: Grade, reason: String, fix: String) -> Assessed {
        Assessed {
            rung,
            available: false,
            isolation_grade: grade,
            reason: Some(reason),
            fix: Some(fix),
            isolation: None,
        }
    }
}

/// Each rung with its assessment, the minimum grade of the request, and
/// the rung that a run selects.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ladder {
    /// Each rung in the order of the rank.
    pub rungs: Vec<Assessed>,
    pub minimum: Option<Grade>,
    /// The first available rung at or above `minimum`; `None`: no rung.
    pub selected: Option<Rung>,
}

impl Ladder {
    /// Assess each rung from `facts`, rank them, and select one at or above
    /// `minimum`.
    pub fn of(facts: &Facts, minimum: Option<Grade>) -> Ladder {
        let rungs = rank(assess(facts));
        let selected = Ladder::select(&rungs, minimum);
        Ladder { rungs, minimum, selected }
    }

    /// The first available rung in `rungs` (in the order of the rank) whose
    /// grade is at or above `minimum`.
    pub fn select(rungs: &[Assessed], minimum: Option<Grade>) -> Option<Rung> {
        rungs.iter().find(|a| a.available && minimum.is_none_or(|m| a.isolation_grade.meets(m))).map(|a| a.rung)
    }

    /// The assessment of `rung`.
    pub fn get(&self, rung: Rung) -> Option<&Assessed> {
        self.rungs.iter().find(|a| a.rung == rung)
    }

    /// The refusal of a run where no rung is selected: the minimum, and each
    /// rung with its grade and its reason. `None` where a rung is selected.
    pub fn refusal(&self) -> Option<String> {
        if self.selected.is_some() {
            return None;
        }
        let floor = self.minimum.map(|m| format!(" at or above {}", m.word())).unwrap_or_default();
        let each: Vec<String> = self
            .rungs
            .iter()
            .map(|a| match (&a.reason, a.available) {
                (_, true) => format!("{} ({}): below the minimum", a.rung.word(), a.isolation_grade.word()),
                (Some(r), false) => format!("{} ({}): {r}", a.rung.word(), a.isolation_grade.word()),
                (None, false) => format!("{} ({}): not available", a.rung.word(), a.isolation_grade.word()),
            })
            .collect();
        Some(format!("no rung is available{floor}: {}", each.join("; ")))
    }
}

/// The order of the rank: the grade, strongest first, then the order of
/// [`Rung::ALL`]. The sort is stable and total, so the rank is the same for
/// the same facts.
pub fn rank(mut rungs: Vec<Assessed>) -> Vec<Assessed> {
    let at = |r: Rung| Rung::ALL.iter().position(|x| *x == r).unwrap_or(usize::MAX);
    rungs.sort_by_key(|a| (a.isolation_grade, at(a.rung)));
    rungs
}

/// The assessment of each rung, in the order of [`Rung::ALL`].
pub fn assess(facts: &Facts) -> Vec<Assessed> {
    let f = facts.findings;
    let m = machine::assess(f);
    Rung::ALL
        .into_iter()
        .map(|rung| {
            let a = assess_one(rung, facts, &m);
            let isolation = a.available.then(|| isolation::of_ladder_rung(f, rung));
            Assessed { isolation, ..a }
        })
        .collect()
}

fn assess_one(rung: Rung, facts: &Facts, m: &machine::Assessment) -> Assessed {
    let f = facts.findings;
    match rung {
        Rung::MachineKvm => machine_kvm(m, facts.backend),
        Rung::MachinePvm => machine_pvm(m, facts),
        Rung::Tcg => tcg(m),
        Rung::Incus => outside(rung, &facts.incus, &[], f),
        Rung::Runsc => outside(rung, &facts.runsc, &[RUNSC_ROW], f),
        // `rungvx` makes no user namespace: its backend line is the probe.
        Rung::Gvx => outside(rung, &facts.gvx, &[], f),
        Rung::Uml => outside(rung, &facts.uml, &[UML_TRACE_ROW], f),
        Rung::Namespace => rows_any(rung, NAMESPACE_ROWS, crate::select::namespace_holds(f), f),
        Rung::OverlayChroot => rows_any(rung, CHROOT_ROWS, any_ok(f, CHROOT_ROWS), f),
        Rung::Userland => rows_any(rung, EXEC_ROWS, any_ok(f, EXEC_ROWS), f),
    }
}

/// The grade of each rung but `machine/kvm`, whose grade is the backend.
pub fn grade_of(rung: Rung) -> Grade {
    match rung {
        Rung::MachineKvm => Grade::HardwareVm,
        // A run of the PVM tier is a guest of TCG ([`pvm`]).
        Rung::MachinePvm | Rung::Tcg => Grade::EmulatedVm,
        Rung::Incus | Rung::Runsc | Rung::Uml => Grade::IsolatedContainer,
        // The Sentry of gVisor is the kernel of the payload, so the syscall
        // surface of the host is the surface of one process under Landlock
        // and seccomp. The network is the netstack of the guest with a NAT
        // of its own (IPv4), so it holds as a private network, unlike a
        // rootless runsc that has the network of the host or none.
        Rung::Gvx => Grade::IsolatedContainer,
        // The namespace rung isolates no user, pid or network
        // ([`crate::select::Rung::must_never_claim`]).
        Rung::Namespace | Rung::OverlayChroot | Rung::Userland => Grade::CooperativeOnly,
    }
}

/// The row of a rootless runsc: it makes a user namespace of its own.
pub const RUNSC_ROW: &str = "unshare(CLONE_NEWUSER)";
/// The row of User Mode Linux: its kernel traces its processes.
pub const UML_TRACE_ROW: &str = "ptrace(PTRACE_TRACEME)";
/// The rows of the namespace rung, in the order of a reason.
pub const NAMESPACE_ROWS: &[&str] = &[
    "unshare(CLONE_NEWNS)",
    "clone(CLONE_NEWNS)",
    "mount(tmpfs,/mnt)",
    "mount(tmpfs,/mnt) in clone(NEWNS)",
    probes::USERNS_LEG,
];
/// The rows of a chroot: as the caller, or in a user namespace of its own.
pub const CHROOT_ROWS: &[&str] = &[probes::CHROOT, probes::USERNS_CHROOT];
/// The rows of an exec of the payload.
pub const EXEC_ROWS: &[&str] = &["exec(/tmp/execprobe)", "memfd_create+exec"];

fn ok(f: &Findings, name: &str) -> bool {
    f.get(name).is_some_and(|o| o.verdict == Verdict::Ok)
}

fn any_ok(f: &Findings, names: &[&str]) -> bool {
    names.iter().any(|n| ok(f, n))
}

/// The detail of the rows `names` ([`machine::Leg::detail`]), `; ` between
/// them.
fn details(f: &Findings, names: &[&'static str]) -> String {
    names.iter().map(|n| fix::detail(f, n)).collect::<Vec<_>>().join("; ")
}

fn machine_kvm(m: &machine::Assessment, b: kvm::Backend) -> Assessed {
    let grade = Grade::of_backend(b);
    if m.profile == Some(machine::Profile::Full) {
        return Assessed::yes(Rung::MachineKvm, grade);
    }
    // The legs that gap the full profile; where none does, the emulator
    // lists no kvm, and the KVM leg says so.
    let mut blocking: Vec<&machine::Leg> = m.legs.iter().filter(|l| m.missing.contains(&l.name)).collect();
    if blocking.is_empty() {
        blocking = m.legs.iter().filter(|l| l.name == machine::KVM_LEG).collect();
    }
    let reason = blocking.iter().map(|l| machine::refusal_detail(&m.legs, l)).collect::<Vec<_>>().join("; ");
    let fix = blocking.first().map(|l| fix::of_leg(&m.legs, l, "kvm")).unwrap_or_default();
    Assessed::no(Rung::MachineKvm, grade, reason, fix)
}

fn tcg_reason(m: &machine::Assessment) -> Option<(String, String)> {
    if m.profile.is_some() {
        return None;
    }
    let blocking: Vec<&machine::Leg> = m.legs.iter().filter(|l| m.tcg_blocked_by.contains(&l.name)).collect();
    let reason = blocking.iter().map(|l| machine::refusal_detail(&m.legs, l)).collect::<Vec<_>>().join("; ");
    let fix = blocking.first().map(|l| fix::of_leg(&m.legs, l, "tcg")).unwrap_or_default();
    Some((reason, fix))
}

fn tcg(m: &machine::Assessment) -> Assessed {
    match tcg_reason(m) {
        None => Assessed::yes(Rung::Tcg, grade_of(Rung::Tcg)),
        Some((reason, fix)) => Assessed::no(Rung::Tcg, grade_of(Rung::Tcg), reason, fix),
    }
}

fn machine_pvm(m: &machine::Assessment, facts: &Facts) -> Assessed {
    let grade = grade_of(Rung::MachinePvm);
    let names = facts.pvm_names;
    match facts.pvm {
        pvm::Route::Unset => {
            let why = format!("{} and {} have no value", names.kernel, names.modules);
            let fix = fix::of_pvm(names, &why);
            Assessed::no(Rung::MachinePvm, grade, why, fix)
        }
        pvm::Route::Incomplete(why) => Assessed::no(Rung::MachinePvm, grade, why.clone(), fix::of_pvm(names, why)),
        pvm::Route::Ready { .. } => match tcg_reason(m) {
            None => Assessed::yes(Rung::MachinePvm, grade),
            Some((reason, fix)) => Assessed::no(Rung::MachinePvm, grade, reason, fix),
        },
    }
}

/// A rung that the caller found, and that needs each row of `rows` too.
fn outside(rung: Rung, found: &Found, rows: &[&'static str], f: &Findings) -> Assessed {
    let grade = grade_of(rung);
    match found {
        Found::No(why) => Assessed::no(rung, grade, why.clone(), fix::of_tool(rung, why)),
        Found::NotProbed => {
            let why = format!("the caller did not look for {}", rung.word());
            let fix = fix::of_tool(rung, &why);
            Assessed::no(rung, grade, why, fix)
        }
        Found::Yes(_) => match rows.iter().find(|n| !ok(f, n)) {
            None => Assessed::yes(rung, grade),
            Some(n) => Assessed::no(rung, grade, details(f, &[n]), fix::of_row(f, n)),
        },
    }
}

/// A rung that holds where one of its rows holds (`holds`); the reason
/// names each row, and the fix is the fix of the rung.
fn rows_any(rung: Rung, rows: &[&'static str], holds: bool, f: &Findings) -> Assessed {
    let grade = grade_of(rung);
    if holds {
        return Assessed::yes(rung, grade);
    }
    Assessed::no(rung, grade, details(f, rows), fix::of_rung(f, rung, rows))
}

#[cfg(test)]
pub(crate) mod tests;
