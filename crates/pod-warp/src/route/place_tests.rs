//! The decision over a made-up `/proc`, with the files of a test directory.

use std::fs;
use std::os::unix::fs::symlink;

use super::*;

const HOST: &str = "net:[4026531840]";
const OTHER: &str = "net:[4026532999]";

/// A `/proc` in which this process has the network namespace `own` and PID 1
/// has the one of the host, and an `/etc` that both share.
fn sources(name: &str, own: &str) -> Sources {
    let dir = crate::test_dir(name);
    let sources = Sources {
        proc: dir.join("proc"),
        own: "self",
        resolved: dir.join("resolve"),
        resolv: dir.join("etc/resolv.conf"),
    };
    for (process, network, table) in [("self", own, ""), ("1", HOST, "")] {
        let process = sources.proc.join(process);
        fs::create_dir_all(process.join("ns")).unwrap();
        fs::create_dir_all(process.join("net")).unwrap();
        symlink(network, process.join("ns/net")).unwrap();
        symlink(FIRST_PIDS, process.join("ns/pid")).unwrap();
        fs::write(process.join("net/unix"), table).unwrap();
        fs::write(process.join("net/dev"), "").unwrap();
    }
    symlink("/", sources.proc.join("1/root")).unwrap();
    fs::create_dir_all(dir.join("etc")).unwrap();
    fs::write(&sources.resolv, "nameserver 192.0.2.53\n").unwrap();
    sources
}

#[test]
fn the_host_changes_its_own_file() {
    let sources = sources("place-host", HOST);
    let place = Place::find(&sources);
    assert_eq!(place, Place { resolved: false, file: Ok(File { path: sources.resolv, own: None }) });
}

#[test]
fn a_namespace_with_the_file_of_the_host_changes_nothing() {
    let sources = sources("place-shared", OTHER);
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost));
    // Also through a link, and with no file at its end.
    let stub = sources.resolved.join("stub-resolv.conf");
    fs::remove_file(&sources.resolv).unwrap();
    symlink(&stub, &sources.resolv).unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost));
    fs::create_dir_all(&sources.resolved).unwrap();
    fs::write(&stub, "nameserver 127.0.0.53\n").unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost));
}

/// A mount namespace with an `/etc` of its own: PID 1 sees another directory.
#[test]
fn a_namespace_with_a_directory_of_its_own_changes_its_file() {
    let sources = sources("place-own", OTHER);
    let root = sources.proc.join("1/root");
    fs::remove_file(&root).unwrap();
    let dir = sources.resolv.parent().unwrap().to_path_buf();
    fs::create_dir_all(root.join(dir.strip_prefix("/").unwrap())).unwrap();
    let file = Place::find(&sources).file.unwrap();
    assert_eq!((file.path, file.own), (sources.resolv.clone(), id(&dir)));
    assert!(file.own.is_some());
    // The file of the host, bound into this directory: a hard link here.
    fs::hard_link(&sources.resolv, root.join(sources.resolv.strip_prefix("/").unwrap())).unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost));
}

/// With no right to read the namespace of PID 1, the devices of the two tell;
/// with none of both, nothing changes.
#[test]
fn a_file_with_no_proof_stays() {
    let sources = sources("place-no-proof", HOST);
    fs::remove_file(sources.proc.join("1/ns/net")).unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost), "other devices");
    fs::remove_file(sources.proc.join("1/net/dev")).unwrap();
    fs::hard_link(sources.proc.join("self/net/dev"), sources.proc.join("1/net/dev")).unwrap();
    assert!(Place::find(&sources).file.is_ok(), "the same devices");
    fs::remove_file(sources.proc.join("1/net/dev")).unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::NoProof));
    fs::remove_file(sources.proc.join("self/ns/net")).unwrap();
    assert_eq!(Place::find(&sources), Place { resolved: false, file: Err(Stays::NoProof) });
}

#[test]
fn systemd_resolved_serves_the_namespace_in_which_it_listens() {
    let sources = sources("place-resolved", OTHER);
    let table = sources.proc.join("self/net/unix");
    let line = |flags: &str| {
        let socket = sources.resolved.join("io.systemd.Resolve");
        format!("Num RefCount\n0000: 00000002 00000000 {flags} 0001 01 2301 {}\n", socket.display())
    };
    fs::write(&table, line(LISTENS)).unwrap();
    assert!(!Place::find(&sources).resolved, "no run directory");
    fs::create_dir_all(&sources.resolved).unwrap();
    assert!(Place::find(&sources).resolved);
    // The connection of a client.
    fs::write(&table, line("00000000")).unwrap();
    assert!(!Place::find(&sources).resolved);
    // Its process, here and on the host.
    for (pid, network, here) in [("77", HOST, false), ("78", OTHER, true)] {
        fs::create_dir_all(sources.proc.join(pid).join("ns")).unwrap();
        fs::write(sources.proc.join(pid).join("comm"), "systemd-resolve\n").unwrap();
        symlink(network, sources.proc.join(pid).join("ns/net")).unwrap();
        assert_eq!(Place::find(&sources).resolved, here, "{pid}");
    }
}

/// The PID 1 of a sandbox shares its network namespace and, it can be, the
/// `/etc` of the host.
#[test]
fn a_sandbox_leaves_a_file_of_systemd_resolved() {
    let sources = sources("place-sandbox", HOST);
    let pids = sources.proc.join("self/ns/pid");
    fs::remove_file(&pids).unwrap();
    symlink("pid:[4026532777]", &pids).unwrap();
    assert!(Place::find(&sources).file.is_ok(), "a plain file");
    fs::create_dir_all(&sources.resolved).unwrap();
    let stub = sources.resolved.join("stub-resolv.conf");
    fs::write(&stub, "nameserver 127.0.0.53\n").unwrap();
    fs::remove_file(&sources.resolv).unwrap();
    symlink(&stub, &sources.resolv).unwrap();
    assert_eq!(Place::find(&sources).file, Err(Stays::OfTheHost));
}

#[test]
fn the_links_of_another_root_stay_below_it() {
    let dir = crate::test_dir("place-below");
    fs::create_dir_all(dir.join("etc")).unwrap();
    symlink("/run/a", dir.join("etc/one")).unwrap();
    symlink("../../../etc/one", dir.join("etc/two")).unwrap();
    symlink("loop", dir.join("etc/loop")).unwrap();
    assert_eq!(below(&dir, Path::new("/etc/two")), Some(dir.join("run/a")));
    assert_eq!(below(&dir, Path::new("/etc/loop")), None);
}
