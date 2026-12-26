//! `route::set_dns` in a network namespace leaves the resolver of the host
//! (T-4570). Each test needs root: it makes the namespaces of one thread.
#![cfg(target_os = "linux")]

use std::ffi::CString;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use pod_warp::route::resolv::{self, Dns, Paths, RESOLV};
use pod_warp::route::set_dns;

const OWN: &str = "nameserver 192.0.2.53\n";

fn state(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-warp-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `test` in a thread with new namespaces of `flags`.
fn apart<T: Send + 'static>(flags: libc::c_int, test: impl FnOnce() -> T + Send + 'static) -> T {
    let thread = std::thread::spawn(move || {
        // SAFETY: it changes the namespaces of this thread alone.
        let done = unsafe { libc::unshare(flags) };
        assert_eq!(done, 0, "unshare needs root: {}", std::io::Error::last_os_error());
        test()
    });
    thread.join().expect("the test in the namespace")
}

fn mount(from: Option<&Path>, to: &Path, flags: libc::c_ulong) {
    let text = |path: &Path| CString::new(path.to_str().unwrap()).unwrap();
    let (from, to) = (from.map(text), text(to));
    let source = from.as_ref().map_or(std::ptr::null(), |from| from.as_ptr());
    // SAFETY: the texts end with NUL and live over the call.
    let done = unsafe { libc::mount(source, to.as_ptr(), std::ptr::null(), flags, std::ptr::null()) };
    assert_eq!(done, 0, "{to:?}: {}", std::io::Error::last_os_error());
}

fn servers() -> Vec<IpAddr> {
    vec!["198.51.100.1".parse().unwrap()]
}

#[test]
#[ignore = "needs root: a network namespace"]
fn a_network_namespace_leaves_the_file_of_the_host() {
    let before = std::fs::read(RESOLV).unwrap();
    let dir = state("shared");
    let paths = Paths::in_dir(RESOLV.into(), &dir);
    let refused = apart(libc::CLONE_NEWNET, move || set_dns("made-up0", &servers(), &paths).map(drop));
    let words = refused.expect_err("the file of the host").chain();
    assert!(words.contains("shares the resolver file of the host") && words.contains("/etc/netns"), "{words}");
    assert_eq!(std::fs::read(RESOLV).unwrap(), before);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "no record");
    std::fs::remove_dir_all(dir).unwrap();
}

/// As `ip netns exec` does it: a file of the namespace is mounted over the
/// one of the host.
#[test]
#[ignore = "needs root: a network and a mount namespace"]
fn a_file_over_the_one_of_the_host_changes_and_comes_back() {
    let before = std::fs::read(RESOLV).unwrap();
    let dir = state("own");
    let own = dir.join("own.conf");
    std::fs::write(&own, OWN).unwrap();
    let paths = Paths::in_dir(RESOLV.into(), &dir);
    let file = own.clone();
    apart(libc::CLONE_NEWNET | libc::CLONE_NEWNS, move || {
        mount(None, Path::new("/"), libc::MS_REC | libc::MS_PRIVATE);
        mount(Some(&file), &std::fs::canonicalize(RESOLV).unwrap(), libc::MS_BIND);
        let Dns::File { paths: used, .. } = set_dns("made-up0", &servers(), &paths).unwrap() else {
            panic!("no systemd-resolved is in this namespace")
        };
        assert_ne!(used.record, paths.record, "the namespace has a record of its own");
        assert!(std::fs::read_to_string(RESOLV).unwrap().contains("198.51.100.1"));
        // The lock is free: a TUN that starts here again finds the record.
        resolv::reconcile(&paths).unwrap();
        assert_eq!(std::fs::read_to_string(RESOLV).unwrap(), OWN);
    });
    assert_eq!(std::fs::read(RESOLV).unwrap(), before);
    assert_eq!(std::fs::read_to_string(&own).unwrap(), OWN);
    std::fs::remove_dir_all(dir).unwrap();
}
