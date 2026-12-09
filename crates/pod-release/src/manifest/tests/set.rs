//! The 8 manifests of the images and the sets of the podos release
//! `podos-20261208-22f8048` (`IMAGE-ARCH-artifact.json`,
//! `set-ARCH-artifact.json`), each pinned by its line of the signed
//! `SHA256SUMS`, the digest of each set, and the rules of an image and of a
//! set: each refusal is a changed value of a real manifest.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::super::*;
use crate::verify::verify_dir;
use crate::{Identity, Roots};

const TAG: &str = "podos-20261208-22f8048";
const IMAGES: [&str; 3] = ["agent-box", "agent-box-dev", "host"];
/// The digest that podos measured for each set.
const DIGESTS: [(&str, &str, usize); 2] = [
    ("amd64", "b4f06a6da669f877897b65d2eb5ca36764577c94c097d696c63481d7d6a58a86", 12),
    ("arm64", "fbe9e10fa461db9d44a8598111e8685e0ff8e4c3d349a91b9c7bea33d58b7603", 3),
];

fn podos() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(TAG)
}

fn json_of(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(podos().join(format!("{name}-artifact.json"))).unwrap()).unwrap()
}

fn parse(m: &Value) -> Result<Manifest, Error> {
    let bytes = serde_json::to_vec(m).unwrap();
    read(&bytes, &crate::sha256(&bytes))
}

/// `m` with its own pin: refused, with `what` in the text.
#[track_caller]
fn refused(m: &Value, what: &str) {
    match parse(m) {
        Err(Error::Refused(why)) => assert!(why.contains(what), "{what}: {why}"),
        other => panic!("{what}: {other:?}"),
    }
}

/// `set` with the `set_digest` of its files, as podos writes it.
fn redigest(set: &mut Value) {
    let files: Vec<Entry> = serde_json::from_value::<Vec<Value>>(set["files"].clone())
        .unwrap()
        .into_iter()
        .map(|f| Entry {
            role: Role::Kernel,
            asset: f["asset"].as_str().unwrap().into(),
            size: 0,
            sha256: f["sha256"].as_str().unwrap().into(),
            members: None,
        })
        .collect();
    set["set_digest"] = set_digest(&files).into();
}

#[test]
fn the_images_and_sets_of_a_podos_release_read_with_the_pin_of_its_sums() {
    let who = Identity::github_branch("PodUtils/podos", "release.yml", "main").at_commit("22f8048");
    let checked = verify_dir(&podos(), &who, &Roots::sigstore()).unwrap();
    assert_eq!(checked.files.len(), 9);
    let pin = |name: &str| checked.verified.sums.get(&format!("{name}-artifact.json")).unwrap();
    for (arch, digest, qualified) in DIGESTS {
        let set = load(&podos().join(format!("set-{arch}-artifact.json")), &pin(&format!("set-{arch}"))).unwrap();
        assert_eq!((set.kind(), set.target.clone(), set.linking), (Kind::Set, format!("set-{arch}"), Linking::None));
        assert_eq!(set.release, TAG);
        assert_eq!(set.set_digest.as_deref(), Some(digest));
        assert_eq!(set_digest(&set.files), digest);
        assert_eq!(set.set_pinned(digest).unwrap(), digest);
        assert_eq!(set.qualified().count(), qualified);
        assert!(set.qualified().all(|t| t.kernel_asset.is_some() && t.cmdline.is_some()));
        for profile in IMAGES {
            let name = format!("{profile}-{arch}");
            let image = load(&podos().join(format!("{name}-artifact.json")), &pin(&name)).unwrap();
            assert_eq!((image.kind(), image.target.as_str(), image.release.as_str()), (Kind::Image, profile, TAG));
            assert_eq!(image.of_role(Role::Ext4Zst).count(), 1);
            assert!(image.of_role(Role::Rung).count() >= 1);
            set.agrees_with(&image).unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}

#[test]
fn the_tuples_of_the_sets_are_read() {
    let amd64 = parse(&json_of("set-amd64")).unwrap();
    assert_eq!(amd64.tuples.as_ref().map(Vec::len), Some(21));
    assert_eq!(amd64.kernels.as_ref().map(|k| k.len()), Some(5));
    let uml: Vec<_> = amd64.pairs("host", "uml").map(|t| (t.kernel.as_str(), t.format, t.status)).collect();
    assert_eq!(uml.len(), 4);
    assert!(uml.contains(&("uml", Format::Ext4Zst, Status::Qualified)));
    assert!(uml.contains(&("uml", Format::Erofs, Status::Unqualified)));
    let arm64 = parse(&json_of("set-arm64")).unwrap();
    let kvm: Vec<_> = arm64.pairs("agent-box", "kvm").map(|t| t.status).collect();
    assert_eq!(kvm, [Status::Unqualified]);
    let boot = arm64.qualified().next().unwrap();
    assert_eq!(
        (boot.proof.as_deref(), boot.console.as_str(), boot.trust, boot.init.as_str()),
        (Some("boot"), "ttyAMA0", Trust::UntrustedSandbox, "image")
    );
    let image = parse(&json_of("agent-box-arm64")).unwrap();
    assert_eq!(
        image.oci.as_ref().map(|o| o.reference.as_str()),
        Some("ghcr.io/podutils/podos/agent-box:debian13-arm64")
    );
    assert_eq!(image.rungs.as_deref(), Some(&["tcg".to_string()][..]));
}

/// A changed byte of a manifest has another pin; a changed digest of the
/// caller is refused too.
#[test]
fn a_set_manifest_or_a_set_digest_that_was_changed_is_refused() {
    let who = Identity::github_branch("PodUtils/podos", "release.yml", "main");
    let checked = verify_dir(&podos(), &who, &Roots::sigstore()).unwrap();
    let pin = checked.verified.sums.get("set-arm64-artifact.json").unwrap();
    let mut bytes = std::fs::read(podos().join("set-arm64-artifact.json")).unwrap();
    assert!(read(&bytes, &pin).is_ok());
    let at = bytes.windows(10).position(|w| w == b"set_digest").unwrap() + 15;
    bytes[at] = if bytes[at] == b'0' { b'1' } else { b'0' };
    assert!(matches!(read(&bytes, &pin), Err(Error::Refused(ref why)) if why.contains("pinned")));
    // The same change with its own pin: the digest of the files disagrees.
    let own = crate::sha256(&bytes);
    assert!(
        matches!(read(&bytes, &own), Err(Error::Refused(ref why)) if why.contains("but the files of the set have"))
    );
    // The pin of the caller is another digest.
    let set = parse(&json_of("set-arm64")).unwrap();
    let other = &DIGESTS[0].1;
    assert!(matches!(set.set_pinned(other), Err(Error::Refused(ref why)) if why.contains("not the pinned")));
    let image = parse(&json_of("host-arm64")).unwrap();
    assert!(matches!(image.set_pinned(DIGESTS[1].1), Err(Error::Refused(ref why)) if why.contains("not a set")));
}

type Change = fn(&mut Value);

#[test]
fn an_image_manifest_that_breaks_a_rule_is_refused() {
    let good = json_of("agent-box-amd64");
    parse(&good).unwrap();
    let changes: [(&str, Change); 20] = [
        ("unknown variant `kernel`", |m| m["kind"] = "kernel".into()),
        ("unknown variant `oci`", |m| m["files"][0]["role"] = "oci".into()),
        ("not a role of a Image manifest", |m| m["files"][0]["role"] = "kernel".into()),
        ("unknown variant `public`", |m| m["trust"] = "public".into()),
        ("gives no trust", |m| drop(m.as_object_mut().unwrap().remove("trust"))),
        ("gives no oci", |m| drop(m.as_object_mut().unwrap().remove("oci"))),
        ("not sha256: and 64", |m| m["oci"]["manifest_digest"] = "sha1:abc".into()),
        ("not sha256: and 64", |m| m["oci"]["manifest_digest"] = "sha256:ABC".into()),
        ("not a registry name", |m| m["oci"]["reference"] = "agent box".into()),
        ("unknown field", |m| m["oci"]["tag"] = "x".into()),
        ("gives no erofs algorithm", |m| m["erofs_algorithms"] = json!([])),
        ("not a name of lowercase", |m| m["erofs_algorithms"] = json!(["LZ4"])),
        ("not amd64 or arm64", |m| m["arch"] = "x86".into()),
        ("not none", |m| m["linking"] = "static".into()),
        ("a field of a kernel or a build", |m| m["vcpus_max"] = 1.into()),
        ("a field of a set", |m| m["set_digest"] = DIGESTS[0].1.into()),
        ("more than one file of the role", |m| m["files"][3]["role"] = "oci_archive".into()),
        ("not of a rung in `rungs`", |m| m["rungs"] = json!(["container", "kvm"])),
        ("has no file of the role rung", |m| m["rungs"].as_array_mut().unwrap().push("pvm".into())),
        ("names the manifest twice", |m| m["files"][1]["asset"] = m["files"][0]["asset"].clone()),
    ];
    for (what, change) in changes {
        let mut m = good.clone();
        change(&mut m);
        let what = if what == "names the manifest twice" { "twice" } else { what };
        refused(&m, what);
    }
}

#[test]
fn a_set_manifest_that_breaks_a_rule_is_refused() {
    let good = json_of("set-amd64");
    parse(&good).unwrap();
    // tuples[0] is a qualified pair of agent-box with the ext4 image of
    // the kernel `uml`; the last pairs are not qualified.
    let at = good["tuples"].as_array().unwrap().iter().position(|t| t["status"] == "unqualified").unwrap();
    let changes: [(&str, Change); 21] = [
        ("but the files of the set have", |m| m["set_digest"] = DIGESTS[1].1.into()),
        ("but the files of the set have", |m| m["files"][0]["sha256"] = DIGESTS[1].1.into()),
        ("is not 64 lowercase", |m| m["set_digest"] = "ABC".into()),
        ("is not 64 lowercase", |m| drop(m.as_object_mut().unwrap().remove("set_digest"))),
        ("is not set-amd64", |m| m["target"] = "set-arm64".into()),
        ("a field of an image", |m| m["trust"] = "trusted_host".into()),
        ("not a file of the role kernel", |m| {
            m["kernels"]["agent-box-amd64.erofs"] = m["kernels"]["uml-linux"].clone()
        }),
        ("not a name", |m| m["kernels"]["uml-linux"]["ikconfig"] = "".into()),
        ("unknown field", |m| m["kernels"]["uml-linux"]["modules"] = 1.into()),
        ("has no kernels", |m| m["kernels"] = json!({})),
        ("has no tuples", |m| m["tuples"] = json!([])),
        ("not a file of the role of its format", |m| m["files"][0]["role"] = "oci_archive".into()),
        ("unknown variant `squashfs`", |m| m["tuples"][0]["format"] = "squashfs".into()),
        ("unknown variant `booted`", |m| m["tuples"][0]["status"] = "booted".into()),
        ("lacks proof, evidence", |m| drop(m["tuples"][0].as_object_mut().unwrap().remove("cmdline"))),
        ("control character", |m| m["tuples"][0]["cmdline"] = "root=/dev/vda\nrw".into()),
        ("is not the kernel", |m| m["tuples"][0]["kernel_asset"] = "uml-smp-linux".into()),
        ("not a file of the role of its format", |m| m["tuples"][0]["image_asset"] = "native-x86_64-bzImage".into()),
        ("twice", |m| m["tuples"][1] = m["tuples"][0].clone()),
        ("is not in `kernels`", |m| m["tuples"][0]["kernel"] = "bsd".into()),
        ("an EROFS file that the kernel cannot read", |m| {
            let t = m["tuples"]
                .as_array()
                .unwrap()
                .iter()
                .position(|t| t["format"] == "erofs" && t["status"] == "qualified");
            let t = t.unwrap();
            m["tuples"][t]["erofs"]["compatible"] = false.into();
            m["tuples"][t]["erofs"]["missing"] = json!(["zstd"]);
        }),
    ];
    for (what, change) in changes {
        let mut m = good.clone();
        change(&mut m);
        // A change of the files keeps its digest right when the rule is not
        // the digest.
        if !what.contains("files of the set") && !what.contains("64 lowercase") && what != "is not set-amd64" {
            redigest(&mut m);
        }
        refused(&m, what);
    }
    let tail: [(&str, Change); 4] = [
        ("gives no reason", |m| drop(m["tuples"][0].as_object_mut().unwrap().remove("reason"))),
        ("has a proof, evidence or cmdline", |m| m["tuples"][0]["proof"] = "boot".into()),
        ("does not agree with its erofs fit", |m| m["tuples"][0]["status"] = "incompatible".into()),
        ("`compatible` that disagrees", |m| m["tuples"][0]["erofs"]["compatible"] = false.into()),
    ];
    for (what, change) in tail {
        let mut m = good.clone();
        // Make `tuples[0]` the unqualified pair at `at`.
        let pair = m["tuples"][at].clone();
        m["tuples"][0] = pair;
        change(&mut m);
        refused(&m, what);
    }
}

#[test]
fn a_kernel_or_a_build_manifest_takes_no_field_of_an_image_or_a_set() {
    let dir = tempfile::tempdir().unwrap();
    let (bytes, _) = super::three(dir.path());
    let good: Value = serde_json::from_slice(&bytes).unwrap();
    for (field, value) in
        [("trust", json!("trusted_host")), ("rungs", json!(["tcg"])), ("set_digest", json!(DIGESTS[0].1))]
    {
        let mut m = good.clone();
        m[field] = value;
        refused(&m, "has a field of an image or a set");
    }
    let mut m = good;
    m["kind"] = "image".into();
    m["arch"] = "amd64".into();
    m["linking"] = "none".into();
    refused(&m, "a field of a kernel or a build");
}

#[test]
fn a_set_that_does_not_agree_with_its_image_is_refused() {
    let set = parse(&json_of("set-amd64")).unwrap();
    let image = json_of("host-amd64");
    set.agrees_with(&parse(&image).unwrap()).unwrap();
    type Edit = fn(&mut Value);
    let edits: [(&str, Edit); 4] = [
        ("is not the file of the image", |m| m["files"][2]["sha256"] = DIGESTS[1].1.into()),
        ("is not the file of the image", |m| m["files"][2]["size"] = 1.into()),
        ("is of another release", |m| m["release"] = "podos-20261203-ac8389b".into()),
        ("is not the trust of the image", |m| m["trust"] = "untrusted_sandbox".into()),
    ];
    for (what, edit) in edits {
        let mut m = image.clone();
        edit(&mut m);
        let got = set.agrees_with(&parse(&m).unwrap());
        assert!(got.as_ref().is_err_and(|e| e.contains(what)), "{what}: {got:?}");
    }
    // The evidence of a pair is no rung file of the image.
    let mut changed = json_of("set-amd64");
    let at =
        changed["tuples"].as_array().unwrap().iter().position(|t| t["profile"] == "host" && t["status"] == "qualified");
    changed["tuples"][at.unwrap()]["evidence"] = "host-amd64.oci.tar".into();
    let got = parse(&changed).unwrap().agrees_with(&parse(&image).unwrap());
    assert!(got.as_ref().is_err_and(|e| e.contains("is no rung file of the image")), "{got:?}");
    // An image of another architecture, and a set with a set.
    let arm = parse(&json_of("host-arm64")).unwrap();
    assert!(set.agrees_with(&arm).is_err_and(|e| e.contains("another release or arch")));
    assert!(set.agrees_with(&set).is_err_and(|e| e.contains("takes a set and an image")));
}
