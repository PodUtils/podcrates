//! `route::set_dns` in a network namespace leaves the resolver of the host
//! (T-4570), and `route::Routes` keeps the doors of a session outside its TUN.
//! Each test needs root: it makes the namespaces of one thread.
#![cfg(target_os = "linux")]

use std::ffi::CString;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use pod_warp::route::resolv::{self, Dns, Paths, RESOLV};
use pod_warp::route::{Routes, Tables, parse_entries, parse_entries6, set_dns};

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

/// `ip ARGS`, and what it wrote.
fn ip(args: &str) -> String {
    let done = std::process::Command::new("ip").args(args.split(' ')).output().expect("ip of iproute2");
    assert!(done.status.success(), "ip {args}: {}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap()
}

/// The tables of this thread: `/proc/net` is of the first thread.
fn tables() -> Tables {
    let read = |name: &str| std::fs::read_to_string(format!("/proc/thread-self/net/{name}")).unwrap_or_default();
    Tables { v4: parse_entries(&read("route")), v6: parse_entries6(&read("ipv6_route")) }
}

/// The device that carries a packet to `to`.
fn device_of(to: &str) -> String {
    let route = ip(&format!("route get {to}"));
    route.split_whitespace().skip_while(|word| *word != "dev").nth(1).expect("a device").to_string()
}

/// A session comes back over a front door that nobody named at the start: with
/// `exempt` before `up`, its packets stay outside the TUN, and all else goes in.
#[test]
#[ignore = "needs root: a network namespace, and ip of iproute2"]
fn a_door_that_comes_later_stays_outside_the_tunnel() {
    apart(libc::CLONE_NEWNET, || {
        for args in [
            "link set lo up",
            "link add up0 type veth peer name far0",
            "addr add 192.0.2.2/24 dev up0",
            "addr add 2001:db8:77::2/64 dev up0 nodad",
            "link set up0 up",
            "link set far0 up",
            "route add default via 192.0.2.1",
            "route add default via 2001:db8:77::1",
            "link add tun0 type veth peer name tun1",
            "link set tun0 up",
            "link set tun1 up",
        ] {
            ip(args);
        }
        let (first, late, late6) = ("198.51.100.7", "203.0.113.9", "2001:db8:99::9");
        let doors = |names: &[&str]| names.iter().map(|name| name.parse().unwrap()).collect::<Vec<IpAddr>>();
        let mut routes = Routes::setup("tun0", doors(&[first]), Vec::new(), true, &tables()).unwrap();
        routes.up().unwrap();
        assert_eq!([first, late, late6].map(device_of), ["up0", "tun0", "tun0"]);
        // The session is lost, and the next one goes to another door.
        routes.down();
        for _ in 0..2 {
            routes.exempt(&doors(&[first, late, late6]), &tables()).unwrap();
        }
        routes.up().unwrap();
        assert_eq!([first, late, late6].map(device_of), ["up0", "up0", "up0"]);
        assert_eq!(["192.0.2.9", "9.9.9.9", "2001:db8:5::5"].map(device_of), ["up0", "tun0", "tun0"]);
        assert_eq!(routes.exempted(), doors(&[first, late, late6]));
        drop(routes);
        let left = format!("{}{}", ip("route show"), ip("-6 route show"));
        assert!(!left.contains("tun0 scope") && !left.contains(late) && !left.contains(late6), "{left}");
    });
}
