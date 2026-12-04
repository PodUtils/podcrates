//! A `security.capability` of the tree goes onto the disk as v2
//! (PodUtils/podvm#753): an extraction in a user namespace leaves v3 with
//! the host uid of the root of that namespace as its root id, and the
//! kernel of a guest ignores that value.
//!
//! The tree holds a v3 value with a root id that is not 0, a hard link of
//! the v3 file, a v3 value that the caller replaces and, as root, a v2
//! value. As root, the test sets v3 with the root id 1000. As another
//! user, a child of this binary in a user namespace of one id sets v2, and
//! the kernel keeps v3 with the uid of the user as the root id. Where the
//! kernel gives neither, the test says `skipping` and passes. With no
//! libtest (`harness = false`): the child calls `unshare(2)` from a
//! process with one thread.

#[cfg(target_os = "linux")]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(cases::CHILD) {
        std::process::exit(cases::child(&args[2..]));
    }
    let name = "the_walk_writes_a_capability_of_the_tree_as_v2";
    let filters: Vec<&String> = args[1..].iter().filter(|a| !a.starts_with('-')).collect();
    if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
        println!("\nrunning 0 tests\n\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out\n");
        return;
    }
    println!("\nrunning 1 test");
    cases::the_walk_writes_a_capability_of_the_tree_as_v2();
    println!("test {name} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\n");
}

#[cfg(not(target_os = "linux"))]
fn main() {}

#[cfg(target_os = "linux")]
mod cases {
    use std::os::unix::fs::MetadataExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;

    use pod_guest::ext4::tree::{Kind, Meant, Tree};
    use pod_guest::ext4::{BLOCK, Names, image};
    use pod_hostprobe::sys::{self, CBuf};
    use pod_testkit::host::skip_line;

    /// The first argument of the child that sets a value in a user
    /// namespace: then the path and the value in hex.
    pub const CHILD: &str = "--set-capability-in-userns";
    const NAME: &str = "security.capability";
    const DEBUGFS: &str = "/usr/sbin/debugfs";
    /// `cap_net_raw` (13) effective and permitted: v2, and v3 with the
    /// root id 1000 (`e8030000`) and 0.
    const V2: &str = "0100000200200000000000000000000000000000";
    const V3_1000: &str = "0100000300200000000000000000000000000000e8030000";
    const V3_0: &str = "010000030020000000000000000000000000000000000000";

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    fn set(path: &Path, value: &[u8]) -> Result<(), String> {
        let p = CBuf::new(path.to_str().unwrap()).unwrap();
        let n = CBuf::new(NAME).unwrap();
        sys::lsetxattr(&p, &n, value, 0).map(drop).map_err(|e| format!("setxattr {}: {e:?}", path.display()))
    }

    /// The child: a user namespace with the owner of the file as its root,
    /// then the value on the file. The exit code is the step that failed.
    pub fn child(args: &[String]) -> i32 {
        let (Some(path), Some(hex)) = (args.first(), args.get(1)) else { return 2 };
        let Ok(md) = std::fs::metadata(path) else { return 3 };
        if sys::unshare(sys::CLONE_NEWUSER).is_err() {
            return 4;
        }
        // `setgroups` must read `deny` before a write of `gid_map`.
        let _ = std::fs::write("/proc/self/setgroups", "deny");
        if std::fs::write("/proc/self/uid_map", format!("0 {} 1\n", md.uid())).is_err()
            || std::fs::write("/proc/self/gid_map", format!("0 {} 1\n", md.gid())).is_err()
        {
            return 5;
        }
        match set(Path::new(path), &unhex(hex)) {
            Ok(()) => 0,
            Err(why) => {
                eprintln!("{why}");
                6
            }
        }
    }

    /// A v3 value with a root id that is not 0 on `path`, or the reason
    /// that this host gives none.
    fn set_v3(path: &Path) -> Result<(), String> {
        if pod_testkit::nobody::is_root() {
            set(path, &unhex(V3_1000))?;
        } else {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let out = Command::new(exe).arg(CHILD).arg(path).arg(V2).output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                return Err(format!(
                    "the child in a user namespace did not set {NAME}: {} {}",
                    out.status,
                    String::from_utf8_lossy(&out.stderr)
                ));
            }
        }
        let got = read(path);
        match got.as_deref() {
            Some(v) if v.len() == 24 && v[3] == 3 && v[20..] != [0; 4] => Ok(()),
            _ => Err(format!("the tree does not hold v3 with a root id that is not 0: {got:?}")),
        }
    }

    fn read(path: &Path) -> Option<Vec<u8>> {
        pod_extract::xattr::of_path(path).ok()?.into_iter().find(|(n, _)| n == NAME).map(|(_, v)| v)
    }

    fn node<'t>(t: &'t Tree, path: &str) -> &'t pod_guest::ext4::tree::Node {
        let mut n = 0;
        for part in path.split('/') {
            let Kind::Dir(list) = &t.nodes[n].kind else { panic!("{path}: {part} is not in a directory") };
            n = list.iter().find(|(k, _)| k.as_slice() == part.as_bytes()).unwrap_or_else(|| panic!("{path}")).1;
        }
        &t.nodes[n]
    }

    fn capability(t: &Tree, path: &str) -> Option<Vec<u8>> {
        node(t, path).xattrs.iter().find(|(n, _)| n == NAME).map(|(_, v)| v.clone())
    }

    fn scratch() -> PathBuf {
        let d = std::env::temp_dir().join(format!("pod-guest-capability-tree-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("rootfs/bin")).unwrap();
        d
    }

    pub fn the_walk_writes_a_capability_of_the_tree_as_v2() {
        let d = scratch();
        let r = d.join("rootfs");
        for f in ["ping", "ping2", "given"] {
            std::fs::write(r.join("bin").join(f), f).unwrap();
        }
        let ready = set_v3(&r.join("bin/ping")).and_then(|()| set_v3(&r.join("bin/given")));
        if let Err(why) = ready {
            skip_line(&why);
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
        // A v2 value on the tree needs `CAP_SETFCAP` of the host: root's.
        let root = pod_testkit::nobody::is_root();
        if root {
            set(&r.join("bin/ping2"), &unhex(V2)).unwrap();
        }
        std::fs::hard_link(r.join("bin/ping"), r.join("bin/ping3")).unwrap();
        let mut m = Meant::default();
        m.unset.insert("bin/given".into(), vec![(NAME.into(), unhex(V3_0))]);
        let t = Tree::walk(&r, &m).unwrap();
        assert_eq!(capability(&t, "bin/ping"), Some(unhex(V2)), "the v3 value of the tree");
        assert_eq!(capability(&t, "bin/ping2"), root.then(|| unhex(V2)), "the v2 value of the tree");
        assert!(std::ptr::eq(node(&t, "bin/ping"), node(&t, "bin/ping3")), "a hard link is one node");
        assert_eq!(capability(&t, "bin/given"), Some(unhex(V3_0)), "the value of the caller");
        if !Path::new(DEBUGFS).exists() {
            skip_line("no debugfs on this host: the disk is not read");
            let _ = std::fs::remove_dir_all(&d);
            return;
        }
        let img = d.join("root.img");
        let p = image::plan(&t).unwrap();
        let f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(&img).unwrap();
        f.set_len(p.layout.blocks * BLOCK).unwrap();
        let names = Names { uuid: [7; 16], hash_seed: [9; 16], label: "capability".into() };
        image::write(&p, &t, &f, &names).unwrap();
        let mut cases = vec![("/bin/ping", V2), ("/bin/ping3", V2), ("/bin/given", V3_0)];
        if root {
            cases.push(("/bin/ping2", V2));
        }
        for (path, want) in cases {
            let out = d.join("ea.out");
            let _ = std::fs::remove_file(&out);
            Command::new(DEBUGFS)
                .args(["-R", &format!("ea_get -f {} {path} {NAME}", out.display())])
                .arg(&img)
                .output()
                .unwrap();
            assert_eq!(std::fs::read(&out).ok(), Some(unhex(want)), "{path} on the disk");
        }
        let _ = std::fs::remove_dir_all(&d);
    }
}
