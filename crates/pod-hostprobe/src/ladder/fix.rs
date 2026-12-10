//! The fix of a rung: what the user can do so that the rung is available.
//!
//! A fix names a capability, a device, a setting of the kernel or a
//! command, never a package manager: the name of a package differs on each
//! distribution. Each fix ends with the fact that it comes from, in the
//! form of [`machine::Leg::detail`], in parentheses.

use super::Rung;
use crate::machine::{self, Leg};
use crate::sys;
use crate::verdict::Verdict;
use crate::{Findings, pvm};

/// The detail of one row of `f`: `NAME=VERDICT`, or `NAME=(not probed)`.
pub fn detail(f: &Findings, name: &'static str) -> String {
    Leg { name, outcome: f.get(name).cloned() }.detail()
}

fn with_fact(action: &str, fact: &str) -> String {
    format!("{action} ({fact})")
}

/// The errno of a denial of `leg`, where it has one.
fn errno(leg: &Leg) -> Option<sys::Errno> {
    leg.outcome.as_ref().filter(|o| o.verdict == Verdict::Denied).and_then(|o| o.errno)
}

/// The fix of a machine leg that blocks the profile of the accelerator
/// `accel` (`kvm` or `tcg`).
pub fn of_leg(legs: &[Leg], leg: &Leg, accel: &str) -> String {
    let fact = machine::refusal_detail(legs, leg);
    if leg.outcome.is_none() {
        return with_fact("Run the probe set again: the findings have no row of this leg", &fact);
    }
    let action = match leg.name {
        machine::EMU_LEG => "Put qemu-system-x86_64 on PATH, or give the path of the emulator, so that \
             `qemu-system-x86_64 --version` prints a version"
            .to_string(),
        machine::ACCEL_LEG => {
            format!("Use a qemu-system-x86_64 that lists {accel} in `qemu-system-x86_64 -accel help`")
        }
        machine::KVM_LEG => kvm_action(leg),
        machine::TUN_LEG => match errno(leg) {
            Some(e) if e == sys::ENOENT || e == sys::ENXIO => {
                "Load the tun module of the kernel, so that the node /dev/net/tun exists".to_string()
            }
            _ => "Give this user read and write access to /dev/net/tun".to_string(),
        },
        machine::FSIZE_LEG => "Raise the limit of the file size: `ulimit -f unlimited`".to_string(),
        machine::SPACE_LEG => {
            "Run in a directory where `statfs .` answers and that has free space for the image".to_string()
        }
        _ => format!("Make {} hold", leg.name),
    };
    with_fact(&action, &fact)
}

fn kvm_action(leg: &Leg) -> String {
    let ok = leg.outcome.as_ref().is_some_and(|o| o.verdict == Verdict::Ok);
    if ok {
        // The node opens and the emulator lists no kvm.
        return "Use a qemu-system-x86_64 that lists kvm in `qemu-system-x86_64 -accel help`".to_string();
    }
    match errno(leg) {
        Some(e) if e == sys::ENOENT || e == sys::ENXIO => {
            "Load the KVM module of the CPU (kvm_intel or kvm_amd), or enable the virtualization of the CPU \
             in the firmware or in the hypervisor of this host, so that /dev/kvm exists"
                .to_string()
        }
        Some(e) if e == sys::EACCES || e == sys::EPERM => {
            "Give this user read and write access to /dev/kvm (the group of the node)".to_string()
        }
        Some(e) if e == sys::ENOTTY || e == sys::EINVAL => {
            "Run a binary of the architecture of the host, not one under QEMU user mode".to_string()
        }
        _ => "Make `open(/dev/kvm, O_RDWR)` succeed for this user".to_string(),
    }
}

/// The fix of a row that a rung of the caller needs.
pub fn of_row(f: &Findings, name: &'static str) -> String {
    let action = match name {
        super::RUNSC_ROW => user_namespaces(),
        super::UML_TRACE_ROW => {
            "Permit ptrace(2): set the sysctl kernel.yama.ptrace_scope to 0 or 1, and remove a seccomp \
             filter that refuses ptrace(2)"
        }
        _ => "Run the probe set again",
    };
    with_fact(action, &detail(f, name))
}

fn user_namespaces() -> &'static str {
    "Permit user namespaces: set the sysctl user.max_user_namespaces above 0 (and \
     kernel.unprivileged_userns_clone to 1 where it exists), and remove a seccomp filter that refuses \
     unshare(2) and clone(2)"
}

/// The fix of a rung that holds where one of `rows` holds. The fact is the
/// first row of `rows` that the findings carry.
pub fn of_rung(f: &Findings, rung: Rung, rows: &[&'static str]) -> String {
    let action = match rung {
        Rung::Namespace => user_namespaces(),
        Rung::OverlayChroot => {
            "Give the capability CAP_SYS_CHROOT, or permit user namespaces (the sysctl \
             user.max_user_namespaces above 0), and remove a seccomp filter that refuses chroot(2)"
        }
        Rung::Userland => {
            "Mount /tmp without noexec, or permit memfd_create(2) and an exec of its file (the seccomp \
             filter and the LSM of the caller)"
        }
        _ => "Run the probe set again",
    };
    // `rows` is a constant of the rung and never empty.
    match rows.iter().copied().find(|n| f.get(n).is_some()).or(rows.first().copied()) {
        Some(n) => with_fact(action, &detail(f, n)),
        None => action.to_string(),
    }
}

/// The fix of the PVM tier: the two settings ([`pvm::refusal`]).
pub fn of_pvm(names: pvm::Names, fact: &str) -> String {
    with_fact(&pvm::refusal(names), fact)
}

/// The fix of a rung whose tool the caller looks for; `fact` is what the
/// caller found.
pub fn of_tool(rung: Rung, fact: &str) -> String {
    let action = match rung {
        Rung::Incus => "Start an incus daemon and give this user access to its socket, so that `incus info` answers",
        Rung::Runsc => "Put a runsc binary on PATH, so that `runsc --version` prints a version",
        Rung::Gvx => {
            "Put the rungvx binary of the pin static-pkgs-gvx in the store or on PATH, so that `rungvx info` \
             lists the backend systrap and `rungvx run --help` lists -link-socket and -allow-bind-attach"
        }
        Rung::Uml => {
            "Give the path of a User Mode Linux kernel (a `linux` binary of ARCH=um), so that \
             `linux --version` prints a version"
        }
        _ => "Run the probe set again",
    };
    with_fact(action, fact)
}
