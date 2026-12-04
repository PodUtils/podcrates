//! A disk of the tree of an image (PodUtils/podvm#705 ask 1). `debugfs`
//! and `e2fsck` of e2fsprogs read the disk where the host has them.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pod_core::Class;
use pod_hostprobe::sys::{self, CBuf};

use super::image;
use super::inode;
use super::tree::{Kind, Meant, Tree, capability_as_v2};
use super::{BLOCK, Names};

const DEBUGFS: &str = "/usr/sbin/debugfs";
const E2FSCK: &str = "/usr/sbin/e2fsck";

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pod-guest-ext4-image-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir(&d).unwrap();
    d
}

fn e2fsprogs() -> bool {
    let have = Path::new(DEBUGFS).exists() && Path::new(E2FSCK).exists();
    if !have {
        eprintln!("SKIP: no e2fsprogs on this host; the encoder tests still run");
    }
    have
}

/// A v2 file capability with `cap_net_raw` (13) effective and permitted.
const CAP: &str = "0100000200200000000000000000000000000000";
/// A POSIX ACL of the VFS: the owner rw, the user 1000 r, the group r, the
/// mask r and the others r.
const ACL: &str = "02000000010006000000000002000400e8030000040004000000000010000400000000002000040000000000";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn names() -> Names {
    Names { uuid: [7; 16], hash_seed: [9; 16], label: "podvm-root".into() }
}

/// The tree of the tests: each kind of file, a hard link, a directory of
/// mode 0000, and the owners, the modes and the attributes of the image.
fn fixture(d: &Path) -> (PathBuf, Meant) {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let r = d.join("rootfs");
    for dir in ["etc", "bin", "closed", "usr/share"] {
        std::fs::create_dir_all(r.join(dir)).unwrap();
    }
    std::fs::write(r.join("etc/hostname"), b"podvm\n").unwrap();
    std::fs::write(r.join("etc/shadow"), b"root:*::0:::::\n").unwrap();
    std::fs::write(r.join("etc/acl"), b"acl\n").unwrap();
    let big: Vec<u8> = (0..12_345u32).map(|i| (i % 251) as u8).collect();
    std::fs::write(r.join("bin/big"), &big).unwrap();
    std::fs::hard_link(r.join("bin/big"), r.join("bin/big2")).unwrap();
    let mut zeros = vec![0u8; 3 * 4096];
    zeros.push(b'x');
    std::fs::write(r.join("bin/zeros"), &zeros).unwrap();
    std::fs::write(r.join("bin/ping"), b"ping").unwrap();
    std::fs::write(r.join("empty"), b"").unwrap();
    std::fs::write(r.join("closed/inner"), b"inner").unwrap();
    symlink("busybox", r.join("bin/sh")).unwrap();
    symlink("x".repeat(100), r.join("long")).unwrap();
    let fifo = CBuf::new(r.join("fifo").to_str().unwrap()).unwrap();
    sys::mknodat(sys::AT_FDCWD as i64, &fifo, sys::S_IFIFO | 0o600, 0).unwrap();
    std::fs::set_permissions(r.join("closed"), std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut m = Meant::default();
    m.owners.insert("etc/shadow".into(), (0, 42, 0o640));
    m.owners.insert("bin/ping".into(), (0, 0, 0o4755));
    m.owners.insert("etc/acl".into(), (7, 8, 0o644));
    m.unset.insert("bin/ping".into(), vec![("security.capability".into(), unhex(CAP))]);
    m.unset.insert(
        "etc/acl".into(),
        vec![("system.posix_acl_access".into(), unhex(ACL)), ("user.big".into(), vec![0xab; 2000])],
    );
    m.unset.insert("etc/hostname".into(), vec![("user.k".into(), b"v".to_vec())]);
    (r, m)
}

fn create(img: &Path, blocks: u64) -> std::fs::File {
    let f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).open(img).unwrap();
    f.set_len(blocks * BLOCK).unwrap();
    f
}

fn build(t: &Tree, img: &Path) -> image::Plan {
    let p = image::plan(t).unwrap();
    image::write(&p, t, &create(img, p.layout.blocks), &names()).unwrap();
    p
}

fn debugfs(img: &Path, cmd: &str) -> Vec<u8> {
    std::process::Command::new(DEBUGFS).args(["-R", cmd]).arg(img).output().unwrap().stdout
}

/// Check each case: the output of `cat` is the bytes; the output of each
/// other command holds them.
fn check(img: &Path, cases: &[(String, Vec<u8>)]) {
    for (cmd, want) in cases {
        let got = debugfs(img, cmd);
        let hit = if cmd.starts_with("cat ") { got == *want } else { got.windows(want.len()).any(|w| w == &want[..]) };
        assert!(hit, "{cmd}: {:?} is not in {:?}", String::from_utf8_lossy(want), String::from_utf8_lossy(&got));
    }
}

/// `e2fsck -f -n` finds no fault but the missing `lost+found`, which the
/// disk does not have.
fn fsck(img: &Path) {
    let out = std::process::Command::new(E2FSCK).args(["-f", "-n"]).arg(img).output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let faults: Vec<&str> = text.lines().filter(|l| l.contains('?') && !l.contains("/lost+found not found")).collect();
    assert!(faults.is_empty(), "e2fsck: {faults:?}\n{text}");
    assert!(out.status.code().is_some_and(|c| c <= 4), "e2fsck {}\n{text}", out.status);
}

fn restore(d: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = std::fs::set_permissions(d.join("rootfs/closed"), std::fs::Permissions::from_mode(0o755));
    let _ = std::fs::remove_dir_all(d);
}

/// One table for each kind of file of the disk, with e2fsprogs as the
/// reader. The disk keeps the owner and the mode of the image,
/// `security.capability`, a POSIX ACL, an attribute in the inode and one
/// in a block of its own, a hard link, both kinds of link, a FIFO and a
/// file in a directory of mode 0000.
#[test]
fn the_disk_keeps_each_kind_of_file_and_each_attribute() {
    if !e2fsprogs() {
        return;
    }
    let d = scratch("kinds");
    let img = d.join("root.img");
    let (r, m) = fixture(&d);
    build(&Tree::walk(&r, &m).unwrap(), &img);
    let big: Vec<u8> = (0..12_345u32).map(|i| (i % 251) as u8).collect();
    let mut zeros = vec![0u8; 3 * 4096];
    zeros.push(b'x');
    let cases: Vec<(String, Vec<u8>)> = vec![
        ("cat /etc/hostname".into(), b"podvm\n".to_vec()),
        ("cat /bin/big".into(), big.clone()),
        ("cat /bin/big2".into(), big),
        ("cat /bin/zeros".into(), zeros),
        ("cat /closed/inner".into(), b"inner".to_vec()),
        ("cat /long".into(), "x".repeat(100).into_bytes()),
        ("stat /etc/shadow".into(), b"Group:    42".to_vec()),
        ("stat /etc/shadow".into(), b"Mode:  0640".to_vec()),
        ("stat /etc/acl".into(), b"User:     7   Group:     8".to_vec()),
        ("stat /bin/ping".into(), b"Mode:  04755".to_vec()),
        ("stat /bin/big".into(), b"Links: 2".to_vec()),
        ("stat /bin/sh".into(), b"Fast link dest: \"busybox\"".to_vec()),
        ("stat /fifo".into(), b"Type: FIFO".to_vec()),
        ("stat /closed".into(), b"Mode:  0000".to_vec()),
        ("stat /empty".into(), b"Size: 0".to_vec()),
        ("stat /".into(), b"Links: 6".to_vec()),
        ("ea_list /etc/hostname".into(), b"user.k (1) = \"v\"".to_vec()),
    ];
    check(&img, &cases);
    for (path, name, want) in [
        ("/bin/ping", "security.capability", unhex(CAP)),
        ("/etc/acl", "system.posix_acl_access", unhex(ACL)),
        ("/etc/acl", "user.big", vec![0xab; 2000]),
    ] {
        let out = d.join("ea.out");
        let _ = std::fs::remove_file(&out);
        debugfs(&img, &format!("ea_get -f {} {path} {name}", out.display()));
        assert_eq!(std::fs::read(&out).ok(), Some(want), "{path} {name}");
    }
    let acl = String::from_utf8_lossy(&debugfs(&img, "stat /etc/acl")).into_owned();
    assert!(acl.contains("File ACL: "), "user.big is not in a block: {acl}");
    fsck(&img);
    restore(&d);
}

/// The walk takes the owner, the mode and the attributes that the image
/// meant, over the ones of the tree; a hard link is one node of two
/// names. It holds with no e2fsprogs on the host.
#[test]
fn the_walk_takes_the_owners_and_the_attributes_of_the_image() {
    let d = scratch("walk");
    let (r, m) = fixture(&d);
    let t = Tree::walk(&r, &m).unwrap();
    let node = |path: &str| {
        let mut n = 0;
        for part in path.split('/') {
            let Kind::Dir(list) = &t.nodes[n].kind else { panic!("{path}: {part} is not in a directory") };
            n = list.iter().find(|(k, _)| k.as_slice() == part.as_bytes()).unwrap_or_else(|| panic!("{path}")).1;
        }
        &t.nodes[n]
    };
    let ping = node("bin/ping");
    assert_eq!((ping.uid, ping.gid, ping.perm), (0, 0, 0o4755));
    assert_eq!(ping.xattrs, [("security.capability".to_string(), unhex(CAP))]);
    let shadow = node("etc/shadow");
    assert_eq!((shadow.uid, shadow.gid, shadow.perm), (0, 42, 0o640));
    assert_eq!(node("bin/big").links, 2);
    assert!(std::ptr::eq(node("bin/big"), node("bin/big2")), "a hard link is one node");
    assert_eq!(node("closed").perm, 0, "the mode of the tree came back after the walk");
    assert!(matches!(node("fifo").kind, Kind::Fifo));
    restore(&d);
}

/// One tree and one set of names give the same bytes: the time of the
/// heads is the time of the newest file, not of the build.
#[test]
fn one_tree_gives_the_same_disk_twice() {
    let d = scratch("same");
    let (r, m) = fixture(&d);
    let t = Tree::walk(&r, &m).unwrap();
    build(&t, &d.join("a.img"));
    build(&t, &d.join("b.img"));
    assert!(std::fs::read(d.join("a.img")).unwrap() == std::fs::read(d.join("b.img")).unwrap());
    restore(&d);
}

/// Each attribute that the disk cannot hold refuses the plan by its path
/// and its name.
#[test]
fn the_plan_refuses_what_the_disk_cannot_hold() {
    let d = scratch("refuse");
    let r = d.join("rootfs");
    std::fs::create_dir_all(&r).unwrap();
    std::fs::write(r.join("f"), b"f").unwrap();
    for (attr, want) in [
        (("foo.bar", vec![1]), "/f: the attribute foo.bar"),
        (("user.huge", vec![0; 5000]), "/f: 1 attributes with 5000 bytes"),
        (("system.posix_acl_access", unhex("0100000001000600ffffffff")), "not version 2"),
    ] {
        let m = Meant {
            owners: HashMap::new(),
            unset: HashMap::from([("f".to_string(), vec![(attr.0.to_string(), attr.1)])]),
        };
        let err = image::plan(&Tree::walk(&r, &m).unwrap()).unwrap_err();
        assert!(err.to_string().contains(want), "{want:?} is not in {err}");
        assert_eq!(err.class, Class::Data, "{err}");
    }
    let e = Tree::walk(&r.join("f"), &Meant::default()).unwrap_err();
    assert_eq!(e.class, Class::Usage, "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The extent tree of each count of runs: in the inode up to 4, one level
/// of leaves above that, and a refusal past 4 leaves of 340.
#[test]
fn the_extents_of_each_count_of_runs() {
    for (runs, leaves) in [(0usize, 0usize), (1, 0), (4, 0), (5, 1), (340, 1), (341, 2), (1360, 4)] {
        let r: Vec<(u64, u64)> = (0..runs as u64).map(|i| (100 + 3 * i, 2)).collect();
        let at: Vec<u64> = (0..leaves as u64).map(|i| 9000 + i).collect();
        let e = inode::extents(&r, &at).unwrap();
        assert_eq!(e.leaves.len(), leaves, "{runs} runs");
        assert_eq!(&e.iblock[..2], &[0x0a, 0xf3], "{runs} runs: the magic");
        assert_eq!(u16::from_le_bytes([e.iblock[6], e.iblock[7]]), u16::from(leaves > 0));
    }
    let r: Vec<(u64, u64)> = (0..1361).map(|i| (100 + 3 * i, 2)).collect();
    assert!(inode::extents(&r, &[1, 2, 3, 4, 5]).unwrap_err().contains("1360 at most"));
    assert!(inode::extents(&[(5, 0)], &[]).is_err(), "an empty run");
}

/// `put` adds a file of the caller over the tree: a new directory above
/// it, a file of one name replaced in place, a hard link that keeps its
/// other name. A free space of the caller stays free on the disk.
#[test]
fn a_file_of_the_caller_and_a_free_space_go_onto_the_disk() {
    let d = scratch("put");
    let (r, m) = fixture(&d);
    let mut t = Tree::walk(&r, &m).unwrap();
    let agent = d.join("agent");
    std::fs::write(&agent, b"#!/bin/sh\n").unwrap();
    let reg = || Kind::Reg { src: agent.clone(), size: 10 };
    t.put("/opt/podvm/agent", reg(), 0o755).unwrap();
    t.put("/etc/hostname", reg(), 0o600).unwrap();
    t.put("/bin/big2", reg(), 0o700).unwrap();
    for (path, want) in
        [("/etc/hostname/x", "above it is not a directory"), ("/usr", "a directory there"), ("/", "no name")]
    {
        let e = t.put(path, reg(), 0o644).unwrap_err();
        assert!(e.to_string().contains(want), "{path}: {e}");
        assert_eq!(e.class, Class::Usage);
    }
    assert!(t.put("/a/../b", reg(), 0o644).is_err(), "a path with ..");
    let plain = image::plan(&t).unwrap();
    let spare = image::plan_with(&t, 3000, 500).unwrap();
    assert!(spare.layout.free_blocks() >= plain.layout.free_blocks() + 3000, "{spare:?}");
    assert!(spare.layout.inodes() >= plain.layout.inodes() + 500, "{spare:?}");
    if e2fsprogs() {
        let img = d.join("put.img");
        image::write(&spare, &t, &create(&img, spare.layout.blocks), &names()).unwrap();
        let big: Vec<u8> = (0..12_345u32).map(|i| (i % 251) as u8).collect();
        check(
            &img,
            &[
                ("cat /opt/podvm/agent".into(), b"#!/bin/sh\n".to_vec()),
                ("cat /etc/hostname".into(), b"#!/bin/sh\n".to_vec()),
                ("cat /bin/big".into(), big),
                ("stat /bin/big".into(), b"Links: 1".to_vec()),
                ("stat /opt".into(), b"Mode:  0755".to_vec()),
                ("stat /etc/hostname".into(), b"Mode:  0600".to_vec()),
            ],
        );
        let ea = String::from_utf8_lossy(&debugfs(&img, "ea_list /etc/hostname")).into_owned();
        assert!(!ea.contains("user.k"), "the new file kept the attribute of the old one: {ea}");
        let head = String::from_utf8_lossy(&debugfs(&img, "stats -h")).into_owned();
        let free: u64 = head
            .lines()
            .find_map(|l| l.strip_prefix("Free blocks:"))
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or_else(|| panic!("no free blocks in {head}"));
        assert!(free >= 3000, "{free} free blocks");
        fsck(&img);
    }
    restore(&d);
}

/// A file that grows after the walk is refused by its path.
#[test]
fn a_file_that_changed_after_the_walk_is_refused() {
    let d = scratch("grew");
    let r = d.join("rootfs");
    std::fs::create_dir_all(&r).unwrap();
    std::fs::write(r.join("f"), b"one").unwrap();
    let t = Tree::walk(&r, &Meant::default()).unwrap();
    std::fs::write(r.join("f"), b"one and more").unwrap();
    let p = image::plan(&t).unwrap();
    let e = image::write(&p, &t, &create(&d.join("x.img"), p.layout.blocks), &names()).unwrap_err();
    assert!(e.to_string().contains("changed while its disk was built"), "{e}");
    assert_eq!(e.class, Class::Data);
    let _ = std::fs::remove_dir_all(&d);
}

/// The sidecar of `pod-extract` gives the owners and the attributes that
/// are not on the tree: a later row of a path wins, a leading `/` goes, an
/// attribute with no value carries nothing, and a row that does not parse
/// names its line (T-1810).
#[test]
fn the_meant_of_a_sidecar() {
    use pod_extract::sidecar::Meta;
    use pod_extract::xattr::Unset;
    let row = |path: &str, gid: u64, mode: u32, xattrs: Vec<Unset>| Meta {
        path: path.into(),
        uid: 0,
        gid,
        mode,
        applied_uid: 1000,
        applied_gid: 1000,
        reason: None,
        applied_mode: None,
        xattrs,
    };
    let x = |name: &str, value: Option<Vec<u8>>| Unset {
        path: "bin/ping".into(),
        name: name.into(),
        value,
        reason: "EPERM".into(),
    };
    let rows = [
        row("etc/shadow", 0, 0o600, Vec::new()),
        row("bin/ping", 0, 0o4755, vec![x("security.capability", Some(unhex(CAP))), x("user.big", None)]),
        row("/usr/bin/su", 0, 0o4755, Vec::new()),
        row("etc/shadow", 42, 0o640, Vec::new()),
    ];
    let text: String = rows.iter().map(|r| r.to_json() + "\n").collect();
    let want = Meant {
        owners: HashMap::from([
            ("etc/shadow".to_string(), (0, 42, 0o640)),
            ("bin/ping".to_string(), (0, 0, 0o4755)),
            ("usr/bin/su".to_string(), (0, 0, 0o4755)),
        ]),
        unset: HashMap::from([("bin/ping".to_string(), vec![("security.capability".to_string(), unhex(CAP))])]),
    };
    assert_eq!(Meant::from_sidecar(&text).unwrap(), want);
    let e = Meant::from_sidecar("{\"path\":\"etc\"}\n").unwrap_err();
    assert!(e.text().starts_with("line 1 of the sidecar does not parse"), "{e}");
    assert_eq!(e.class, Class::Protocol, "{e}");
}

/// A `security.capability` of the tree goes onto the disk as v2
/// (PodUtils/podvm#753): v3 loses its root id and keeps its flags and
/// sets; v1 and v2 stay; each other value is refused with its size.
#[test]
fn a_capability_of_the_tree_becomes_v2() {
    let v3 = |root: &str| unhex(&format!("0100000300200000010000000000000002000000{root}"));
    let v2 = unhex("0100000200200000010000000000000002000000");
    assert_eq!(capability_as_v2(&v3("e8030000")), Ok(v2.clone()), "v3 of the root id 1000");
    assert_eq!(capability_as_v2(&v3("00000000")), Ok(v2.clone()), "v3 of the root id 0");
    let no_flag = unhex("000000030020000000000000000000000000000001000000");
    assert_eq!(capability_as_v2(&no_flag), Ok(unhex(&CAP.replacen("01", "00", 1))), "no effective flag");
    for keep in [v2, unhex("010000010020000000000000")] {
        assert_eq!(capability_as_v2(&keep), Ok(keep.clone()), "{keep:02x?}");
    }
    for bad in [
        "",
        "010000",
        "0100000300200000000000000000000000000000",
        "010000020020000000000000000000000000000000000000",
        "0100000400200000000000000000000000000000",
    ] {
        let e = capability_as_v2(&unhex(bad)).unwrap_err();
        assert!(e.contains("not v1, v2 or v3"), "{bad}: {e}");
    }
}

/// A `security.capability` that the caller gives stays byte for byte, v3
/// too, and a hard link has the value of its first name.
#[test]
fn a_capability_of_the_caller_stays_byte_for_byte() {
    let d = scratch("capability");
    let r = d.join("rootfs");
    std::fs::create_dir_all(&r).unwrap();
    std::fs::write(r.join("ping"), b"ping").unwrap();
    std::fs::hard_link(r.join("ping"), r.join("ping6")).unwrap();
    let v3 = unhex("0100000300200000000000000000000000000000e8030000");
    let m = Meant {
        owners: HashMap::new(),
        unset: HashMap::from([("ping".to_string(), vec![("security.capability".to_string(), v3.clone())])]),
    };
    let t = Tree::walk(&r, &m).unwrap();
    let Kind::Dir(list) = &t.nodes[0].kind else { panic!("the root is not a directory") };
    assert_eq!(list.len(), 2, "{list:?}");
    assert_eq!(list[0].1, list[1].1, "a hard link is one node");
    assert_eq!(t.nodes[list[1].1].xattrs, [("security.capability".to_string(), v3)], "the hard link");
    let _ = std::fs::remove_dir_all(&d);
}
