//! The 12 manifests of the hypervisors and emulators of the podos release
//! `podos-20261204-30d303b` (`NAME-ARCH-artifact.json`), each pinned by its
//! line of the signed `SHA256SUMS`, and the rules of a build: an unknown
//! role, a role of a kernel, an unsorted list of members, a member with
//! `..`, a linking that is not `static` and a field of a kernel are each
//! refused.

use std::path::{Path, PathBuf};

use super::super::*;
use crate::verify::verify_dir;
use crate::{Identity, Roots};

const TAG: &str = "podos-20261204-30d303b";

/// Each manifest of a build in the release: (target, arch).
const BUILDS: [(&str, &str); 12] = [
    ("arm64emu-user", "amd64"),
    ("arm64emu-user", "arm64"),
    ("cloud-hypervisor", "amd64"),
    ("cloud-hypervisor", "arm64"),
    ("firecracker", "amd64"),
    ("firecracker", "arm64"),
    ("qemu", "amd64"),
    ("qemu", "arm64"),
    ("qemu-pcache", "amd64"),
    ("qemu-pcid", "amd64"),
    ("qemu-pcid", "arm64"),
    ("r64m", "arm64"),
];

fn podos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(TAG)
}

#[test]
fn each_build_manifest_of_a_podos_release_reads_with_the_pin_of_its_sums() {
    let who = Identity::github_branch("PodUtils/podos", "release.yml", "main");
    let checked = verify_dir(&podos(), &who, &Roots::sigstore()).unwrap();
    assert_eq!(checked.files.len(), BUILDS.len());
    for (target, arch) in BUILDS {
        let name = format!("{target}-{arch}-artifact.json");
        let pin = checked.verified.sums.get(&name).unwrap();
        let m = load(&podos().join(&name), &pin).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!((m.kind(), m.target.as_str(), m.arch.as_str()), (Kind::Build, target, arch));
        assert_eq!((m.release.as_str(), m.linking), (TAG, Linking::Static));
        assert!(m.vcpus_max.is_none() && m.tuning.is_none());
        let binaries: Vec<_> = m.of_role(Role::Binary).collect();
        assert!(!binaries.is_empty(), "{name}");
        assert!(binaries.iter().all(|e| e.members.as_ref().is_some_and(|l| !l.is_empty())), "{name}");
        assert_eq!(m.upstream.is_some(), matches!(target, "r64m" | "arm64emu-user"), "{name}");
    }
    let qemu = load(&podos().join("qemu-pcid-arm64-artifact.json"), &pin_of(&checked, "qemu-pcid-arm64")).unwrap();
    assert_eq!(qemu.version.as_deref(), Some("11.1.3"));
    let img = qemu.file("qemu-pcid-img-11.1.3-linux-arm64.tar.gz").unwrap();
    assert_eq!(img.members.as_deref(), Some(&["./bin/qemu-img".to_string()][..]));
    let roles: Vec<_> = [Role::Data, Role::Components, Role::Linked, Role::Source]
        .into_iter()
        .map(|r| qemu.of_role(r).count())
        .collect();
    assert_eq!(roles, [1, 1, 1, 7]);
    let r64m = load(&podos().join("r64m-arm64-artifact.json"), &pin_of(&checked, "r64m-arm64")).unwrap();
    assert_eq!(r64m.commit.as_deref(), Some("d728705374d66982b7e1f4c9bef56fb233db9f17"));
    assert_eq!(r64m.upstream.as_deref(), Some("https://github.com/y6ui3i/r64m"));
    assert!(r64m.build_flags.as_deref().is_some_and(|f| f.starts_with("cargo ")));
}

fn pin_of(checked: &crate::verify::Checked, build: &str) -> [u8; 32] {
    checked.verified.sums.get(&format!("{build}-artifact.json")).unwrap()
}

/// The manifest `qemu-pcid-arm64-artifact.json` of the fixture as JSON.
fn qemu() -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(podos().join("qemu-pcid-arm64-artifact.json")).unwrap()).unwrap()
}

/// `m` with its own pin: refused, with `what` in the text.
#[track_caller]
pub(super) fn refused(m: &serde_json::Value, what: &str) {
    let bytes = serde_json::to_vec(m).unwrap();
    match read(&bytes, &crate::sha256(&bytes)) {
        Err(Error::Refused(why)) => assert!(why.contains(what), "{what}: {why}"),
        other => panic!("{what}: {other:?}"),
    }
}

#[test]
fn a_pinned_build_manifest_that_breaks_a_rule_is_refused() {
    let good = qemu();
    let bytes = serde_json::to_vec(&good).unwrap();
    read(&bytes, &crate::sha256(&bytes)).unwrap();
    // files[1] is the binary `qemu-pcid-img`, files[0] the data archive.
    type Change = fn(&mut serde_json::Value);
    let changes: [(&str, Change); 16] = [
        ("unknown variant `firmware`", |m| m["files"][0]["role"] = "firmware".into()),
        ("not a role of a Build manifest", |m| m["files"][0]["role"] = "kernel".into()),
        ("not sorted", |m| m["files"][1]["members"] = serde_json::json!(["./bin/z", "./bin/a"])),
        ("not sorted", |m| m["files"][1]["members"] = serde_json::json!(["./bin/a", "./bin/a"])),
        ("not a relative path", |m| m["files"][1]["members"] = serde_json::json!(["./bin/../../etc/x"])),
        ("not a relative path", |m| m["files"][1]["members"] = serde_json::json!(["/bin/qemu-img"])),
        ("not a relative path", |m| m["files"][1]["members"] = serde_json::json!(["./bin//qemu-img"])),
        ("has no members", |m| m["files"][1]["members"] = serde_json::json!([])),
        ("has no members", |m| drop(m["files"][1].as_object_mut().unwrap().remove("members"))),
        ("its role is not binary", |m| m["files"][0]["members"] = serde_json::json!(["./a"])),
        ("not static", |m| m["linking"] = "none".into()),
        ("unknown variant `dynamic`", |m| m["linking"] = "dynamic".into()),
        ("a field of a kernel", |m| m["vcpus_max"] = 1.into()),
        ("not all of upstream", |m| m["commit"] = "d728705374d66982b7e1f4c9bef56fb233db9f17".into()),
        ("unknown field", |m| m["files"][1]["mode"] = "0755".into()),
        ("not a name", |m| m["version"] = "".into()),
    ];
    for (what, change) in changes {
        let mut m = good.clone();
        change(&mut m);
        refused(&m, what);
    }
}

#[test]
fn the_upstream_of_a_build_is_checked() {
    let mut good = qemu();
    good["upstream"] = "https://github.com/y6ui3i/r64m".into();
    good["commit"] = "d728705374d66982b7e1f4c9bef56fb233db9f17".into();
    good["build_flags"] = "cargo build".into();
    let bytes = serde_json::to_vec(&good).unwrap();
    assert!(read(&bytes, &crate::sha256(&bytes)).is_ok());
    let mut m = good.clone();
    m["commit"] = "d728705".into();
    refused(&m, "not 40 lowercase hex");
    let mut m = good.clone();
    m["upstream"] = "http://github.com/y6ui3i/r64m".into();
    refused(&m, "not an https:// URL");
}

/// A kernel manifest takes no role and no field of a build.
#[test]
fn a_kernel_manifest_takes_no_item_of_a_build() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, _) = super::three(dir.path());
    let good: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let mut m = good.clone();
    m["files"][0]["role"] = "binary".into();
    refused(&m, "not a role of a Kernel manifest");
    let mut m = good.clone();
    m["upstream"] = "https://example.org/x".into();
    refused(&m, "a field of a build");
    let mut m = good;
    m.as_object_mut().unwrap().remove("tuning");
    refused(&m, "gives no tuning");
}
