//! The PVM readiness of a host: one verdict with the missing items.
//!
//! The checks of `kvm_pvm` (`hardware_cap_check`) need the CPU flags
//! [`PVM_FLAGS`], no KPTI and no FRED. A host that uses KPTI (the file
//! `meltdown` reads `Mitigation: PTI`) needs `pti=off`; a CPU with the flag
//! `fred` needs `fred=off`. `nokaslr` is not a check of the module.

use super::{HostFacts, Row};

/// The CPU flags that `kvm_pvm` needs.
pub const PVM_FLAGS: &[&str] = &["fsgsbase", "rdtscp", "cx16"];

/// The verdict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readiness {
    /// `kvm_pvm` is loaded now: it passed its own checks.
    pub loaded: bool,
    /// Each item that stops the module from loading; empty where the host
    /// is ready.
    pub missing: Vec<String>,
}

impl Readiness {
    /// The verdict of the facts of a host.
    pub fn of(f: &HostFacts) -> Readiness {
        let mut missing = Vec::new();
        if !f.cpu.read {
            missing.push("/proc/cpuinfo was not read".to_string());
        } else if f.cpu.level.is_none() {
            missing.push("the CPU is not x86-64".to_string());
        } else {
            for flag in PVM_FLAGS.iter().filter(|n| !f.cpu.has(n)) {
                missing.push(format!("the CPU flag {flag}"));
            }
            if f.cpu.has("fred") && !f.cmdline.is("fred", "off") {
                missing.push("fred=off on the command line (the CPU has FRED)".to_string());
            }
        }
        let kpti = f.vulnerabilities.iter().any(|v| v.name == "meltdown" && v.state.starts_with("Mitigation: PTI"));
        if kpti && !f.cmdline.is("pti", "off") {
            missing.push("pti=off on the command line (the host uses KPTI)".to_string());
        }
        Readiness { loaded: f.kvm_pvm_loaded, missing }
    }

    /// The host can load `kvm_pvm`, or has loaded it.
    pub fn ready(&self) -> bool {
        self.loaded || self.missing.is_empty()
    }

    /// One sentence: the verdict and each missing item.
    pub fn reason(&self) -> String {
        if self.loaded {
            "kvm_pvm is loaded".to_string()
        } else if self.missing.is_empty() {
            "the CPU flags and the command line allow kvm_pvm".to_string()
        } else {
            format!("kvm_pvm needs: {}", self.missing.join("; "))
        }
    }

    pub(super) fn row(&self) -> Row {
        Row::new(
            "pvm.ready",
            format!("{}: {}", if self.ready() { "yes" } else { "no" }, self.reason()),
            "/proc/cpuinfo, /proc/cmdline, /sys/devices/system/cpu/vulnerabilities/meltdown, /sys/module/kvm_pvm",
        )
    }
}
