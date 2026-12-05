//! The units of systemd beside a service (a mount, a swap, a drop-in, the
//! unit of a table of nftables) and the marked block of fstab: the golden
//! texts, the names of `systemd-escape`, and `systemd-analyze verify` where
//! the host has it.
//!
//! The sources of the formats: `systemd.mount(5)`, `systemd.swap(5)`,
//! `systemd.unit(5)` (drop-ins, and "String Escaping for Inclusion in Unit
//! Names"), `systemd-escape(1)`, the `nftables.service` of the nftables
//! project, `fstab(5)` and `getmntent(3)`.

mod common;

use std::path::Path;
use std::process::Command;

use common::{golden, podrunner, tool};
use pod_core::Class;
use pod_unit::dropin::DropIn;
use pod_unit::fstab::{self, Entry};
use pod_unit::mount::{Mount, Swap, path_name};
use pod_unit::nftables::{self, Nftables};
use pod_unit::systemd;

fn data() -> Mount {
    let mut mount = Mount::new("LABEL=pod data", Path::new("/var/lib/pod-data"), "podinit");
    mount.fs_type = Some("ext4".into());
    mount.options = vec!["noatime".into(), "nodev".into(), "x-systemd.device-timeout=10%".into()];
    mount
}

fn share() -> Mount {
    let mut mount = Mount::new("nas:/export/pods", Path::new("/srv/pods"), "podinit");
    mount.fs_type = Some("nfs4".into());
    mount.options = vec!["_netdev".into(), "ro".into()];
    mount.network = true;
    mount
}

fn swap() -> Swap {
    let mut swap = Swap::new(Path::new("/swapfile"), "podinit");
    swap.priority = Some(10);
    swap
}

fn table() -> Nftables {
    Nftables::new("podinit", Path::new("/etc/podinit/nftables.conf"), "podinit")
}

/// The names of the examples of `systemd-escape(1)`, `systemd.mount(5)`,
/// `systemd.swap(5)` and `systemd.unit(5)`.
#[test]
fn the_name_of_a_path_is_that_of_systemd_escape() {
    for (path, want) in [
        ("/tmp//waldi/foobar/", "tmp-waldi-foobar"),
        ("/home/lennart", "home-lennart"),
        ("/dev/sda5", "dev-sda5"),
        ("/", "-"),
        ("/Hallöchen, Meister", "Hall\\xc3\\xb6chen\\x2c\\x20Meister"),
        ("/var/lib/pod-data", "var-lib-pod\\x2ddata"),
        ("/.hidden/./a", "\\x2ehidden-a"),
    ] {
        assert_eq!(path_name(Path::new(path)).expect("a name"), want, "{path}");
    }
    for bad in ["relative", "/a/../b", "/a\nb"] {
        assert_eq!(path_name(Path::new(bad)).expect_err("a refusal").class, Class::Usage, "{bad:?}");
    }
    let Some(escape) = tool("systemd-escape") else { return };
    for path in ["/var/lib/pod-data", "/srv/a b/c,d", "/.x/y_z:1", "/mnt/über"] {
        let out = Command::new(escape).args(["--path", path]).output().expect("a run");
        let want = String::from_utf8_lossy(&out.stdout).trim().to_string();
        assert_eq!(path_name(Path::new(path)).expect("a name"), want, "{path}");
    }
}

#[test]
fn a_mount_and_a_swap_are_their_golden_texts() {
    assert_eq!(data().file_name().expect("a name"), "var-lib-pod\\x2ddata.mount");
    golden("var-lib-pod-data.mount", &data().render().expect("a unit"));
    golden("srv-pods.mount", &share().render().expect("a unit"));
    assert_eq!(swap().file_name().expect("a name"), "swapfile.swap");
    golden("swapfile.swap", &swap().render().expect("a unit"));
}

/// A password in the options is refused: a unit is for each user to read.
/// A file of credentials passes.
#[test]
fn a_mount_with_a_password_is_refused() {
    let mut mount = share();
    mount.options.push("password=example".into());
    assert_eq!(mount.render().expect_err("a refusal").class, Class::Usage);
    mount.options.pop();
    mount.options.push("credentials=/etc/podinit/nas.cred".into());
    assert!(mount.render().is_ok());
    mount.fs_type = Some("nfs 4".into());
    assert!(mount.render().is_err());
}

#[test]
fn a_drop_in_is_its_golden_text() {
    let drop = DropIn::new("podrunner.service", "50-podinit", "podinit")
        .line("Service", "ExecStart", "")
        .line("Service", "ExecStart", "/usr/local/bin/podrunner serve")
        .line("Unit", "After", "podinit-nftables.service")
        .line("Service", "Environment", "RUST_LOG=debug");
    assert_eq!(drop.path().expect("a path"), "podrunner.service.d/50-podinit.conf");
    golden("podrunner.service.d-50-podinit.conf", &drop.render().expect("a drop-in"));
    // A token of the form of GitHub, made at run time, so that no scan of
    // the tree finds it.
    let token = format!("T={}0123456789abcdefghijABCDEFGHIJ0123", ["gh", "p_"].concat());
    for bad in [
        DropIn::new("podrunner", "a", "podinit").line("Service", "A", "b"),
        DropIn::new("podrunner.service", "../a", "podinit").line("Service", "A", "b"),
        DropIn::new("podrunner.service", "a", "podinit"),
        DropIn::new("podrunner.service", "a", "podinit").line("Service", "Bad Key", "b"),
        DropIn::new("podrunner.service", "a", "podinit").line("Service", "A", "b\nc"),
        DropIn::new("podrunner.service", "a", "podinit").line("Service", "Environment", &token),
    ] {
        assert_eq!(bad.render().expect_err("a refusal").class, Class::Usage, "{bad:?}");
    }
}

/// The ask of GitHub #277: `DefaultDependencies=no`, after
/// `local-fs.target` and `nftables.service`, before and wanting
/// `network-pre.target`; no order after `firewalld.service`; no
/// `flush ruleset`.
#[test]
fn the_unit_of_nftables_has_no_cycle_and_is_its_golden_text() {
    let text = table().render().expect("a unit");
    golden("podinit-nftables.service", &text);
    assert_eq!(table().file_name(), "podinit-nftables.service");
    let head = common::section(&text, "Unit");
    for line in nftables::ORDER {
        assert!(head.iter().any(|l| l == line), "{line}: {text}");
    }
    for line in text.lines().filter(|l| !l.starts_with('#')) {
        assert!(!line.contains("firewalld"), "{line}");
        assert!(!line.contains("flush"), "{line}");
    }
    let mut bad = table();
    bad.family = "inet; flush ruleset".into();
    assert!(bad.render().is_err());
    let mut bad = table();
    bad.table = "a b".into();
    assert!(bad.render().is_err());
}

#[test]
fn rules_with_flush_ruleset_are_refused() {
    assert!(nftables::rules_ok("table inet podinit {}\ndelete table inet podinit\n# flush ruleset\n").is_ok());
    assert!(nftables::rules_ok("flush table inet podinit\n").is_ok());
    for bad in ["flush ruleset\n", "table inet a {}\n  flush   ruleset # all\n", "add table inet a; flush ruleset\n"] {
        assert_eq!(nftables::rules_ok(bad).expect_err("a refusal").class, Class::Usage, "{bad:?}");
    }
}

/// `systemd-analyze verify` accepts the mount, the swap and the unit of
/// nftables (with `/bin/sh` for `nft`, as verify checks that the program is
/// there), and a service with its drop-in.
#[test]
fn systemd_analyze_verify_accepts_each_unit() {
    let Some(analyze) = tool("systemd-analyze") else { return };
    let dir = tempfile::tempdir().expect("a directory");
    let mut nft = table();
    nft.nft = "/bin/sh".into();
    let mut service = podrunner();
    service.program = "/bin/sh".into();
    let drop = DropIn::new("podrunner.service", "50-podinit", "podinit").line("Unit", "After", "local-fs.target");
    std::fs::create_dir_all(dir.path().join("podrunner.service.d")).expect("a directory");
    let units = [
        (data().file_name().expect("a name"), data().render().expect("a unit")),
        (share().file_name().expect("a name"), share().render().expect("a unit")),
        (swap().file_name().expect("a name"), swap().render().expect("a unit")),
        (nft.file_name(), nft.render().expect("a unit")),
        (systemd::file_name(&service), systemd::render(&service).expect("a unit")),
        (drop.path().expect("a path"), drop.render().expect("a drop-in")),
    ];
    for (name, text) in &units {
        std::fs::write(dir.path().join(name), text).expect("a write");
    }
    for (name, _) in units.iter().filter(|(n, _)| !n.contains(".d/")) {
        let path = dir.path().join(name);
        let out = Command::new(analyze).args(["verify", "--man=no"]).arg(&path).output().expect("a run");
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && said.trim().is_empty(), "{name}: {said}");
    }
}

fn entry(spec: &str, file: &str) -> Entry {
    Entry {
        spec: spec.into(),
        file: file.into(),
        vfstype: "ext4".into(),
        options: vec!["noatime".into()],
        freq: 0,
        passno: 2,
    }
}

const HOST: &str = "# /etc/fstab of the host\nUUID=1 / ext4 defaults 0 1\nproc /proc proc defaults 0 0\n";

/// The block goes at the end, then is replaced where it is, then removed;
/// each line of the host stays as it was.
#[test]
fn the_block_of_fstab_is_added_replaced_and_removed() {
    let one = [entry("LABEL=pod data", "/srv/pod data")];
    let (text, found) = fstab::block(HOST, "podinit", Some(&one)).expect("a table");
    assert!(!found);
    golden("fstab", &text);
    let moved = format!("{text}tmpfs /tmp tmpfs defaults 0 0\n");
    let two = [entry("LABEL=a", "/srv/a"), entry("/dev/vdb", "none")];
    let (again, found) = fstab::block(&moved, "podinit", Some(&two)).expect("a table");
    assert!(found);
    assert_eq!(
        again,
        format!(
            "{HOST}# BEGIN podinit\nLABEL=a /srv/a ext4 noatime 0 2\n/dev/vdb none ext4 noatime 0 2\n# END podinit\ntmpfs \
             /tmp tmpfs defaults 0 0\n"
        )
    );
    let (gone, found) = fstab::block(&again, "podinit", None).expect("a table");
    assert!(found);
    assert_eq!(gone, format!("{HOST}tmpfs /tmp tmpfs defaults 0 0\n"));
    assert_eq!(fstab::block(&gone, "podinit", None).expect("a table"), (gone.clone(), false));
}

/// Markers that are not one whole block, and a mount point that the host
/// has, are refused, and the table does not change.
#[test]
fn a_broken_block_or_a_second_mount_point_is_refused() {
    let one = [entry("LABEL=a", "/srv/a")];
    for broken in [
        format!("{HOST}# BEGIN podinit\n"),
        format!("{HOST}# END podinit\n"),
        format!("{HOST}# END podinit\n# BEGIN podinit\n"),
        format!("{HOST}# BEGIN podinit\n# END podinit\n# BEGIN podinit\n# END podinit\n"),
    ] {
        assert_eq!(fstab::block(&broken, "podinit", Some(&one)).expect_err("a refusal").class, Class::Config);
    }
    let root = [entry("LABEL=a", "/")];
    assert_eq!(fstab::block(HOST, "podinit", Some(&root)).expect_err("a refusal").class, Class::Config);
    let twice = [entry("LABEL=a", "/srv/a"), entry("LABEL=b", "/srv/a")];
    assert_eq!(fstab::block(HOST, "podinit", Some(&twice)).expect_err("a refusal").class, Class::Config);
    let mut secret = entry("//nas/pods", "/srv/nas");
    secret.options = vec!["password=example".into()];
    assert_eq!(fstab::block(HOST, "podinit", Some(&[secret])).expect_err("a refusal").class, Class::Usage);
}
