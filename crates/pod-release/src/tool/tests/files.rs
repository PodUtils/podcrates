//! A tool of several plain files: each file of the architecture lands in
//! one directory under one lock, and a failed check of a later file
//! leaves no directory and no file of the earlier ones.

use super::*;

const KERNEL: &[u8] = b"the kernel of the bundle\n";
const INITRD: &[u8] = b"the initramfs of the bundle\n";

fn bundle(name: &str) -> Option<Vec<u8>> {
    match name {
        "kernel" => Some(KERNEL.to_vec()),
        "initrd" => Some(INITRD.to_vec()),
        _ => None,
    }
}

/// The tool `demo` of the files `kernel` and `initrd` for x86_64.
fn two_files(stand: &Stand) -> Tool {
    let file =
        |name: &str, bytes: &[u8]| Asset::file("x86_64", &url(stand, name), &hex(&sha256(bytes)), bytes.len() as u64);
    Tool::new("demo", "1.0").asset(file("kernel", KERNEL)).asset(file("initrd", INITRD))
}

#[tokio::test]
async fn a_tool_of_two_files_lands_both_in_one_directory() {
    pod_testkit::need_loopback!();
    let (stand, gets) = server(bundle);
    let store = tempfile::tempdir().unwrap();
    let demo = two_files(&stand);
    let got = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.expect("a fetch");
    assert_eq!(got.how, How::Fetched);
    assert_eq!(names(&got.dir), ["initrd", "kernel"]);
    assert_eq!(std::fs::read(got.path("kernel")).unwrap(), KERNEL);
    assert_eq!(std::fs::read(got.path("initrd")).unwrap(), INITRD);
    #[cfg(unix)]
    assert_eq!((mode(&got.path("kernel")), mode(&got.path("initrd"))), (0o755, 0o755));
    // The name of the directory comes from both pins, not from one.
    let dir = got.dir.file_name().unwrap().to_string_lossy().to_string();
    assert!(dir.starts_with("1.0-") && demo.assets.iter().all(|a| !dir.contains(&a.sha256[..16])), "{dir}");
    assert_eq!(names(&store.path().join("demo")), [".lock".to_string(), dir]);
    got.verify().expect("the files hold");
    assert_eq!(demo.dir_in(store.path(), "x86_64"), Some(got.dir.clone()));
    assert_eq!(demo.dir_in(store.path(), "aarch64"), None);

    let again = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap();
    assert_eq!((again.how, again.dir), (How::Cached, got.dir.clone()));
    assert_eq!(gets.load(Ordering::SeqCst), 2, "one request for each file");

    // A changed second file is a repair of the whole directory.
    std::fs::write(got.path("initrd"), b"changed").unwrap();
    // The text names the path of the host: its separator is the host's.
    let says = format!("{} has SHA-256 ", got.path("initrd").display());
    assert!(got.verify().unwrap_err().why().contains(&says));
    let again = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap();
    assert!(matches!(again.how, How::Repaired(_)), "{:?}", again.how);
    again.verify().expect("the new copy holds");
}

#[tokio::test]
async fn a_bad_digest_of_the_second_file_leaves_no_partial_directory() {
    pod_testkit::need_loopback!();
    let (stand, _) = server(bundle);
    let store = tempfile::tempdir().unwrap();
    let mut demo = two_files(&stand);
    let mut other = INITRD.to_vec();
    other[0] ^= 1;
    demo.assets[1].sha256 = hex(&sha256(&other));
    demo.assets[1].members[0].sha256 = demo.assets[1].sha256.clone();
    let err = fetch_arch(&fetcher(), &demo, "x86_64", store.path(), &Limits::default()).await.unwrap_err();
    assert!(matches!(err, Error::Refused(_)), "{err:?}");
    assert!(err.why().contains("/assets/initrd: the asset has SHA-256 "), "{err}");
    // No directory, no new directory, no partial file, no kernel.
    nothing_stays(store.path());
}

#[test]
fn the_files_of_one_architecture_have_no_repeat() {
    let sum = |b: &[u8]| hex(&sha256(b));
    let kernel = Asset::file("x86_64", "https://example.org/kernel", &sum(KERNEL), 1);
    let initrd = Asset::file("x86_64", "https://example.org/initrd", &sum(INITRD), 1);
    assert_eq!(Tool::new("a", "1").asset(kernel.clone()).asset(initrd.clone()).check(), Ok(()));
    // The same name from another URL, and the same pin twice.
    let again = Asset::file("x86_64", "https://example.org/v2/kernel", &sum(INITRD), 1);
    let err = Tool::new("a", "1").asset(kernel.clone()).asset(again).check().unwrap_err();
    assert!(err.why().contains("the member kernel for x86_64 is named twice"), "{err}");
    let err =
        Tool::new("a", "1").asset(kernel.clone()).asset(kernel.clone().mirror("https://m/k")).check().unwrap_err();
    assert!(err.why().contains("two assets for x86_64 have the same SHA-256"), "{err}");
    // Another architecture is another directory.
    let arm = Asset { arch: "aarch64".to_string(), ..kernel.clone() };
    assert_eq!(Tool::new("a", "1").asset(kernel).asset(arm).check(), Ok(()));
}
