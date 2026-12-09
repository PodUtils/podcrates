//! The pinned fetch of a tool against a stand-in on the loopback: a fetch
//! through a redirect to a signed URL, a cached second call, each form of
//! an asset, a mismatch that leaves no executable file, two callers at
//! once, a broken cached copy, a mirror, and the one line of each failure.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pod_testkit::stand::{self, Answer, Request, Stand};

use super::*;
use crate::fetch::test_client as client;
use crate::{hex, sha256};

#[cfg(unix)]
mod cached;
mod files;
mod resume;
mod source;

const TOOL: &[u8] = b"#!/bin/sh\necho tool 1.0\n";
const HELPER: &[u8] = b"helper of the tool\n";

/// The archive `tool.tar.EXT`: `./extra`, `./link -> tool`, `./sub/`,
/// `./sub/helper` and `./tool`.
fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tool").join(name)).unwrap()
}

fn fetcher() -> Fetcher {
    Fetcher::new(client()).allow_plain_http()
}

/// A stand-in that sends `/release/NAME` to `/assets/NAME?sig=SECRET`, as
/// GitHub sends an asset, and serves `body(NAME)` there; it counts the
/// GETs of the assets.
fn server(body: fn(&str) -> Option<Vec<u8>>) -> (Stand, Arc<AtomicUsize>) {
    let gets = Arc::new(AtomicUsize::new(0));
    let count = gets.clone();
    let stand = stand::http(move |req: &Request| {
        let path = req.path();
        if let Some(name) = path.strip_prefix("/release/") {
            return Answer::new(302, "").header("Location", format!("/assets/{name}?sig=SECRET"));
        }
        let name = path.strip_prefix("/assets/").unwrap_or_default();
        count.fetch_add(1, Ordering::SeqCst);
        match body(name) {
            Some(bytes) => Answer::new(200, bytes),
            None => Answer::new(404, "Not Found"),
        }
    })
    .expect("a stand-in");
    (stand, gets)
}

fn published(name: &str) -> Option<Vec<u8>> {
    name.starts_with("tool.tar.").then(|| fixture(name))
}

fn url(stand: &Stand, name: &str) -> String {
    format!("http://127.0.0.1:{}/release/{name}", stand.port())
}

/// The tool of `name` for x86_64, with the members `tool` and
/// `sub/helper`.
fn tool(stand: &Stand, name: &str, pack: Pack) -> Tool {
    let bytes = fixture(name);
    let asset = Asset::archive("x86_64", &url(stand, name), &hex(&sha256(&bytes)), bytes.len() as u64, pack)
        .member("tool", &hex(&sha256(TOOL)))
        .member("sub/helper", &hex(&sha256(HELPER)));
    Tool::new("demo", "1.0").asset(asset)
}

/// The names in the directory of the tool, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> =
        std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    all.sort();
    all
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

/// A tar holds a member as `./x` or as `x`: a pin takes both as the same
/// member, and the refusals of `..`, of an empty part and of an absolute
/// path stay.
#[test]
fn a_member_with_a_leading_dot_slash_is_the_same_member() {
    let sum = hex(&sha256(TOOL));
    let base = Asset::archive("x86_64", "https://example.org/a.tar.gz", &sum, 1, Pack::TarGz);
    for form in ["./share/a", "././share/a", "share/a"] {
        let asset = base.clone().member(form, &sum).member_sized(&format!("{form}2"), &sum, 3);
        assert_eq!(asset.members[0].path, "share/a", "{form}");
        assert_eq!(asset.members[1].path, "share/a2", "{form}");
        assert_eq!(Tool::new("a", "1").asset(asset).check(), Ok(()), "{form}");
    }
    let twice = Tool::new("a", "1").asset(base.clone().member("./share/a", &sum).member("share/a", &sum));
    assert!(twice.check().unwrap_err().why().contains("named twice"));
    for bad in ["./", "./../x", ".//x", "./a/", "/x", "./.", "./a//b"] {
        let err = Tool::new("a", "1").asset(base.clone().member(bad, &sum)).check().unwrap_err();
        assert!(err.why().contains("not a plain relative path"), "{bad}: {err:?}");
    }
}

#[tokio::test]
async fn a_tool_is_fetched_once_and_then_comes_from_the_store() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let store = tempfile::tempdir().unwrap();
    let demo = tool(&stand, "tool.tar.bz2", Pack::TarBz2);
    let got = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.expect("a fetch");
    assert_eq!(got.how, How::Fetched);
    assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL);
    assert_eq!(std::fs::read(got.path("sub/helper")).unwrap(), HELPER);
    #[cfg(unix)]
    assert_eq!((mode(&got.path("tool")), mode(&got.path("sub/helper"))), (0o755, 0o755));
    // Only the pinned members leave the archive.
    assert_eq!(names(&got.dir), ["sub", "tool"]);
    assert_eq!(
        names(&store.path().join("demo")),
        [".lock".to_string(), got.dir.file_name().unwrap().to_string_lossy().to_string()]
    );
    got.verify().expect("the members hold");

    let again = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.expect("a cached call");
    assert_eq!((again.how, again.dir), (How::Cached, got.dir));
    assert_eq!(gets.load(Ordering::SeqCst), 1, "the second call sends no request");
}

#[tokio::test]
async fn each_form_of_an_asset_gives_its_members() {
    pod_testkit::need_loopback!();
    let (stand, _) = server(published);
    for (name, pack) in [("tool.tar.gz", Pack::TarGz), ("tool.tar.xz", Pack::TarXz), ("tool.tar.bz2", Pack::TarBz2)] {
        let store = tempfile::tempdir().unwrap();
        let got = fetch_arch(&fetcher(), &tool(&stand, name, pack), "x86_64", store.path(), &Limits::default())
            .await
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL, "{name}");
    }
    // A file that is its own member: `/release/tool` gives the script.
    let (stand, _) = server(|name| (name == "tool").then(|| TOOL.to_vec()));
    let file = Asset::file("aarch64", &url(&stand, "tool"), &hex(&sha256(TOOL)), TOOL.len() as u64);
    let demo = Tool::new("script", "1").asset(file);
    let store = tempfile::tempdir().unwrap();
    let got = fetch_arch(&fetcher(), &demo, "aarch64", store.path(), &Limits::default()).await.expect("a file");
    assert_eq!(std::fs::read(got.path("tool")).unwrap(), TOOL);
    #[cfg(unix)]
    assert_eq!(mode(&got.path("tool")), 0o755);
}

/// The store of the tool holds the lock alone: no partial file, no new
/// directory and no member.
fn nothing_stays(store: &Path) {
    assert_eq!(names(&store.join("demo")), [".lock"]);
}

#[tokio::test]
async fn a_hash_mismatch_leaves_no_executable_file() {
    pod_testkit::need_loopback!();
    let (stand, _) = server(published);
    // The asset is not the pinned one.
    let mut demo = tool(&stand, "tool.tar.gz", Pack::TarGz);
    demo.assets[0].sha256 = hex(&sha256(b"other bytes"));
    let store = tempfile::tempdir().unwrap();
    let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    assert!(err.why().starts_with("demo 1.0: http://127.0.0.1:"), "{err}");
    assert!(err.why().contains("/assets/tool.tar.gz: the asset has SHA-256 "), "{err}");
    assert!(!err.why().contains("SECRET"), "{err}");
    nothing_stays(store.path());

    // The asset holds, a member does not: no member stays.
    let mut demo = tool(&stand, "tool.tar.gz", Pack::TarGz);
    demo.assets[0].members[1].sha256 = hex(&sha256(b"other helper"));
    let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    assert!(err.why().contains("sub/helper has SHA-256 7a73ace7"), "{err}");
    nothing_stays(store.path());

    // A member that is a link in the archive, and one that is not there.
    for (member, says) in [("link", "link in the archive is not a regular file"), ("gone", "the archive holds no gone")]
    {
        let demo = Tool::new("demo", "1.0")
            .asset(tool(&stand, "tool.tar.gz", Pack::TarGz).assets[0].clone().member(member, &hex(&sha256(b""))));
        let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
        assert!(err.why().ends_with(says), "{err}");
        nothing_stays(store.path());
    }
}

#[tokio::test]
async fn two_callers_at_once_fetch_the_tool_once() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let store = tempfile::tempdir().unwrap();
    let demo = tool(&stand, "tool.tar.xz", Pack::TarXz);
    let (fetcher, limits) = (fetcher(), Limits::default());
    let (a, b) = tokio::join!(
        fetch_arch(&fetcher, &demo, "x86_64", store.path(), &limits),
        fetch_arch(&fetcher, &demo, "x86_64", store.path(), &limits)
    );
    let mut hows = vec![a.expect("the first caller").how, b.expect("the second caller").how];
    hows.sort_by_key(|h| format!("{h:?}"));
    assert_eq!(hows, [How::Cached, How::Fetched]);
    assert_eq!(gets.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_changed_member_in_the_store_is_fetched_again() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(published);
    let store = tempfile::tempdir().unwrap();
    let demo = tool(&stand, "tool.tar.bz2", Pack::TarBz2);
    let got = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap();
    std::fs::write(got.path("tool"), b"#!/bin/sh\necho changed\n").unwrap();
    let err = got.verify().unwrap_err();
    // The path of this system: Windows parts its names with `\`.
    let changed = format!("{} has SHA-256 ", got.path("tool").display());
    assert!(matches!(err, Error::Refused(_)) && err.why().contains(&changed), "{err}");
    let again = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap();
    assert!(matches!(&again.how, How::Repaired(why) if why.contains("not the pin")), "{:?}", again.how);
    assert_eq!(std::fs::read(again.path("tool")).unwrap(), TOOL);
    again.verify().expect("the new copy holds");
    assert_eq!(gets.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn a_mirror_serves_when_the_first_url_fails() {
    pod_testkit::need_loopback!();
    let (stand, _) = server(published);
    let mut demo = tool(&stand, "tool.tar.gz", Pack::TarGz);
    let first = url(&stand, "gone.tar.gz");
    let asset = &mut demo.assets[0];
    asset.urls.insert(0, first);
    let store = tempfile::tempdir().unwrap();
    let got = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.expect("the mirror");
    assert_eq!(got.how, How::Fetched);

    // Each URL fails: one line names each failure.
    demo.assets[0].urls.pop();
    demo.assets[0].urls.push(url(&stand, "also-gone"));
    let err = fetch_arch(&fetcher(), &demo, "x86_64", tempfile::tempdir().unwrap().path(), &Limits::default())
        .await
        .unwrap_err();
    assert!(matches!(err, Error::NotFound(_)), "{err:?}");
    assert_eq!(err.why().matches("not found (HTTP 404)").count(), 2, "{err}");
    assert!(!err.why().contains('\n'), "{err}");
}

#[tokio::test]
async fn each_failure_is_one_true_line() {
    pod_testkit::need_loopback!();
    let store = tempfile::tempdir().unwrap();
    let limits = Limits::default();
    // No server on the port.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = closed.local_addr().unwrap().port();
    drop(closed);
    let mut demo = Tool::new("demo", "1.0").asset(Asset::file(
        "x86_64",
        &format!("http://127.0.0.1:{port}/runsc"),
        &hex(&sha256(TOOL)),
        TOOL.len() as u64,
    ));
    let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &limits).await.unwrap_err();
    assert!(matches!(err, Error::Unavailable(_)) && err.why().starts_with("demo 1.0: "), "{err:?}");

    // A length that is not the pin.
    let (stand, _) = server(|_| Some(b"a longer body than the pin".to_vec()));
    demo.assets[0].urls = vec![url(&stand, "long")];
    let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &limits).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)) && err.why().ends_with("not the pinned 24"), "{err:?}");

    // Plain HTTP with a fetcher of HTTPS only, and no asset for the host.
    let err = fetch_arch(&Fetcher::new(client()), &demo, "x86_64", store.path(), &limits).await.unwrap_err();
    assert!(matches!(err, Error::Config(_)) && err.why().ends_with("/release/long: not an https:// URL"), "{err:?}");
    let err = fetch_arch(&fetcher(), &demo, "riscv64", store.path(), &limits).await.unwrap_err();
    assert_eq!(err, Error::Config("demo 1.0: no pinned asset for the architecture riscv64".to_string()));

    // A store that is a file.
    let file = store.path().join("file");
    std::fs::write(&file, b"").unwrap();
    let err = fetch_arch(&fetcher(), &demo, "x86_64", &file, &limits).await.unwrap_err();
    let under = format!("{}: ", file.join("demo").display());
    assert!(matches!(err, Error::CantWrite(_)) && err.why().contains(&under), "{err:?}");
}

#[test]
fn the_pins_of_a_tool_are_checked_before_a_request() {
    let sum = hex(&sha256(TOOL));
    let good = Asset::archive("x86_64", "https://example.org/a.tar.gz", &sum, 1, Pack::TarGz).member("bin/a", &sum);
    assert_eq!(Tool::new("a", "1").asset(good.clone()).check(), Ok(()));
    let bad = |tool: Tool, says: &str| {
        let err = tool.check().unwrap_err();
        assert!(matches!(err, Error::Config(_)) && err.why().contains(says), "{err:?} for {says}");
    };
    bad(Tool::new("../a", "1").asset(good.clone()), "not a plain file name");
    bad(Tool::new("a", "1/2").asset(good.clone()), "the version");
    bad(Tool::new("a", "1").asset(good.clone()).asset(good.clone()), "two assets for x86_64");
    bad(Tool::new("a", "1").asset(Asset { urls: vec![], ..good.clone() }), "no URL");
    bad(Tool::new("a", "1").asset(Asset { sha256: sum.to_uppercase(), ..good.clone() }), "64 lowercase hex");
    bad(Tool::new("a", "1").asset(Asset { members: vec![], ..good.clone() }), "no member");
    bad(Tool::new("a", "1").asset(good.clone().member("../x", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member("bin/./b", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member("./", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member("./../x", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member(".//x", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member("./a/", &sum)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member_sized("./", &sum, 1)), "not a plain relative path");
    bad(Tool::new("a", "1").asset(good.clone().member("bin", &sum)), "named twice or holds another");
    bad(Tool::new("a", "1").asset(good.clone().member("bin/a/b", &sum)), "named twice or holds another");
    bad(Tool::new("a", "1").asset(good.clone().member("bin/b", "0")), "the SHA-256 of bin/b");
    let file = Asset::file("x86_64", "https://example.org/runsc?x=1", &sum, 1);
    assert_eq!(file.members[0].path, "runsc");
    bad(Tool::new("a", "1").asset(file.clone().member("b", &sum)), "its one member");
}
