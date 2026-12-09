//! The latest release of podos against a stand-in of GitHub on the
//! loopback that serves the real files of `podos-20261209-1fe6766` (its
//! release index, `SHA256SUMS`, its bundle and its two set manifests) and
//! the signed `SHA256SUMS` of `podos-20261208-22f8048`. The pointer goes
//! through a redirect to a signed URL, as GitHub does.

use std::path::PathBuf;
use std::sync::Arc;

use pod_testkit::stand::{Answer, Request, Stand, http};

use super::*;
use crate::fetch::test_client as client;

const TAG: &str = "podos-20261209-1fe6766";
const COMMIT: &str = "1fe67668c522865ec4b4ded8e1d5c02ba7e613eb";
const OLD: &str = "podos-20261208-22f8048";
const OLD_COMMIT: &str = "22f80486970272f07b0aacd924b87015aaf5bd4b";

fn fixture(tag: &str, name: &str) -> Option<Vec<u8>> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(tag).join(name)).ok()
}

/// The files of a release: `TAG` gives its files; `OLD` its sums and bundle.
type Files = Arc<dyn Fn(&str, &str) -> Option<Vec<u8>> + Send + Sync>;

fn published() -> Files {
    Arc::new(|tag, name| match (tag, name) {
        (TAG, "release-index.json" | "SHA256SUMS" | "SHA256SUMS.sigstore.json")
        | (TAG, "set-amd64-artifact.json" | "set-arm64-artifact.json")
        | (OLD, "SHA256SUMS" | "SHA256SUMS.sigstore.json") => fixture(tag, name),
        _ => None,
    })
}

/// The stand-in: the pointer `pointer` at the URL of the latest release
/// (through a redirect), and the files of each release through `files`.
fn github(pointer: Vec<u8>, files: Files) -> Stand {
    http(move |req: &Request| {
        let path = req.path();
        if path == "/PodUtils/podos/releases/latest/download/release-index.json" {
            return Answer::new(302, "").header("Location", "/assets/pointer?sig=SECRET&exp=1");
        }
        if path == "/assets/pointer" {
            return Answer::new(200, pointer.clone());
        }
        let rest = path.strip_prefix("/PodUtils/podos/releases/download/").and_then(|r| r.split_once('/'));
        match rest.and_then(|(tag, name)| files(tag, name)) {
            Some(body) => Answer::new(200, body),
            None => Answer::new(404, "Not Found"),
        }
    })
    .expect("a stand-in")
}

fn source(stand: &Stand) -> Source {
    let at = format!("http://127.0.0.1:{}", stand.port());
    Source { api: at.clone(), web: at, ..Source::github("PodUtils/podos", "release.yml") }
}

fn good_pointer() -> Vec<u8> {
    fixture(TAG, "release-index.json").unwrap()
}

/// `bytes` with `from` replaced by `to`, once at least.
fn edited(bytes: &[u8], from: &str, to: &str) -> Vec<u8> {
    let text = String::from_utf8(bytes.to_vec()).unwrap();
    assert!(text.contains(from), "{from}");
    text.replacen(from, to, 1).into_bytes()
}

async fn run(pointer: Vec<u8>, files: Files, branch: &str, arches: &[&str]) -> Result<Resolved, Error> {
    let stand = github(pointer, files);
    let fetcher = Fetcher::new(client()).allow_plain_http();
    resolve(&fetcher, &source(&stand), branch, arches).await
}

#[track_caller]
fn refused(got: Result<Resolved, Error>, what: &str) {
    match got {
        Err(Error::Refused(why)) => assert!(why.contains(what), "{what}: {why}"),
        other => panic!("{what}: {other:?}"),
    }
}

#[tokio::test]
async fn the_latest_release_gives_its_tag_commit_and_set_digests() {
    pod_testkit::need_loopback!();
    let got = run(good_pointer(), published(), "main", &["amd64", "arm64"]).await.expect("the pointer resolves");
    assert_eq!((got.tag.as_str(), got.commit.as_str()), (TAG, COMMIT));
    let sums = fixture(TAG, "SHA256SUMS").unwrap();
    assert_eq!(got.sums_sha256, hex(&crate::sha256(&sums)));
    let amd64 = got.set("amd64").unwrap();
    assert_eq!(amd64.set_digest, "90d4cb3b0fb8a3d58893784f2e94a9d156e1d8fc80947ea7f81591e57a8e5e89");
    assert_eq!(amd64.manifest_sha256, "f5262db4f75e27cce66835e1b14701455786dfad39b44652b6b9f493c9b76243");
    assert_eq!(amd64.assets.len(), 8);
    let arm64 = got.set("arm64").unwrap();
    assert_eq!(arm64.set_digest, "444cd32cc9a8770066646f5c21d6d159684b311a4b8893b25d477b0f61e2ca4d");
    assert_eq!(arm64.assets.len(), 4);
    assert!(arm64.assets.windows(2).all(|w| w[0].name < w[1].name));
    assert!(got.set("riscv64").is_none());
    let none = run(good_pointer(), published(), "main", &[]).await.unwrap();
    assert!(none.sets.is_empty());
}

#[tokio::test]
async fn a_pointer_to_a_tag_with_no_release_is_not_found() {
    pod_testkit::need_loopback!();
    let pointer = edited(&good_pointer(), TAG, "podos-20261210-abcdef0");
    match run(pointer, published(), "main", &["amd64"]).await {
        Err(Error::NotFound(why)) => {
            assert!(why.contains("podos-20261210-abcdef0") && !why.contains("SECRET"), "{why}")
        }
        other => panic!("{other:?}"),
    }
}

/// The pointer names the older signed release and its commit: its
/// signature verifies, but its `SHA256SUMS` lists another index.
#[tokio::test]
async fn a_pointer_to_another_signed_tag_is_refused() {
    pod_testkit::need_loopback!();
    let pointer = edited(&edited(&good_pointer(), TAG, OLD), COMMIT, OLD_COMMIT);
    refused(run(pointer, published(), "main", &["amd64"]).await, "release-index.json");
}

/// The pointer names the new tag and the commit of the older tag: the
/// signature of the new tag names its own commit.
#[tokio::test]
async fn a_pointer_to_another_commit_is_refused() {
    pod_testkit::need_loopback!();
    for commit in [OLD_COMMIT, "0000000000000000000000000000000000000000"] {
        let pointer = edited(&good_pointer(), COMMIT, commit);
        refused(run(pointer, published(), "main", &["amd64"]).await, "does not accept");
    }
}

#[tokio::test]
async fn a_pointer_that_is_not_the_signed_index_is_refused() {
    pod_testkit::need_loopback!();
    let pointer = edited(&good_pointer(), "\"size\": 3676", "\"size\": 3677");
    refused(run(pointer, published(), "main", &["amd64"]).await, "release-index.json");
}

#[tokio::test]
async fn a_pointer_that_is_too_large_is_refused() {
    pod_testkit::need_loopback!();
    let mut pointer = good_pointer();
    pointer.extend(std::iter::repeat_n(b' ', MAX_POINTER));
    let got = run(pointer, published(), "main", &["amd64"]).await;
    assert!(matches!(got, Err(Error::Unavailable(_))), "{got:?}");
}

#[tokio::test]
async fn a_pointer_of_another_project_or_with_no_commit_or_no_index_is_refused() {
    pod_testkit::need_loopback!();
    let other = edited(&good_pointer(), "\"PodUtils/podos\"", "\"PodUtils/podvm\"");
    refused(run(other, published(), "main", &["amd64"]).await, "not of PodUtils/podos");
    let no_commit = edited(&good_pointer(), &format!("\"commit\": \"{COMMIT}\",\n  "), "");
    refused(run(no_commit, published(), "main", &["amd64"]).await, "names no commit");
    let bad_tag = edited(&good_pointer(), TAG, "podos-../x");
    refused(run(bad_tag, published(), "main", &["amd64"]).await, "not a tag");
    refused(run(b"{}".to_vec(), published(), "main", &["amd64"]).await, "the pointer");
    refused(run(vec![0xff, 0xfe], published(), "main", &["amd64"]).await, "not text");
}

#[tokio::test]
async fn a_release_with_another_signature_is_refused() {
    pod_testkit::need_loopback!();
    // The bundle of another release does not sign these sums.
    let other_bundle: Files = Arc::new(|tag, name| match name {
        "SHA256SUMS.sigstore.json" => fixture(OLD, name),
        _ => published()(tag, name),
    });
    refused(run(good_pointer(), other_bundle, "main", &["amd64"]).await, "SHA256SUMS");
    let changed_sums: Files = Arc::new(|tag, name| {
        let mut body = published()(tag, name)?;
        if name == "SHA256SUMS" {
            body[0] ^= 1;
        }
        Some(body)
    });
    refused(run(good_pointer(), changed_sums, "main", &["amd64"]).await, "SHA256SUMS");
    // Another branch is not the signer.
    refused(run(good_pointer(), published(), "dev", &["amd64"]).await, "does not accept");
}

#[tokio::test]
async fn a_set_manifest_that_the_sums_do_not_list_is_refused() {
    pod_testkit::need_loopback!();
    let changed: Files = Arc::new(|tag, name| {
        let mut body = published()(tag, name)?;
        if name == "set-arm64-artifact.json" {
            body[10] ^= 1;
        }
        Some(body)
    });
    refused(run(good_pointer(), changed, "main", &["amd64", "arm64"]).await, "the SHA-256 of the manifest");
    let missing: Files =
        Arc::new(|tag, name| (name != "set-arm64-artifact.json").then(|| published()(tag, name)).flatten());
    let got = run(good_pointer(), missing, "main", &["arm64"]).await;
    assert!(matches!(got, Err(Error::NotFound(_))), "{got:?}");
    let none = run(good_pointer(), published(), "main", &["sparc64"]).await;
    assert!(matches!(none, Err(Error::NotFound(_))), "{none:?}");
}

fn set(arch: &str) -> Manifest {
    let bytes = fixture(TAG, &set_name(arch)).unwrap();
    manifest::read(&bytes, &crate::sha256(&bytes)).unwrap()
}

fn sums() -> Sums {
    Sums::parse(&fixture(TAG, "SHA256SUMS").unwrap()).unwrap()
}

#[test]
fn a_set_agrees_with_the_sums_of_its_release_and_its_arch() {
    let manifest = set("arm64");
    let pin = set_pin(&manifest, &sums(), TAG, "arm64").unwrap();
    assert_eq!(pin.assets.len(), manifest.files.len());
    for (what, got) in [
        ("another arch", set_pin(&manifest, &sums(), TAG, "amd64")),
        ("another tag", set_pin(&manifest, &sums(), OLD, "arm64")),
    ] {
        assert!(matches!(&got, Err(Error::Refused(why)) if why.contains("is not the set of")), "{what}: {got:?}");
    }
    // A file whose sum differs from the sum of the release, with a set
    // digest that agrees with the changed file.
    let mut changed = manifest.clone();
    changed.files[0].sha256 = "0".repeat(64);
    changed.set_digest = Some(manifest::set_digest(&changed.files));
    match set_pin(&changed, &sums(), TAG, "arm64") {
        Err(Error::Refused(why)) => assert!(why.contains(&changed.files[0].asset), "{why}"),
        other => panic!("{other:?}"),
    }
    // A file that the release does not list.
    let mut extra = manifest.clone();
    extra.files[0].asset = "not-in-the-release.bin".into();
    assert!(matches!(set_pin(&extra, &sums(), TAG, "arm64"), Err(Error::Refused(_))));
    // A manifest that is not a set.
    let mut image = manifest;
    image.kind = None;
    image.version = Some("1".into());
    assert!(matches!(set_pin(&image, &sums(), TAG, "arm64"), Err(Error::Refused(_))));
}

#[test]
fn the_pointer_url_is_the_fixed_url_of_the_latest_release() {
    let source = Source::github("PodUtils/podos", "release.yml");
    assert_eq!(
        source.latest_file(index::FILE),
        "https://github.com/PodUtils/podos/releases/latest/download/release-index.json"
    );
}
