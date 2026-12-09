//! The roles that podos emits for a kernel, from the manifests of
//! `podos-20261209-20df62d`, and the refusal of a role that podos does not
//! emit: the line of the refusal names the role.

use std::path::{Path, PathBuf};

use super::super::*;
use super::build::refused;

fn podos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261209-20df62d")
}

fn real(name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(podos().join(name)).unwrap()).unwrap()
}

fn read_value(m: &serde_json::Value) -> Manifest {
    let bytes = serde_json::to_vec(m).unwrap();
    read(&bytes, &crate::sha256(&bytes)).unwrap()
}

/// `uml-artifact.json` has the role `bench` (the file `bench.txt` of the
/// build); the reader refused it as an unknown role.
#[test]
fn the_bench_file_of_a_user_mode_linux_kernel_has_the_role_bench() {
    let m = read_value(&real("uml-artifact.json"));
    assert_eq!((m.kind(), m.target.as_str()), (Kind::Kernel, "uml"));
    assert_eq!(m.of_role(Role::Bench).map(|e| e.asset.as_str()).collect::<Vec<_>>(), ["uml-bench.txt"]);
    // A build, an image and a set take no `bench` file.
    assert!(!Role::Bench.of_build() && !Role::Bench.of_image() && !Role::Bench.of_set());
}

/// The guest kernel of the machine tier is the role `kernel` and its
/// `vmlinux` is `kernel_elf`.
#[test]
fn the_pvm_guest_kernel_has_the_roles_that_podos_emits() {
    let m = read_value(&real("pvm-guest-artifact.json"));
    assert_eq!(m.of_role(Role::Kernel).map(|e| e.asset.as_str()).collect::<Vec<_>>(), ["pvm-guest-bzImage"]);
    assert_eq!(m.of_role(Role::KernelElf).count(), 1);
}

/// A role that podos does not emit is an error with its name, not a
/// skipped file: the kit that read `l2_guest_kernel` lost the kernel.
#[test]
fn an_unknown_role_is_an_error_that_names_the_role() {
    for role in ["l2_guest_kernel", "l2_kernel", "l1_host_kernel", "l1_host_modules", "Kernel", ""] {
        let mut m = real("pvm-guest-artifact.json");
        m["files"][1]["role"] = role.into();
        refused(&m, &format!("unknown variant `{role}`"));
    }
}
