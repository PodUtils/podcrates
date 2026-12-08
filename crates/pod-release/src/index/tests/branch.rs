//! The index of a release of podos: the release workflow of podos signs on
//! the branch `main`, and the commit of the tag binds the index to its
//! version (`podos-YYYYMMDD-SHORT`). The version, the commit and the
//! signer are those of the fixture `podos-20261203-ac8389b`, whose bundle
//! the verifier takes with the same identity (`verify/tests/podos.rs`).

use super::*;
use crate::Identity;

const VERSION: &str = "podos-20261203-ac8389b";
const COMMIT: &str = "ac8389b98756fbee56f1da8c0f32b593bcd40108";

fn who() -> Identity {
    Identity::github_branch("PodUtils/podos", "release.yml", "main")
}

/// The index of the script, as the release workflow of podos writes it.
fn podos() -> Index {
    let mut index = read(WRITTEN).unwrap();
    index.project = "PodUtils/podos".into();
    index.version = VERSION.into();
    index.commit = Some(COMMIT.into());
    index.signature.identity = who().uri;
    index.check().expect("the index of podos is valid");
    index
}

#[test]
fn the_index_of_podos_with_the_commit_of_its_tag_is_signed_as_the_branch() {
    for prefix in ["ac8389b", "ac8389b9", COMMIT] {
        assert_eq!(podos().signed_as(&who().at_commit(prefix)), Ok(()), "{prefix}");
    }
}

/// The verifier takes the bundle of the fixture with the identity that the
/// index takes: one identity binds the files and the index.
#[test]
fn the_identity_of_the_index_verifies_the_podos_fixture() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261203-ac8389b");
    let who = who().at_commit("ac8389b");
    crate::verify::verify_dir(&dir, &who, &crate::Roots::sigstore()).expect("the podos release verifies");
    assert_eq!(podos().signed_as(&who), Ok(()));
}

#[test]
fn an_index_of_a_branch_signer_with_another_commit_fails() {
    let why = podos().signed_as(&who().at_commit("30d303b")).unwrap_err();
    assert!(why.contains(&format!("the commit {COMMIT}, not one that starts with 30d303b")), "{why}");
    let other = Index { commit: Some("30d303b".to_string() + &"0".repeat(33)), ..podos() };
    let why = other.signed_as(&who().at_commit("ac8389b")).unwrap_err();
    assert!(why.contains("not one that starts with ac8389b"), "{why}");
}

#[test]
fn an_index_of_a_branch_signer_with_no_commit_fails() {
    let why = Index { commit: None, ..podos() }.signed_as(&who().at_commit("ac8389b")).unwrap_err();
    assert!(why.contains("names no commit"), "{why}");
    let why = podos().signed_as(&who()).unwrap_err();
    assert!(why.contains("give the commit of its tag"), "{why}");
}

/// The `SHORT` of the version must be a prefix of the commit of the signer:
/// another `SHORT`, a `SHORT` longer than the commit given, or a version
/// with no `SHORT` each fail, and the refusal names both.
#[test]
fn a_version_with_another_short_fails() {
    for (version, prefix) in [
        ("podos-20261203-30d303b", "ac8389b"),
        ("podos-20261203-ac8389b9", "ac8389b"),
        ("podos-20261203", "ac8389b"),
        ("podos-1.0", COMMIT),
    ] {
        let index = Index { version: version.into(), ..podos() };
        let why = index.signed_as(&who().at_commit(prefix)).unwrap_err();
        assert!(why.contains(&format!("the version {version} ends with")), "{version}: {why}");
        assert!(why.contains(&format!("the commit {prefix} of the signer")), "{version}: {why}");
    }
}

/// A tag identity keeps its rule: the tag is the version, and a commit of
/// the index is not needed.
#[test]
fn a_tag_identity_with_another_version_fails() {
    let tag = Identity::github("PodUtils/podos", "release.yml", VERSION);
    let index = Index { signature: Signature { identity: tag.uri.clone(), ..podos().signature }, ..podos() };
    assert_eq!(index.signed_as(&tag), Ok(()));
    assert_eq!(Index { commit: None, ..index.clone() }.signed_as(&tag), Ok(()));
    let other = Identity::github("PodUtils/podos", "release.yml", "podos-20261204-30d303b");
    let moved = Index { signature: Signature { identity: other.uri.clone(), ..index.signature.clone() }, ..index };
    let why = moved.signed_as(&other).unwrap_err();
    assert!(why.contains("at \"podos-20261204-30d303b\""), "{why}");
}

/// The signer of another repository, or at a ref that is no tag and no
/// branch, fails.
#[test]
fn another_repository_or_ref_fails() {
    let podvm = Identity::github_branch("PodUtils/podvm", "release.yml", "main").at_commit("ac8389b");
    let index = Index { signature: Signature { identity: podvm.uri.clone(), ..podos().signature }, ..podos() };
    assert!(index.signed_as(&podvm).unwrap_err().contains("a workflow of \"PodUtils/podvm\""));
    let pull = Identity::github_ref("PodUtils/podos", "release.yml", "refs/pull/1/merge").at_commit("ac8389b");
    let index = Index { signature: Signature { identity: pull.uri.clone(), ..podos().signature }, ..podos() };
    assert!(index.signed_as(&pull).unwrap_err().contains("not at a tag or a branch"));
}
