//! The files of the podos release `podos-20261203-ac8389b` as its release
//! published them: `SHA256SUMS`, its bundle, `lkl-artifact.json` and
//! `lkl-BUILDINFO.txt`. The release workflow of podos signs on the branch
//! `main`, not on a tag, and the release has no `release-index.json`. The
//! verifier takes the release with the branch identity; one changed byte of
//! an asset, and another workflow, branch or repository, each fail. The
//! commit of the tag binds the files to the release: the files of the
//! release `podos-20261204-30d303b` fail with the commit of the other tag.

use std::path::{Path, PathBuf};

use pod_testkit::tamper::flip;

use super::super::*;

const ASSETS: [&str; 2] = ["lkl-artifact.json", "lkl-BUILDINFO.txt"];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261203-ac8389b")
}

fn who() -> Identity {
    Identity::github_branch("PodUtils/podos", "release.yml", "main")
}

/// A copy of the fixtures in a new directory, with `change` applied.
fn copy(change: impl Fn(&Path)) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for name in [SUMS, BUNDLE].into_iter().chain(ASSETS) {
        std::fs::copy(fixtures().join(name), dir.path().join(name)).unwrap();
    }
    change(dir.path());
    dir
}

#[test]
fn the_branch_identity_names_the_ref_of_the_branch() {
    assert_eq!(who().uri, "https://github.com/PodUtils/podos/.github/workflows/release.yml@refs/heads/main");
    assert_eq!(Identity::github("O/R", "w.yml", "v1"), Identity::github_ref("O/R", "w.yml", "refs/tags/v1"));
}

#[test]
fn the_published_podos_release_verifies_with_its_branch_identity() {
    let dir = copy(|_| {});
    let checked = verify_dir(dir.path(), &who(), &Roots::sigstore()).expect("the podos release verifies");
    assert_eq!(checked.files, ["lkl-BUILDINFO.txt", "lkl-artifact.json"]);
    assert_eq!(checked.missing.len(), 98, "{:?}", checked.missing);
    assert!(checked.index.is_none());
    assert_eq!(checked.verified.logged.index, 4225709984);
    let all = verify_files(dir.path(), &who(), &Roots::sigstore(), Which::All);
    assert!(matches!(all, Err(Error::NotFound(_))), "{all:?}");
    let named = ["lkl-artifact.json".to_string()];
    let one = verify_files(dir.path(), &who(), &Roots::sigstore(), Which::Named(&named)).unwrap();
    assert_eq!(one.files, ["lkl-artifact.json"]);
}

#[test]
fn one_changed_byte_of_a_podos_asset_fails() {
    for name in ASSETS {
        for at in [0, 400, usize::MAX] {
            let dir = copy(|d| flip(&d.join(name), at));
            match verify_dir(dir.path(), &who(), &Roots::sigstore()) {
                Err(Error::Refused(why)) => assert!(why.contains(&format!("the SHA-256 of {name} is")), "{why}"),
                other => panic!("{name} at {at}: {other:?}"),
            }
        }
    }
}

#[test]
fn another_signer_of_podos_fails() {
    let dir = copy(|_| {});
    for other in [
        Identity::github_branch("PodUtils/podos", "ci.yml", "main"),
        Identity::github_branch("PodUtils/podos", "release.yml", "dev"),
        Identity::github_branch("PodUtils/podvm", "release.yml", "main"),
        Identity::github("PodUtils/podos", "release.yml", "main"),
        Identity::github("PodUtils/podos", "release.yml", "podos-20261203-ac8389b"),
        Identity { issuer: "https://gitlab.com".into(), ..who() },
    ] {
        match verify_dir(dir.path(), &other, &Roots::sigstore()) {
            Err(Error::Refused(why)) => assert!(why.contains("the signature of SHA256SUMS"), "{other:?}: {why}"),
            got => panic!("{other:?}: {got:?}"),
        }
    }
}

/// The directory of the release `podos-20261204-30d303b`: `SHA256SUMS`,
/// its bundle and the manifests of its builds.
fn newer() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/podos-20261204-30d303b")
}

/// The leaf names the commit of the run: the commit of the tag binds the
/// files of the branch signer to the tag. The files of another release of
/// the branch fail.
#[test]
fn the_commit_of_the_tag_binds_a_podos_release() {
    let dir = copy(|_| {});
    for prefix in ["ac8389b", "ac8389b98756fbee56f1da8c0f32b593bcd40108"] {
        verify_dir(dir.path(), &who().at_commit(prefix), &Roots::sigstore()).expect(prefix);
    }
    verify_dir(&newer(), &who().at_commit("30d303b"), &Roots::sigstore()).expect("the newer release verifies");
    // The files of each release, with the commit of the other tag.
    for (dir, prefix) in [(dir.path(), "30d303b"), (newer().as_path(), "ac8389b")] {
        match verify_dir(dir, &who().at_commit(prefix), &Roots::sigstore()) {
            Err(Error::Refused(why)) => assert!(why.contains(&format!("starts with {prefix}")), "{why}"),
            got => panic!("{prefix}: {got:?}"),
        }
    }
}

#[test]
fn a_commit_prefix_of_another_form_is_refused() {
    let dir = copy(|_| {});
    for prefix in ["ac8389", "", "AC8389B", "ac8389g", "ac8389b98756fbee56f1da8c0f32b593bcd401080"] {
        match verify_dir(dir.path(), &who().at_commit(prefix), &Roots::sigstore()) {
            Err(Error::Refused(why)) => assert!(why.contains("not 7 to 40 lowercase hex"), "{prefix:?}: {why}"),
            got => panic!("{prefix:?}: {got:?}"),
        }
    }
}
