//! The ladder over fixtures of the facts of a host: no test opens
//! `/dev/kvm` or runs a probe.

use std::path::PathBuf;

use super::*;
use crate::sys;
use crate::verdict::Outcome;

const NAMES: pvm::Names = pvm::Names { kernel: "PODVM_PVM_KERNEL", modules: "PODVM_PVM_MODULES" };

fn ready() -> pvm::Route {
    pvm::Route::Ready { kernel: PathBuf::from("/k/vmlinuz"), tree: PathBuf::from("/k/modules") }
}

/// The six machine legs held, the emulator lists kvm and tcg.
fn machine_ok() -> Vec<(&'static str, Outcome)> {
    probes::MACHINE_LEGS
        .iter()
        .map(
            |&n| {
                if n == machine::ACCEL_LEG {
                    (n, Outcome::ok_with("accelerators: kvm tcg"))
                } else {
                    (n, Outcome::ok())
                }
            },
        )
        .collect()
}

/// Each row of the rungs that the module reads, held.
fn host_ok() -> Vec<(&'static str, Outcome)> {
    let mut rows = machine_ok();
    for n in [RUNSC_ROW, UML_TRACE_ROW, "unshare(CLONE_NEWNS)", "mount(tmpfs,/mnt)", probes::CHROOT, EXEC_ROWS[0]] {
        rows.push((n, Outcome::ok()));
    }
    rows
}

fn set(rows: &mut Vec<(&'static str, Outcome)>, name: &'static str, o: Outcome) {
    rows.retain(|(n, _)| *n != name);
    rows.push((name, o));
}

fn findings(rows: Vec<(&'static str, Outcome)>) -> Findings {
    Findings { rows, ..Findings::empty() }
}

fn facts<'a>(f: &'a Findings, backend: kvm::Backend, route: &'a pvm::Route) -> Facts<'a> {
    Facts {
        findings: f,
        backend,
        pvm: route,
        pvm_names: NAMES,
        incus: Found::Yes("incus at /run/incus/unix.socket".to_string()),
        runsc: Found::Yes("runsc at /usr/bin/runsc".to_string()),
        gvx: Found::Yes("rungvx v0.37.10002026120700 at /store/rungvx".to_string()),
        uml: Found::No("no linux binary of ARCH=um at PODVM_UML_KERNEL".to_string()),
    }
}

/// A host with no `/dev/kvm`, a QEMU that lists tcg, no user namespaces and
/// no chroot: the schema test reads it too.
pub(crate) fn fixture_ladder() -> Ladder {
    let mut rows = host_ok();
    set(&mut rows, machine::KVM_LEG, Outcome::denied(sys::ENOENT));
    let f = findings(rows);
    let route = pvm::Route::Unset;
    Ladder::of(&facts(&f, kvm::Backend::Unknown, &route), Some(Grade::IsolatedContainer))
}

#[test]
fn a_kvm_host_of_hardware_selects_machine_kvm() {
    let f = findings(host_ok());
    let route = ready();
    let l = Ladder::of(&facts(&f, kvm::Backend::Hardware("kvm_intel"), &route), None);
    assert_eq!(l.selected, Some(Rung::MachineKvm));
    let kvm = l.get(Rung::MachineKvm).unwrap();
    assert_eq!((kvm.available, kvm.isolation_grade), (true, Grade::HardwareVm));
    assert_eq!((&kvm.reason, &kvm.fix), (&None, &None));
    assert!(l.refusal().is_none());
    // Each rung but uml (the caller found none) is available.
    let refused: Vec<Rung> = l.rungs.iter().filter(|a| !a.available).map(|a| a.rung).collect();
    assert_eq!(refused, vec![Rung::Uml]);
    assert_eq!(l.rungs.len(), Rung::ALL.len());
}

/// The node of `kvm_pvm` opens as the node of hardware KVM: the grade is
/// `pvm_vm`, and a minimum of `hardware_vm` selects no rung.
#[test]
fn a_pvm_node_never_meets_a_minimum_of_hardware() {
    let f = findings(host_ok());
    let route = ready();
    let l = Ladder::of(&facts(&f, kvm::Backend::Pvm, &route), Some(Grade::HardwareVm));
    assert_eq!(l.get(Rung::MachineKvm).unwrap().isolation_grade, Grade::PvmVm);
    assert_eq!(l.selected, None);
    let refusal = l.refusal().expect("a refusal");
    assert!(refusal.starts_with("no rung is available at or above hardware_vm: "), "{refusal}");
    assert!(refusal.contains("machine/kvm (pvm_vm): below the minimum"), "{refusal}");
    // With a minimum of `pvm_vm` it is the rung; unknown meets pvm too.
    assert_eq!(Ladder::select(&l.rungs, Some(Grade::PvmVm)), Some(Rung::MachineKvm));
    let u = Ladder::of(&facts(&f, kvm::Backend::Unknown, &route), Some(Grade::PvmVm));
    assert_eq!(u.selected, Some(Rung::MachineKvm));
    assert!(!Grade::UnknownVm.meets(Grade::HardwareVm));
}

#[test]
fn no_dev_kvm_names_the_leg_and_the_module_and_selects_tcg() {
    let l = fixture_ladder();
    let kvm = l.get(Rung::MachineKvm).unwrap();
    assert!(!kvm.available);
    assert_eq!(kvm.reason.as_deref(), Some("open(/dev/kvm, O_RDWR)=ENOENT"));
    let fix = kvm.fix.as_deref().unwrap();
    assert!(fix.contains("kvm_intel or kvm_amd") && fix.ends_with("(open(/dev/kvm, O_RDWR)=ENOENT)"), "{fix}");
    let pvm = l.get(Rung::MachinePvm).unwrap();
    assert_eq!(pvm.reason.as_deref(), Some("PODVM_PVM_KERNEL and PODVM_PVM_MODULES have no value"));
    assert!(pvm.fix.as_deref().unwrap().contains("set PODVM_PVM_KERNEL and PODVM_PVM_MODULES"));
    assert!(l.get(Rung::Tcg).unwrap().available);
    assert_eq!(l.selected, Some(Rung::Tcg));
    let uml = l.get(Rung::Uml).unwrap();
    assert!(uml.fix.as_deref().unwrap().contains("ARCH=um"), "{uml:?}");
}

#[test]
fn a_host_with_no_namespaces_names_each_row() {
    let mut rows: Vec<(&'static str, Outcome)> = Vec::new();
    for n in [RUNSC_ROW, "unshare(CLONE_NEWNS)", "clone(CLONE_NEWNS)", probes::USERNS_LEG, probes::CHROOT] {
        rows.push((n, Outcome::denied(sys::EPERM)));
    }
    rows.push((UML_TRACE_ROW, Outcome::ok()));
    rows.push((EXEC_ROWS[1], Outcome::ok()));
    rows.push((machine::EMU_LEG, Outcome::skip(Some(sys::ENOENT), "no qemu-system-x86_64 on PATH")));
    let f = findings(rows);
    let route = pvm::Route::Incomplete("PODVM_PVM_MODULES is not set".to_string());
    let mut fx = facts(&f, kvm::Backend::Unknown, &route);
    fx.incus = Found::NotProbed;
    fx.uml = Found::Yes("linux at /opt/uml/linux".to_string());
    let l = Ladder::of(&fx, None);
    // gvx and uml are the container rungs here (no user namespace refuses
    // runsc); gvx ranks first of them and above userland.
    assert_eq!(l.selected, Some(Rung::Gvx));
    assert!(l.get(Rung::Userland).unwrap().available);
    let ns = l.get(Rung::Namespace).unwrap();
    let reason = ns.reason.as_deref().unwrap();
    assert!(
        reason.contains("unshare(CLONE_NEWNS)=EPERM") && reason.contains("mount(tmpfs,/mnt)=(not probed)"),
        "{reason}"
    );
    assert!(ns.fix.as_deref().unwrap().contains("user.max_user_namespaces"));
    let runsc = l.get(Rung::Runsc).unwrap();
    assert_eq!(runsc.reason.as_deref(), Some("unshare(CLONE_NEWUSER)=EPERM"));
    assert!(l.get(Rung::Uml).unwrap().available);
    // rungvx makes no user namespace: the missing row refuses runsc, not gvx.
    assert!(l.get(Rung::Gvx).unwrap().available);
    let chroot = l.get(Rung::OverlayChroot).unwrap();
    assert!(chroot.fix.as_deref().unwrap().contains("CAP_SYS_CHROOT"));
    let tcg = l.get(Rung::Tcg).unwrap();
    assert!(tcg.reason.as_deref().unwrap().contains("no qemu-system-x86_64 on PATH"), "{tcg:?}");
    assert!(tcg.fix.as_deref().unwrap().starts_with("Put qemu-system-x86_64 on PATH"), "{tcg:?}");
    assert_eq!(l.get(Rung::MachinePvm).unwrap().reason.as_deref(), Some("PODVM_PVM_MODULES is not set"));
    assert_eq!(l.get(Rung::Incus).unwrap().reason.as_deref(), Some("the caller did not look for incus"));
    assert_eq!(Ladder::select(&l.rungs, Some(Grade::IsolatedContainer)), Some(Rung::Gvx));
    // A minimum of a VM selects nothing, and the refusal names each rung.
    let none = Ladder::of(&fx, Some(Grade::EmulatedVm));
    let refusal = none.refusal().unwrap();
    for r in Rung::ALL {
        assert!(refusal.contains(&format!("{} (", r.word())), "{}: {refusal}", r.word());
    }
}

/// The rank is the grade, then the order of `Rung::ALL`, whatever the order
/// of the input; each line is one line of ASCII, and each fix names its fact.
#[test]
fn the_rank_is_deterministic_and_each_line_is_plain() {
    let l = fixture_ladder();
    let mut shuffled = l.rungs.clone();
    shuffled.reverse();
    assert_eq!(rank(shuffled), l.rungs);
    for w in l.rungs.windows(2) {
        assert!(w[0].isolation_grade <= w[1].isolation_grade, "{:?}", w);
    }
    for a in &l.rungs {
        assert_eq!(a.available, a.reason.is_none() && a.fix.is_none(), "{a:?}");
        for line in a.reason.iter().chain(a.fix.iter()) {
            assert!(line.chars().all(|c| c.is_ascii() && !c.is_ascii_control()), "{line}");
        }
        if let Some(fix) = &a.fix {
            assert!(fix.ends_with(')') && fix.contains(" ("), "{fix}");
        }
    }
    for g in Grade::ALL {
        assert_eq!(Grade::of_word(g.word()), Some(g));
    }
    for r in Rung::ALL {
        assert_eq!(Rung::of_word(r.word()), Some(r));
    }
    // The VM words are the words of `kvm::grade`.
    for b in [kvm::Backend::Hardware("kvm_amd"), kvm::Backend::Pvm, kvm::Backend::Unknown] {
        assert_eq!(Grade::of_backend(b).word(), kvm::grade(true, b));
    }
    assert_eq!(grade_of(Rung::Tcg).word(), kvm::grade(false, kvm::Backend::Unknown));
}

/// The emulator lists no kvm: the full profile does not hold with no gap
/// of a leg, and the reason says why.
#[test]
fn a_kvm_node_with_no_kvm_in_the_emulator_names_the_list() {
    let mut rows = host_ok();
    set(&mut rows, machine::ACCEL_LEG, Outcome::ok_with("accelerators: tcg"));
    let f = findings(rows);
    let route = ready();
    let l = Ladder::of(&facts(&f, kvm::Backend::Hardware("kvm_intel"), &route), None);
    let kvm = l.get(Rung::MachineKvm).unwrap();
    assert!(kvm.reason.as_deref().unwrap().contains("the emulator lists no kvm"), "{kvm:?}");
    assert!(kvm.fix.as_deref().unwrap().contains("lists kvm in"), "{kvm:?}");
    assert_eq!(l.selected, Some(Rung::MachinePvm));
}

#[test]
fn an_available_rung_has_its_isolation_and_a_refused_rung_has_none() {
    let mut rows = host_ok();
    set(&mut rows, machine::KVM_LEG, Outcome::denied(sys::ENOENT));
    let f = findings(rows);
    let route = pvm::Route::Unset;
    let l = Ladder::of(&facts(&f, kvm::Backend::Unknown, &route), None);
    assert_eq!(l.get(Rung::Userland).unwrap().isolation, Some(crate::isolation::Isolation::NONE));
    assert_eq!(l.get(Rung::Namespace).unwrap().isolation, Some(f.isolation(crate::select::Rung::Namespace)));
    let kvm = l.get(Rung::MachineKvm).unwrap();
    assert!(!kvm.available);
    assert_eq!(kvm.isolation, None);
}

/// gVisor's kernel holds for `rungvx` as for `runsc`, and the netstack with
/// its own NAT gives a private network: the grade is `isolated_container`
/// and the isolation is that of a guest.
#[test]
fn the_gvx_rung_is_an_isolated_container_with_its_own_network() {
    assert_eq!(Rung::of_word("gvx"), Some(Rung::Gvx));
    assert_eq!(grade_of(Rung::Gvx), Grade::IsolatedContainer);
    let f = findings(host_ok());
    let route = pvm::Route::Unset;
    let l = Ladder::of(&facts(&f, kvm::Backend::Unknown, &route), None);
    let gvx = l.get(Rung::Gvx).unwrap();
    assert_eq!((gvx.available, gvx.isolation_grade), (true, Grade::IsolatedContainer));
    assert_eq!(gvx.isolation, Some(crate::isolation::Isolation::GUEST));
    // The order of `Rung::ALL` ranks gvx after runsc and before uml.
    let order: Vec<Rung> =
        l.rungs.iter().map(|a| a.rung).filter(|r| matches!(r, Rung::Runsc | Rung::Gvx | Rung::Uml)).collect();
    assert_eq!(order, vec![Rung::Runsc, Rung::Gvx, Rung::Uml]);
}

/// A host with no `rungvx` that works: the reason is what the caller found,
/// and the fix names the pin.
#[test]
fn a_refused_gvx_gives_the_reason_of_the_caller_and_the_fix_of_the_pin() {
    let f = findings(host_ok());
    let route = pvm::Route::Unset;
    let mut fx = facts(&f, kvm::Backend::Unknown, &route);
    fx.gvx = Found::No("rungvx at /bin/rungvx has no systrap backend (Available Backends: no line)".to_string());
    let l = Ladder::of(&fx, None);
    let gvx = l.get(Rung::Gvx).unwrap();
    assert!(!gvx.available);
    assert!(gvx.reason.as_deref().unwrap().contains("no systrap backend"), "{gvx:?}");
    let fix = gvx.fix.as_deref().unwrap();
    assert!(fix.contains("static-pkgs-gvx") && fix.contains("-link-socket"), "{fix}");
    assert!(fix.ends_with(')') && fix.contains(" ("), "{fix}");
    fx.gvx = Found::NotProbed;
    let l = Ladder::of(&fx, None);
    assert_eq!(l.get(Rung::Gvx).unwrap().reason.as_deref(), Some("the caller did not look for gvx"));
}
