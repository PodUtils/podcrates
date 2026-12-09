use super::*;

#[test]
fn every_row_name_is_unique() {
    let mut names: Vec<&str> = PROBES.iter().map(|p| p.name).collect();
    names.sort_unstable();
    let before = names.len();
    names.dedup();
    assert_eq!(before, names.len(), "two probes share a row name");
}

#[test]
fn the_set_is_at_least_the_size_its_acceptance_names() {
    // The minimum set is 24 probes.
    assert!(PROBES.len() >= 24, "{} probes", PROBES.len());
}

#[test]
fn the_attribution_block_is_the_reference_order() {
    // A parity run compares this block with the output of the reference
    // instrument row for row, so its names and its order are the
    // reference's `attrOrder`.
    let got: Vec<&str> = PROBES.iter().filter(|p| p.group == Group::Attribution).map(|p| p.name).collect();
    assert_eq!(
        got,
        vec![
            "mount(2) bogus target",
            "umount2(2) bogus target",
            "pivot_root(2) bogus paths",
            "process_vm_readv(bogus pid)",
            "pidfd_getfd(-1,-1) [control]",
            "kcmp(-1,-1,...) [control]",
            "fsopen(tmpfs)",
            "fsmount(tmpfs)",
            "open_tree(/tmp, CLONE)",
            "move_mount(-> bogus dest)",
            "move_mount(-> /tmp/mm-probe)",
            "openat(detached tmpfs, O_DIRECTORY)",
            "seccomp(NEW_LISTENER)",
            "open /proc/self/mem O_RDONLY",
            "open /proc/self/mem O_RDWR",
            "landlock_create_ruleset(VERSION)",
        ]
    );
}

#[test]
fn the_machine_block_is_six_legs_in_order() {
    // `crate::machine` and the report read the
    // verdicts through `MACHINE_LEGS`, so the block and the constant
    // answer together or not at all.
    let got: Vec<&str> = PROBES.iter().filter(|p| p.group == Group::Machine).map(|p| p.name).collect();
    assert_eq!(got.as_slice(), MACHINE_LEGS);
}

#[test]
fn the_supervise_block_is_mediation_then_supervision_in_order() {
    // `crate::supervise`, the report and the
    // selection read the verdicts through `SUPERVISE_LEGS` and
    // `SUPERVISION_LEGS`, so the block, the constants and the readers
    // answer together or not at all.
    let got: Vec<&str> = PROBES.iter().filter(|p| p.group == Group::Supervise).map(|p| p.name).collect();
    let mut want: Vec<&str> = SUPERVISE_LEGS.to_vec();
    want.extend(SUPERVISION_LEGS.iter());
    assert_eq!(got.as_slice(), want.as_slice());
}

#[test]
fn the_propagation_change_is_only_ever_probed_inside_a_mount_namespace() {
    // The one probe with an unbounded effect on the caller's machine.
    for p in PROBES {
        if p.name.contains("MS_SLAVE") {
            match p.kind {
                Kind::Child { ns_flags, .. } => {
                    assert_eq!(ns_flags & sys::CLONE_NEWNS, sys::CLONE_NEWNS, "{}", p.name)
                }
                Kind::Clone(_) | Kind::Here { .. } | Kind::Network { .. } => {
                    panic!("{} must run a body in a child", p.name)
                }
            }
        }
    }
}

/// Only the OPEN row with `Ok` promises a pty. Existence is not
/// function, a denial is the refusal itself, and a skip never ran.
#[test]
fn only_an_ok_open_promises_a_pty() {
    fn findings(rows: Vec<(&'static str, Outcome)>) -> crate::Findings {
        crate::Findings {
            rows,
            identity: crate::identity::Identity::default(),
            writable: Vec::new(),
            self_exe: String::new(),
        }
    }
    let open = "open(/dev/ptmx, O_RDWR)";
    let stat = "stat(/dev/ptmx)";
    assert!(ptmx_usable(&findings(vec![(open, Outcome::ok())])));
    assert!(!ptmx_usable(&findings(vec![(open, Outcome::denied(crate::sys::Errno(2)))])));
    assert!(!ptmx_usable(&findings(vec![(open, Outcome::skip(None, "nope"))])));
    assert!(!ptmx_usable(&findings(vec![])));
    // Stat Ok beside an open denial: the node is there and will not open.
    assert!(!ptmx_usable(&findings(vec![(stat, Outcome::ok()), (open, Outcome::denied(crate::sys::Errno(13))),])));
}

/// Only an `Ok` open promises a FUSE mount. Existence is not
/// function, a denial is the refusal itself, and a skip never ran.
#[test]
fn only_an_ok_open_promises_a_fuse_mount() {
    fn findings(rows: Vec<(&'static str, Outcome)>) -> crate::Findings {
        crate::Findings {
            rows,
            identity: crate::identity::Identity::default(),
            writable: Vec::new(),
            self_exe: String::new(),
        }
    }
    let open = "open(/dev/fuse, O_RDWR)";
    assert!(fuse_usable(&findings(vec![(open, Outcome::ok())])));
    assert!(!fuse_usable(&findings(vec![(open, Outcome::denied(crate::sys::Errno(2)))])));
    assert!(!fuse_usable(&findings(vec![(open, Outcome::skip(None, "nope"))])));
    assert!(!fuse_usable(&findings(vec![])));
}

/// Only an `Ok` chroot row promises entry. A denial is the
/// up-front refusal itself, and a skip never ran.
#[test]
fn only_an_ok_chroot_promises_entry() {
    fn findings(rows: Vec<(&'static str, Outcome)>) -> crate::Findings {
        crate::Findings {
            rows,
            identity: crate::identity::Identity::default(),
            writable: Vec::new(),
            self_exe: String::new(),
        }
    }
    let chroot = "chroot(/tmp)";
    assert!(chroot_usable(&findings(vec![(chroot, Outcome::ok())])));
    assert!(!chroot_usable(&findings(vec![(chroot, Outcome::denied(crate::sys::Errno(1)))])));
    assert!(!chroot_usable(&findings(vec![(chroot, Outcome::skip(None, "nope"))])));
    assert!(!chroot_usable(&findings(vec![])));
    // The leg through a user namespace is no chroot of the caller
    // (PodUtils/podvm#443).
    let leg = (USERNS_CHROOT, Outcome::ok());
    assert!(!chroot_usable(&findings(vec![(chroot, Outcome::denied(crate::sys::Errno(1))), leg.clone()])));
    assert!(!chroot_usable(&findings(vec![leg.clone()])));
    assert!(chroot_usable(&findings(vec![(chroot, Outcome::ok()), leg])));
}

/// The FUSE row is a Census leg in the outer environment before
/// any chroot, beside the ptmx pair it copies the rule from.
#[test]
fn the_fuse_row_opens_the_node_outside_any_namespace() {
    let p = PROBES.iter().find(|p| p.name == "open(/dev/fuse, O_RDWR)").expect("the FUSE row is in PROBES");
    assert!(matches!(p.group, Group::Census), "{}", p.name);
    match p.kind {
        Kind::Child { ns_flags, .. } => {
            assert_eq!(ns_flags, 0, "{} runs outside any namespace", p.name)
        }
        Kind::Clone(_) | Kind::Here { .. } | Kind::Network { .. } => panic!("{} is not a child probe", p.name),
    }
}
#[test]
fn the_root_listing_block_is_three_outer_legs_in_order() {
    let want = ["readdir(/)", "open(/bin, O_RDONLY) by name", "creat(/, O_CREAT|O_EXCL)"];
    let mut at = 0;
    for p in PROBES {
        if at < want.len() && p.name == want[at] {
            assert!(matches!(p.group, Group::Census), "{} is not a Census leg", p.name);
            match p.kind {
                Kind::Child { ns_flags, .. } => {
                    assert_eq!(ns_flags, 0, "{} runs outside any namespace", p.name)
                }
                Kind::Clone(_) | Kind::Here { .. } | Kind::Network { .. } => panic!("{} is not a child probe", p.name),
            }
            at += 1;
        }
    }
    assert_eq!(at, want.len(), "root-listing legs missing from PROBES");
}

/// The leg of the namespace rung through a user namespace is a census row
/// that runs its own unshare, in a child with no namespace flags: an
/// `EPERM` of `CLONE_NEWUSER` is then a denial with its errno, not a skip
/// of the clone.
#[test]
fn the_user_namespace_leg_is_a_census_row_of_its_own() {
    let p = find(USERNS_LEG).expect("the row exists");
    assert!(p.group == Group::Census);
    assert!(matches!(p.kind, Kind::Child { ns_flags: 0, .. }));
    let p = find(USERNS_CHROOT).expect("the row exists");
    assert!(p.group == Group::Census);
    assert!(matches!(p.kind, Kind::Child { ns_flags: 0, .. }));
}

/// The rows of the classes of podssh and podnet: census rows, each in a
/// child with no namespace flag, but the row of `/proc/self/exe`, which
/// runs in the probe process: a host with no `/proc` starts no child.
#[test]
fn the_rows_of_the_host_classes_are_census_rows() {
    let rows = [
        "bind(127.0.0.1:0)",
        "listen after bind(127.0.0.1:0)",
        "socket(AF_INET, SOCK_DGRAM)+connect",
        "socket(AF_INET6, SOCK_DGRAM)+connect",
        "socket(AF_INET, SOCK_RAW)",
        "socket(AF_PACKET, SOCK_RAW)",
        "connect(127.0.0.1:1)",
        "stat(/dev/pts)",
        "readlink(/proc/self/exe)",
        "tty_nr of /proc/self/stat",
        "open(/dev/tty, O_NONBLOCK)+poll",
        "line of getuid() in /etc/passwd",
        "line of getgid() in /etc/group",
        "creat($HOME/.pod-hostprobe)",
        "subid(caller)",
        "subid(root)",
        "newuidmap",
        "newgidmap",
        "statfs(/etc/ssl)",
        "getenv(HTTPS_PROXY)",
        "getenv(SSL_CERT_FILE)+read",
        "read(/etc/resolv.conf)",
        "read(/proc/net/route)",
        "read(/proc/net/ipv6_route)",
    ];
    for name in rows {
        let p = find(name).unwrap_or_else(|| panic!("no row {name}"));
        assert!(p.group == Group::Census, "{name}");
        match p.kind {
            Kind::Here { .. } => assert_eq!(name, "readlink(/proc/self/exe)"),
            Kind::Child { ns_flags, .. } => assert_eq!(ns_flags, 0, "{name}"),
            Kind::Clone(_) | Kind::Network { .. } => panic!("{name} is not a child probe"),
        }
    }
    let here: Vec<&str> = PROBES.iter().filter(|p| matches!(p.kind, Kind::Here { .. })).map(|p| p.name).collect();
    assert_eq!(here, ["readlink(/proc/self/exe)"]);
}

/// The rows that read the host in the probe process read the same as a
/// child: the body changes nothing.
#[test]
fn the_row_of_the_running_binary_reads_it_here() {
    let o = p_readlink_exe();
    assert_eq!(o.verdict, crate::verdict::Verdict::Ok, "{o:?}");
    assert!(o.reason.is_empty(), "the path of the binary is in the reason: {}", o.reason);
}

/// The rows that send a packet out are census rows of their own kind, in
/// the order of `NETWORK_ROWS`; with no setting, each is a skip that names
/// the setting, and no child runs.
#[test]
fn the_rows_that_send_a_packet_are_off_by_default() {
    let got: Vec<&str> = PROBES.iter().filter(|p| matches!(p.kind, Kind::Network { .. })).map(|p| p.name).collect();
    assert_eq!(got.as_slice(), NETWORK_ROWS);
    let spawner = crate::child::Spawner::new(&crate::Settings::default());
    assert!(!spawner.network);
    for name in NETWORK_ROWS {
        let p = find(name).unwrap_or_else(|| panic!("no row {name}"));
        assert!(p.group == Group::Census, "{name}");
        let o = p.measure(&spawner);
        assert_eq!(o.verdict, crate::verdict::Verdict::Skip, "{name}: {o:?}");
        assert!(o.reason.contains("Settings::network"), "{name}: {}", o.reason);
    }
}

/// Each scratch path of a probe is new: two names differ, and a file at the
/// fixed path of before (left by a killed probe or another tool) does not
/// make the row of exec a skip (PodUtils/podvm#569).
#[test]
fn a_scratch_path_is_new_for_each_probe() {
    let make = || scratch::make_new("/tmp/execprobe", |p| scratch::create_exclusive(p, 0o600)).unwrap();
    let ((a, fa), (b, fb)) = (make(), make());
    for (path, fd) in [(&a, fa), (&b, fb)] {
        let _ = sys::close(fd);
        let _ = scratch_dir::unscratch(path);
    }
    assert_ne!(a, b);
    let random = a.strip_prefix("/tmp/execprobe-").unwrap_or_else(|| panic!("{a}"));
    assert!(random.len() == 16 && random.bytes().all(|b| b.is_ascii_hexdigit()), "{a}");
    let old = "/tmp/execprobe";
    let made = !std::path::Path::new(old).exists() && std::fs::write(old, b"left by another run").is_ok();
    let out = census::p_exec_file();
    if made {
        let _ = std::fs::remove_file(old);
    }
    assert_ne!(out.errno, Some(sys::EEXIST), "a file at the old path decides the row: {out:?}");
}

/// The skip line of the root-squash row names no path of a test fixture,
/// and a directory that exists is the one that the row writes into
/// (PodUtils/podvm#708).
#[test]
fn the_root_squash_row_names_no_fixture_path_in_its_skip() {
    let missing = "/nonexistent/pod-hostprobe-squash";
    let skip = write_squash(&[missing]);
    assert_eq!(skip.verdict, crate::verdict::Verdict::Skip);
    assert!(!skip.reason.contains(missing), "{}", skip.reason);
    if !SQUASH_FIXTURES.iter().any(|d| std::path::Path::new(d).exists()) {
        let row = p_write_squash();
        assert!(!row.reason.contains("squash-probe"), "the row names a fixture path: {}", row.reason);
    }
    let dir = std::env::temp_dir().join(format!("pod-hostprobe-squash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let there = dir.to_string_lossy().into_owned();
    let row = write_squash(&[missing, &there]);
    assert_eq!(row.verdict, crate::verdict::Verdict::Ok, "{}", row.reason);
    assert!(row.reason.ends_with(&there), "{}", row.reason);
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0, "the row left its file");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The three proc rows are census rows that run in a child with no namespace
/// flag: the body makes the namespaces itself.
#[test]
fn the_proc_rows_are_census_rows_of_a_child() {
    for name in [PROC_USER_PID, PROC_USER_NS, PROC_BIND] {
        let p = find(name).unwrap_or_else(|| panic!("no row {name}"));
        assert!(p.group == Group::Census, "{name}");
        assert!(matches!(p.kind, Kind::Child { ns_flags: 0, .. }), "{name}");
    }
}

/// The exit status of the child of the PID namespace gives the row: 0 is
/// `ok`, the code is the errno, and a signal is a skip.
#[test]
fn the_status_of_the_pid_child_gives_a_verdict_and_an_errno() {
    use crate::verdict::Verdict;
    assert_eq!(from_status(0).verdict, Verdict::Ok);
    let eperm = from_status(1 << 8);
    assert_eq!((eperm.verdict, eperm.errno), (Verdict::Denied, Some(sys::EPERM)));
    assert!(eperm.reason.contains("EPERM"), "{}", eperm.reason);
    let eacces = from_status(13 << 8);
    assert_eq!((eacces.verdict, eacces.errno), (Verdict::Denied, Some(sys::EACCES)));
    let killed = from_status(9);
    assert_eq!((killed.verdict, killed.errno), (Verdict::Skip, None));
}

/// The row `netns wire` is a census row of a child with no namespace flag.
#[test]
fn the_wire_row_is_a_census_row_of_a_child() {
    let p = find(NETNS_WIRE).expect("the row exists");
    assert!(p.group == Group::Census);
    assert!(matches!(p.kind, Kind::Child { ns_flags: 0, .. }));
}

/// A TUN gives `wire tun`; a veth wire gives `wire veth` and the errno of
/// the TUN; no wire gives a denial with both errnos.
#[test]
fn the_wire_row_names_the_wire_and_each_refusal() {
    use crate::verdict::Verdict;
    use crate::wire::{Attempt, Kind as Wire};
    let tun = wire_outcome(&Attempt { wire: Some(Wire::Tun), tun: None, veth: None });
    assert_eq!((tun.verdict, tun.value("wire")), (Verdict::Ok, Some("tun")));
    assert_eq!(tun.value("tun"), None);
    let veth = wire_outcome(&Attempt { wire: Some(Wire::Veth), tun: Some(sys::ENOENT), veth: None });
    assert_eq!((veth.verdict, veth.value("wire"), veth.value("tun")), (Verdict::Ok, Some("veth"), Some("ENOENT")));
    let none = wire_outcome(&Attempt { wire: None, tun: Some(sys::ENOENT), veth: Some(sys::EPERM) });
    assert_eq!((none.verdict, none.errno), (Verdict::Denied, Some(sys::EPERM)));
    assert_eq!(
        (none.value("wire"), none.value("tun"), none.value("veth")),
        (Some("none"), Some("ENOENT"), Some("EPERM"))
    );
}

/// The README gives the number of the rows of `PROBES`.
#[test]
fn the_readme_counts_the_rows() {
    let readme = include_str!("../../README.md");
    let want = format!("`PROBES` ({} rows:", PROBES.len());
    assert!(readme.contains(&want), "the README does not say `{want}`");
    assert!(readme.contains(&format!("({} rows)", PROBES.len())), "the checklist has a stale count");
}
