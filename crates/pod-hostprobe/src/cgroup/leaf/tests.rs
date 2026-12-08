use std::path::{Path, PathBuf};

use super::*;
use crate::cgroup::{self, CGROUP_SUPER_MAGIC, CGROUP2_SUPER_MAGIC};
use crate::sys::{self, Errno};

const SERVICE: &str = "user.slice/user-1000.slice/user@1000.service";
const MEMBERSHIP: &str = "0::/user.slice/user-1000.slice/user@1000.service/app.slice/run.scope\n";

/// A made-up hierarchy of a systemd user session: the delegated service,
/// `app.slice` and the scope of the shell. `offered` is the
/// `cgroup.controllers` of the root and each directory under the service.
/// Only the directory `writable` passes the write test.
fn tree(name: &str, offered: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("pod-hostprobe-leaf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let service = root.join(SERVICE);
    let scope = service.join("app.slice/run.scope");
    std::fs::create_dir_all(&scope).unwrap();
    for d in [root.clone(), service.clone(), service.join("app.slice"), scope.clone()] {
        std::fs::write(d.join("cgroup.controllers"), offered).unwrap();
    }
    root
}

fn leg(root: &Path, magic: Result<u64, Errno>, membership: &str, writable: Option<&Path>) -> Leg {
    let at = writable.map(Path::to_path_buf);
    cgroup::assess(magic, membership, root, &move |d: &Path| match &at {
        Some(a) if d == a => Ok(()),
        _ => Err(sys::EACCES),
    })
}

fn io(errno: Errno) -> io::Error {
    io::Error::from_raw_os_error(errno.0)
}

/// One table: the host (the leg, the directories with a process, the
/// answer of the write of `cgroup.subtree_control`) and the decision of
/// a report: the directory of the leaf with its controllers, or the
/// word of `why`. Each [`Why`] has a row.
#[test]
fn the_leaf_or_the_why_follows_the_host() {
    let root = tree("table", "cpu memory pids\n");
    let service = root.join(SERVICE);
    let app = service.join("app.slice");
    let scope = app.join("run.scope");
    let all = "memory cpu pids";
    type Write = fn(&Path) -> Result<(), io::Error>;
    type Case<'a> = (&'a str, Leg, Vec<PathBuf>, Write, Result<(PathBuf, &'a str), Why>);
    let ok: Write = |_| Ok(());
    let eacces: Write = |_| Err(io(sys::EACCES));
    let ebusy: Write = |_| Err(io(sys::EBUSY));
    let einval: Write = |_| Err(io(sys::EINVAL));
    let tmpfs = 0x0102_1994;
    // (name, leg, directories with a process, the write, the answer)
    let cases: Vec<Case> = vec![
        (
            "the delegated directory with no process",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app)),
            vec![],
            ok,
            Ok((app.clone(), all)),
        ),
        (
            "the directory holds a process: the leaf goes in its parent",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app)),
            vec![app.clone()],
            ok,
            Ok((service.clone(), all)),
        ),
        ("statfs fails", leg(&root, Err(sys::ENOENT), MEMBERSHIP, None), vec![], ok, Err(Why::NoMount)),
        ("cgroup v1", leg(&root, Ok(CGROUP_SUPER_MAGIC), MEMBERSHIP, None), vec![], ok, Err(Why::CgroupV1)),
        ("a hybrid: tmpfs", leg(&root, Ok(tmpfs), MEMBERSHIP, None), vec![], ok, Err(Why::CgroupV1)),
        ("no line 0::", leg(&root, Ok(CGROUP2_SUPER_MAGIC), "1:cpu:/\n", None), vec![], ok, Err(Why::NoMembership)),
        ("no write", leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, None), vec![], ok, Err(Why::NoWrite)),
        (
            "the root of the hierarchy",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), "0::/\n", Some(&root)),
            vec![],
            ok,
            Err(Why::Root),
        ),
        (
            "the scope is the cgroup of this process, and its parent holds a process",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&scope)),
            vec![app.clone()],
            ok,
            Err(Why::HoldsProcess),
        ),
        (
            "a parent of another owner",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app)),
            vec![app.clone()],
            eacces,
            Err(Why::OtherOwner),
        ),
        (
            "the write finds a process that this PID namespace cannot see",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app)),
            vec![],
            ebusy,
            Err(Why::HoldsProcess),
        ),
        (
            "the directory offers no controller of the limits",
            Leg {
                own: Some(MEMBERSHIP[3..].trim_end().to_string()),
                verdict: Delegation::None(Reason::MissingControllers {
                    path: app.clone(),
                    offered: vec!["io".into()],
                    missing: WANTED.iter().map(|w| w.to_string()).collect(),
                }),
            },
            vec![],
            ok,
            Err(Why::MissingControllers),
        ),
        (
            "the write fails otherwise",
            leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app)),
            vec![app.clone()],
            einval,
            Err(Why::ControllersRefused),
        ),
    ];
    let mut seen = Vec::new();
    for (name, leg, busy, write, want) in cases {
        let holds = |d: &Path| busy.iter().any(|b| b == d);
        let mut enable = |d: &Path, n: &[&str]| {
            let control = d.join("cgroup.subtree_control");
            write(d).map_err(|e| refused_write(&control, &n.join(" "), &e))
        };
        let got = assess(&leg, &root, &holds, &mut enable);
        match (&got, &want) {
            (Ok(p), Ok((dir, controllers))) => {
                assert_eq!(&p.dir, dir, "{name}");
                assert_eq!(p.controllers.join(" "), *controllers, "{name}");
                assert_eq!(p.home, scope, "{name}");
            }
            (Err(r), Err(why)) => {
                assert_eq!(r.why, *why, "{name}: {}", r.detail);
                // One true line, never an empty reason.
                assert!(!r.detail.is_empty() && !r.detail.contains('\n'), "{name}");
                seen.push(r.why);
            }
            _ => panic!("{name}: {got:?}, not {want:?}"),
        }
    }
    for why in Why::ALL {
        assert!(seen.contains(&why), "no row gives {}", why.word());
    }
    let _ = std::fs::remove_dir_all(&root);
}

/// `missing-controllers` and the subset of the controllers: the probe
/// names the controllers that a leaf gets, and a run that needs one more
/// refuses by name.
#[test]
fn the_probe_names_the_controllers_that_a_leaf_gets() {
    let mut ok = |_: &Path, _: &[&str]| -> Result<(), (Why, String)> { Ok(()) };
    let none = |_: &Path| false;
    for (offered, probe, run_cpu) in [
        ("cpu memory pids\n", Ok("memory cpu pids"), true),
        ("memory pids\n", Ok("memory pids"), false),
        ("io hugetlb\n", Err(Why::MissingControllers), false),
        ("", Err(Why::MissingControllers), false),
    ] {
        let root = tree(&format!("subset-{}", offered.len()), offered);
        let app = root.join(SERVICE).join("app.slice");
        let leg = leg(&root, Ok(CGROUP2_SUPER_MAGIC), MEMBERSHIP, Some(&app));
        let got = assess(&leg, &root, &none, &mut ok);
        match (&got, probe) {
            (Ok(p), Ok(c)) => assert_eq!(p.controllers.join(" "), c, "{offered:?}"),
            (Err(r), Err(w)) => assert_eq!(r.why, w, "{offered:?}: {}", r.detail),
            _ => panic!("{offered:?}: {got:?}"),
        }
        let run = decide(&leg, &root, &["cpu"], &none, &mut ok);
        assert_eq!(run.is_ok(), run_cpu, "{offered:?}: {run:?}");
        if let Err(r) = run {
            assert_eq!(r.why, Why::MissingControllers, "{offered:?}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// The probe writes no controller: [`dry_enable`] reads
/// `cgroup.subtree_control`, checks `cgroup.controllers`, and opens the
/// file for write only where a controller is off.
#[test]
fn the_dry_enable_writes_nothing() {
    let root = tree("dry", "cpu memory pids\n");
    let app = root.join(SERVICE).join("app.slice");
    let control = app.join("cgroup.subtree_control");
    // No file: the open fails, and the reason names its errno.
    let (why, line) = dry_enable(&app, &["memory"]).unwrap_err();
    assert_eq!(why, Why::ControllersRefused, "{line}");
    assert!(line.contains("+memory"), "{line}");
    std::fs::write(&control, "").unwrap();
    assert_eq!(dry_enable(&app, &["memory", "pids"]), Ok(()));
    assert_eq!(std::fs::read_to_string(&control).unwrap(), "");
    std::fs::write(&control, "memory pids\n").unwrap();
    assert_eq!(dry_enable(&app, &["memory", "pids"]), Ok(()));
    let (why, line) = dry_enable(&app, &["rdma"]).unwrap_err();
    assert_eq!(why, Why::MissingControllers, "{line}");
    let _ = std::fs::remove_dir_all(&root);
}

/// Each word of `why` is distinct and has the shape of a JSON value that
/// a reader can match.
#[test]
fn each_why_has_one_word() {
    let words: Vec<&str> = Why::ALL.iter().map(|w| w.word()).collect();
    for (i, w) in words.iter().enumerate() {
        assert!(w.bytes().all(|b| b.is_ascii_lowercase() || b == b'-' || b.is_ascii_digit()), "{w}");
        assert!(!words[..i].contains(w), "{w} twice");
    }
}

/// The probe of this host writes nothing and gives a leaf under the root
/// of the hierarchy, or one word and one line of `why`.
#[test]
fn the_probe_of_this_host_gives_a_leaf_or_one_line() {
    match probe() {
        Ok(p) => {
            assert!(p.dir.starts_with(cgroup::ROOT) && p.dir != Path::new(cgroup::ROOT), "{p:?}");
            assert!(!p.controllers.is_empty(), "{p:?}");
        }
        Err(r) => assert!(!r.detail.is_empty() && !r.detail.contains('\n'), "{}: {}", r.why.word(), r.detail),
    }
}
