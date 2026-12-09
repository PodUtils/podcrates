//! `Tool::cached`: a member is taken by its length and mode, with no hash.

use std::os::unix::fs::{PermissionsExt, symlink};

use super::*;

fn chmod(path: &Path, mode: u32) {
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A tool with the member `tool` of `TOOL` and `sub/helper`, written by
/// hand in the store as a fetch writes it.
fn stored(sized: bool) -> (Tool, tempfile::TempDir, PathBuf) {
    let sum = |b: &[u8]| hex(&sha256(b));
    let asset = Asset::archive("x86_64", "https://example.org/tool.tar.gz", &sum(b"asset"), 5, Pack::TarGz);
    let asset = if sized {
        asset.member_sized("tool", &sum(TOOL), TOOL.len() as u64).member_sized(
            "sub/helper",
            &sum(HELPER),
            HELPER.len() as u64,
        )
    } else {
        asset.member("tool", &sum(TOOL)).member("sub/helper", &sum(HELPER))
    };
    let demo = Tool::new("demo", "1.0").asset(asset);
    let store = tempfile::tempdir().unwrap();
    let dir = store.path().join("demo").join(dir_of(&demo.of_arch("x86_64"), "1.0"));
    assert_eq!(demo.dir_in(store.path(), "x86_64"), Some(dir.clone()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    for (name, bytes) in [("tool", TOOL), ("sub/helper", HELPER)] {
        std::fs::write(dir.join(name), bytes).unwrap();
        chmod(&dir.join(name), 0o755);
    }
    chmod(&store.path().join("demo"), 0o755);
    chmod(&dir, 0o755);
    (demo, store, dir)
}

#[test]
fn a_stored_tool_is_cached_by_length_and_mode() {
    let (demo, store, dir) = stored(true);
    let got = demo.cached(store.path(), "x86_64").expect("cached");
    assert_eq!((got.how.clone(), got.dir.clone()), (How::Cached, dir.clone()));
    got.verify().expect("the members hold");
    // The same length with other bytes is not seen: `verify` sees it.
    let mut other = TOOL.to_vec();
    other[0] ^= 1;
    std::fs::write(dir.join("tool"), other).unwrap();
    assert!(demo.cached(store.path(), "x86_64").is_some());
    assert!(got.verify().is_err());
    assert!(demo.cached(store.path(), "aarch64").is_none());
}

#[test]
fn a_member_that_changed_is_not_cached() {
    let (demo, store, dir) = stored(true);
    let cached = || demo.cached(store.path(), "x86_64");
    // Another length.
    std::fs::write(dir.join("sub/helper"), b"longer helper of the tool\n").unwrap();
    assert!(cached().is_none());
    std::fs::write(dir.join("sub/helper"), HELPER).unwrap();
    chmod(&dir.join("sub/helper"), 0o755);
    assert!(cached().is_some());
    // No execute bit, and another mode.
    for mode in [0o644, 0o700, 0o775, 0o4755] {
        chmod(&dir.join("tool"), mode);
        assert!(cached().is_none(), "{mode:o}");
    }
    chmod(&dir.join("tool"), 0o755);
    // A symbolic link in place of the file.
    std::fs::rename(dir.join("tool"), dir.join("real")).unwrap();
    symlink("real", dir.join("tool")).unwrap();
    assert!(cached().is_none());
    // A missing member.
    std::fs::remove_file(dir.join("tool")).unwrap();
    assert!(cached().is_none());
}

#[test]
fn a_store_that_others_write_or_a_pin_with_no_length_is_not_cached() {
    let (demo, store, dir) = stored(true);
    chmod(&dir, 0o777);
    assert!(demo.cached(store.path(), "x86_64").is_none());
    chmod(&dir, 0o755);
    chmod(&store.path().join("demo"), 0o775);
    assert!(demo.cached(store.path(), "x86_64").is_none());
    let (unsized_pin, store, _) = stored(false);
    assert!(unsized_pin.cached(store.path(), "x86_64").is_none());
}

#[tokio::test]
async fn a_fetched_tool_is_cached() {
    pod_testkit::need_loopback!();
    let (stand, _) = server(published);
    let bytes = fixture("tool.tar.gz");
    let asset =
        Asset::archive("x86_64", &url(&stand, "tool.tar.gz"), &hex(&sha256(&bytes)), bytes.len() as u64, Pack::TarGz)
            .member_sized("tool", &hex(&sha256(TOOL)), TOOL.len() as u64)
            .member_sized("sub/helper", &hex(&sha256(HELPER)), HELPER.len() as u64);
    let demo = Tool::new("demo", "1.0").asset(asset);
    let store = tempfile::tempdir().unwrap();
    assert!(demo.cached(store.path(), "x86_64").is_none(), "nothing is fetched yet");
    let got = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.expect("a fetch");
    let cached = demo.cached(store.path(), "x86_64").expect("cached");
    assert_eq!(cached.dir, got.dir);
}
