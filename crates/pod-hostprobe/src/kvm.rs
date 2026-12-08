//! The module that gives `/dev/kvm`, and the grade of a guest under it.
//!
//! The `/dev/kvm` of `kvm_pvm` is the same node (10:232, group `kvm`) as
//! the node of hardware KVM, and `open(/dev/kvm, O_RDWR)` succeeds on both.
//! PVM (paravirtualized KVM) runs a PVM guest kernel with no VMX or SVM;
//! the guest kernel and the host share the CPU in a way that hardware KVM
//! does not (no clear of the CPU buffers on the guest entry). Thus the node
//! does not tell the two apart: the loaded modules under `/sys/module` do,
//! and a guest under PVM has the grade `pvm_vm`, never `hardware_vm`.
//!
//! Fail safe: where `/sys/module` does not tell, the backend is
//! [`Backend::Unknown`] and its grade is not `hardware_vm`. Where `kvm_pvm`
//! and a hardware module are both loaded, the backend is PVM: the weaker
//! claim wins.
//!
//! The KVM leg of [`crate::machine`] tells whether the device runs a guest;
//! this module tells which module gives it.

use std::path::Path;

/// The module that gives `/dev/kvm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
    /// `kvm_intel` (VMX) or `kvm_amd` (SVM), or the built-in KVM of a host
    /// that is not x86_64.
    Hardware(&'static str),
    /// `kvm_pvm`: KVM with no hardware virtualization.
    Pvm,
    /// `/sys/module` names none of them.
    Unknown,
}

impl Backend {
    /// The word of the backend in a report: `hardware`, `pvm` or `unknown`.
    pub fn word(self) -> &'static str {
        match self {
            Backend::Hardware(_) => "hardware",
            Backend::Pvm => "pvm",
            Backend::Unknown => "unknown",
        }
    }

    /// The module of the backend, where one is known.
    pub fn module(self) -> Option<&'static str> {
        match self {
            Backend::Hardware(m) => Some(m),
            Backend::Pvm => Some("kvm_pvm"),
            Backend::Unknown => None,
        }
    }
}

/// The backend of `/dev/kvm` from the sysfs root `sys` (`/sys` on a host,
/// a directory in a test). `x86` is true on an x86_64 host: PVM exists only
/// there, and the KVM of another host is built in.
pub fn backend_at(sys: &Path, x86: bool) -> Backend {
    let loaded = |m: &str| sys.join("module").join(m).is_dir();
    if !x86 {
        return Backend::Hardware("kvm");
    }
    if loaded("kvm_pvm") {
        return Backend::Pvm;
    }
    match ["kvm_intel", "kvm_amd"].into_iter().find(|m| loaded(m)) {
        Some(m) => Backend::Hardware(m),
        None => Backend::Unknown,
    }
}

/// The backend of `/dev/kvm` of this host.
pub fn backend() -> Backend {
    backend_at(Path::new("/sys"), cfg!(target_arch = "x86_64"))
}

/// The grade of a guest: `kvm` is true where the guest runs under KVM,
/// false under TCG. The words are `emulated_vm`, `hardware_vm`, `pvm_vm`
/// and `unknown_vm`.
pub fn grade(kvm: bool, b: Backend) -> &'static str {
    match (kvm, b) {
        (false, _) => "emulated_vm",
        (true, Backend::Hardware(_)) => "hardware_vm",
        (true, Backend::Pvm) => "pvm_vm",
        (true, Backend::Unknown) => "unknown_vm",
    }
}

/// The words of a guest under KVM of the backend `b`, for a notice of the
/// machine tier and the text of a probe.
pub fn says(b: Backend) -> &'static str {
    match b {
        Backend::Hardware(_) => "hardware virtualization",
        Backend::Pvm => "PVM from kvm_pvm: paravirtualized, no hardware virtualization; use it for trusted code only",
        Backend::Unknown => {
            "/sys/module names no kvm_intel, kvm_amd or kvm_pvm, so the probe does not claim hardware \
             virtualization"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One table: the modules of a made-up `/sys/module`, the host, and the
    /// backend and grade that follow. A PVM node never has the grade of
    /// hardware.
    #[test]
    fn the_backend_of_dev_kvm_follows_the_loaded_modules() {
        let base = std::env::temp_dir().join(format!("pod-hostprobe-kvm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let cases: &[(&[&str], bool, Backend, &str)] = &[
            (&["kvm", "kvm_intel"], true, Backend::Hardware("kvm_intel"), "hardware_vm"),
            (&["kvm", "kvm_amd"], true, Backend::Hardware("kvm_amd"), "hardware_vm"),
            (&["kvm", "kvm_pvm"], true, Backend::Pvm, "pvm_vm"),
            (&["kvm", "kvm_intel", "kvm_pvm"], true, Backend::Pvm, "pvm_vm"),
            (&["kvm"], true, Backend::Unknown, "unknown_vm"),
            (&[], true, Backend::Unknown, "unknown_vm"),
            (&[], false, Backend::Hardware("kvm"), "hardware_vm"),
        ];
        for (i, (mods, x86, want, grade_word)) in cases.iter().enumerate() {
            let sys = base.join(i.to_string());
            std::fs::create_dir_all(sys.join("module")).unwrap();
            for m in *mods {
                std::fs::create_dir_all(sys.join("module").join(m)).unwrap();
            }
            let got = backend_at(&sys, *x86);
            assert_eq!(got, *want, "case {i}: {mods:?}");
            assert_eq!(grade(true, got), *grade_word, "case {i}");
            assert_eq!(grade(false, got), "emulated_vm", "case {i}");
            assert_eq!(
                says(got).contains("hardware virtualization") && !says(got).contains("no "),
                matches!(got, Backend::Hardware(_)),
                "case {i}: {}",
                says(got)
            );
            assert_eq!(got.module().is_some(), got != Backend::Unknown, "case {i}");
        }
        // No sysfs at all: the weakest claim.
        assert_eq!(backend_at(&base.join("none"), true), Backend::Unknown);
        let _ = std::fs::remove_dir_all(&base);
    }
}
