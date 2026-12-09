//! The kernel manifest `pvm-host-artifact.json` of the podos release
//! `podos-20261208-22f8048`, with its field `host_notes`, pinned by its
//! line of the signed `SHA256SUMS`. Each refusal is a changed value of the
//! real manifest.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::*;
use crate::verify::verify_dir;
use crate::{Identity, Roots};

const FILE: &str = "pvm-host-artifact.json";

fn podos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261208-22f8048")
}

fn real() -> Value {
    serde_json::from_slice(&std::fs::read(podos().join(FILE)).unwrap()).unwrap()
}

/// `m` with its own pin: refused, with `what` in the text.
#[track_caller]
fn refused(m: &Value, what: &str) {
    let bytes = serde_json::to_vec(m).unwrap();
    match read(&bytes, &crate::sha256(&bytes)) {
        Err(Error::Refused(why)) => assert!(why.contains(what), "{what}: {why}"),
        other => panic!("{what}: {other:?}"),
    }
}

#[test]
fn the_host_notes_of_the_pvm_host_kernel_read_with_the_pin_of_the_sums() {
    let who = Identity::github_branch("PodUtils/podos", "release.yml", "main").at_commit("22f8048");
    let checked = verify_dir(&podos(), &who, &Roots::sigstore()).unwrap();
    let pin = checked.verified.sums.get(FILE).unwrap();
    let m = load(&podos().join(FILE), &pin).unwrap();
    assert_eq!(
        (m.kind(), m.target.as_str(), m.arch.as_str(), m.vcpus_max),
        (Kind::Kernel, "pvm-host", "x86", Some(64))
    );
    let notes = m.host_notes.as_ref().unwrap();
    assert_eq!((notes.module.as_str(), notes.grade.as_str()), ("kvm-pvm", "pvm_vm"));
    assert_eq!(notes.module_conflicts, ["kvm-intel", "kvm-amd"]);
    assert_eq!(notes.cpu_features, ["fsgsbase", "rdtscp", "cx16"]);
    let options: Vec<&str> = notes.cmdline.iter().map(|c| c.option.as_str()).collect();
    assert_eq!(options, ["pti=off", "fred=off"]);
    assert_eq!(notes.cmdline_not_needed[0].option, "nokaslr");
    // The pin of a changed byte is refused.
    let mut bytes = std::fs::read(podos().join(FILE)).unwrap();
    let at = bytes.windows(7).position(|w| w == b"pti=off").unwrap();
    bytes[at] = b'q';
    assert!(matches!(read(&bytes, &pin), Err(Error::Refused(ref why)) if why.contains("pinned")));
}

#[test]
fn host_notes_with_an_unknown_or_a_missing_field_are_refused() {
    let mut m = real();
    m["host_notes"]["extra"] = 1.into();
    refused(&m, "unknown field `extra`");
    let mut m = real();
    m["host_notes"]["cmdline"][0]["extra"] = 1.into();
    refused(&m, "unknown field `extra`");
    let mut m = real();
    m["host_notes"]["cmdline_not_needed"][0]["when"] = "x".into();
    refused(&m, "unknown field `when`");
    let mut m = real();
    m["host_notes"].as_object_mut().unwrap().remove("module");
    refused(&m, "missing field `module`");
    let mut m = real();
    m["host_notes"]["cpu_features"] = json!("fsgsbase");
    refused(&m, "invalid type");
}

#[test]
fn only_a_kernel_has_host_notes() {
    let notes = real()["host_notes"].clone();
    // A build.
    let qemu = podos().join("../podos-20261204-30d303b/qemu-amd64-artifact.json");
    let mut m: Value = serde_json::from_slice(&std::fs::read(qemu).unwrap()).unwrap();
    m["host_notes"] = notes.clone();
    refused(&m, "field of a kernel");
    // An image and a set.
    for name in ["host-amd64", "set-amd64"] {
        let mut m: Value =
            serde_json::from_slice(&std::fs::read(podos().join(format!("{name}-artifact.json"))).unwrap()).unwrap();
        m["host_notes"] = notes.clone();
        refused(&m, "field of a kernel");
    }
}
