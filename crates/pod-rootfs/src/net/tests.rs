use super::*;
use crate::testing::{Scratch, no_in_root};

/// The write does not reach the canary outside the root.
#[test]
fn mtab_replaces_an_escaping_symlink_and_the_canary_survives() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-mtab");
    let outside = Scratch::new("net-mtab-canary");
    let canary = outside.at("canary");
    std::fs::write(&canary, b"host\n").unwrap();
    std::os::unix::fs::symlink(&canary, d.at("etc/mtab")).unwrap();
    let fs = run_mtab(&d.root(), Path::new("/proc/self/mounts"), false).unwrap();
    assert_eq!(fs[0].action, Action::Rewrote);
    assert!(fs[0].detail.contains("REPLACED the link"), "{:?}", fs[0]);
    assert_eq!(std::fs::read(&canary).unwrap(), b"host\n");
    let got = std::fs::read_to_string(d.at("etc/mtab")).unwrap();
    assert!(got.contains(" / "), "{got}");
}

/// Where the entry mounts `/proc` (the namespace rung), a link of
/// `etc/mtab` into it stays, and is no degradation; without that setting
/// it is replaced, as before (PodUtils/podvm#569).
#[test]
fn mtab_keeps_a_link_into_proc_where_the_entry_mounts_proc() {
    if no_in_root() {
        return;
    }
    for target in ["/proc/self/mounts", "../proc/self/mounts"] {
        let d = Scratch::new("net-mtabproc");
        std::os::unix::fs::symlink(target, d.at("etc/mtab")).unwrap();
        let fs = run_mtab(&d.root(), Path::new("/proc/self/mounts"), true).unwrap();
        assert_eq!(fs[0].action, Action::Unchanged, "{:?}", fs[0]);
        assert!(!fs[0].degraded, "{:?}", fs[0]);
        assert_eq!(std::fs::read_link(d.at("etc/mtab")).unwrap(), Path::new(target));
        let fs = run_mtab(&d.root(), Path::new("/proc/self/mounts"), false).unwrap();
        assert_eq!(fs[0].action, Action::Rewrote, "{:?}", fs[0]);
    }
}

/// An image that ships a working file keeps it.
#[test]
fn mtab_leaves_a_regular_file_alone() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-mtabreg");
    std::fs::write(d.at("etc/mtab"), b"mine\n").unwrap();
    let fs = run_mtab(&d.root(), Path::new("/proc/self/mounts"), false).unwrap();
    assert_eq!(fs[0].action, Action::Unchanged);
    assert_eq!(std::fs::read(d.at("etc/mtab")).unwrap(), b"mine\n");
}

/// An IPv6 address of an added host holds colons: a split at the last
/// one loses the address.
#[test]
fn add_host_splits_on_the_first_colon() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-hosts");
    let settings = Settings {
        container_name: Some("c1".into()),
        add_hosts: vec!["six:2001:db8::1".into(), "four:10.0.0.1".into()],
        ..Settings::default()
    };
    run_hosts(&d.root(), &settings).unwrap();
    let got = std::fs::read_to_string(d.at("etc/hosts")).unwrap();
    assert!(got.contains("2001:db8::1\tsix\n"), "{got}");
    assert!(got.contains("10.0.0.1\tfour\n"), "{got}");
    assert!(got.contains("127.0.0.1\tlocalhost\tc1\n"), "{got}");
}

#[test]
fn a_malformed_add_host_is_refused_by_name() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-badhost");
    let settings = Settings { add_hosts: vec!["nocolon".into()], ..Settings::default() };
    let e = run_hosts(&d.root(), &settings).unwrap_err();
    assert!(format!("{e}").contains("nocolon"), "{e}");
    assert_eq!(e.class, pod_core::Class::Usage);
}

/// A line end or a space in an added host or in the container name writes
/// a line that the caller did not give. podvm's code wrote
/// `6.6.6.6 bank.example` from `evil\n6.6.6.6 bank.example:10.0.0.1`.
#[test]
fn a_line_end_in_an_added_host_or_a_name_is_refused() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-inject");
    let root = d.root();
    for settings in [
        Settings { add_hosts: vec!["evil\n6.6.6.6 bank.example:10.0.0.1".into()], ..Settings::default() },
        Settings { add_hosts: vec!["name:10.0.0.1\n6.6.6.6\tbank.example".into()], ..Settings::default() },
        Settings { add_hosts: vec!["two words:10.0.0.1".into()], ..Settings::default() },
        Settings { container_name: Some("c1\n6.6.6.6 bank.example".into()), ..Settings::default() },
    ] {
        let e = run_hosts(&root, &settings).unwrap_err();
        assert_eq!(e.class, pod_core::Class::Usage, "{e}");
        assert!(!d.at("etc/hosts").exists(), "the file was written for {settings:?}");
    }
}

/// `keep_existing_hosts` (PodUtils/podvm#692, ask 4): a regular file stays
/// with its bytes and its mode; no file, a symlink and a directory are
/// handled as without the setting; the checks of the names still apply.
#[test]
fn keep_existing_hosts_leaves_a_regular_file_alone() {
    if no_in_root() {
        return;
    }
    let keep = Settings { keep_existing_hosts: true, container_name: Some("c1".into()), ..Settings::default() };
    // A regular file: kept, also when it is empty.
    for before in [&b"127.0.0.1 localhost\n10.0.0.9 edited\n"[..], b""] {
        let d = Scratch::new("net-keep");
        std::fs::write(d.at("etc/hosts"), before).unwrap();
        std::fs::set_permissions(d.at("etc/hosts"), std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        let fs = run_hosts(&d.root(), &keep).unwrap();
        assert_eq!(fs[0].action, Action::Unchanged, "{:?}", fs[0]);
        assert!(!fs[0].degraded, "{:?}", fs[0]);
        assert_eq!(std::fs::read(d.at("etc/hosts")).unwrap(), before);
        let mode =
            std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(d.at("etc/hosts")).unwrap().permissions());
        assert_eq!(mode & 0o7777, 0o600);
        // Without the setting the file is written again.
        let fs = run_hosts(&d.root(), &Settings { keep_existing_hosts: false, ..keep.clone() }).unwrap();
        assert_eq!(fs[0].action, Action::Rewrote, "{:?}", fs[0]);
    }
    // No file: the file is written.
    let d = Scratch::new("net-keep-none");
    let fs = run_hosts(&d.root(), &keep).unwrap();
    assert_eq!(fs[0].action, Action::Created, "{:?}", fs[0]);
    assert!(std::fs::read_to_string(d.at("etc/hosts")).unwrap().contains("\tc1\n"));
    // A symlink, also to a regular file of the root: the link is replaced,
    // and its target outside the root does not change.
    let outside = Scratch::new("net-keep-canary");
    std::fs::write(outside.at("hosts"), b"host\n").unwrap();
    for target in [outside.at("hosts"), "hosts.real".into()] {
        let d = Scratch::new("net-keep-link");
        std::fs::write(d.at("etc/hosts.real"), b"inside\n").unwrap();
        std::os::unix::fs::symlink(&target, d.at("etc/hosts")).unwrap();
        let fs = run_hosts(&d.root(), &keep).unwrap();
        assert_eq!(fs[0].action, Action::Rewrote, "{target:?}: {:?}", fs[0]);
        assert!(!std::fs::symlink_metadata(d.at("etc/hosts")).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(d.at("etc/hosts.real")).unwrap(), b"inside\n");
    }
    assert_eq!(std::fs::read(outside.at("hosts")).unwrap(), b"host\n");
    // A bad name is refused also with the setting.
    let d = Scratch::new("net-keep-bad");
    std::fs::write(d.at("etc/hosts"), b"mine\n").unwrap();
    let bad = Settings { add_hosts: vec!["nocolon".into()], ..keep.clone() };
    assert_eq!(run_hosts(&d.root(), &bad).unwrap_err().class, pod_core::Class::Usage);
}

/// The resolver is written each time. An image whose resolver names the
/// libvirt gateway of a build host looks like a right one.
#[test]
fn the_resolver_is_overwritten_even_when_the_image_has_one() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-resolv");
    std::fs::write(d.at("etc/resolv.conf"), b"nameserver 192.168.122.1\n").unwrap();
    let host = Scratch::new("net-hostresolv");
    std::fs::write(host.at("resolv.conf"), b"nameserver 10.1.2.3\n").unwrap();
    let settings = Settings { host_resolv_conf: host.at("resolv.conf"), ..Settings::default() };
    let fs = run_resolver(&d.root(), &settings).unwrap();
    assert_eq!(fs[0].action, Action::Rewrote);
    assert_eq!(std::fs::read(d.at("etc/resolv.conf")).unwrap(), b"nameserver 10.1.2.3\n");
}

/// The longest mount point that holds the root gives the line of `/`, and
/// a mount under the root keeps its place under `/`.
#[test]
fn the_mount_table_holds_the_file_system_of_the_root() {
    let table = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /store xfs rw,noatime 0 0\ntmpfs /store/r/proc tmpfs rw 0 0\n\
                 tmpfs /elsewhere tmpfs rw 0 0\n";
    let got = topology(table, "/store/r");
    assert_eq!(got, "/dev/sdb1 / xfs rw,noatime 0 0\ntmpfs /proc tmpfs rw 0 0\n");
    assert_eq!(topology("", "/x"), "- / unknown rw 0 0\n");
}

/// The kernel writes a space of a mount point as `\040`. podvm's code
/// compared the escaped field with the path of the root, so a root under a
/// directory with a space got the line of `/`, the wrong file system.
#[test]
fn a_mount_point_with_a_space_holds_the_root() {
    let table =
        "/dev/sda1 / ext4 rw 0 0\n/dev/sdc1 /my\\040store xfs rw 0 0\nproc /my\\040store/r/my\\040proc proc rw 0 0\n";
    let got = topology(table, "/my store/r");
    assert_eq!(got, "/dev/sdc1 / xfs rw 0 0\nproc /my\\040proc proc rw 0 0\n");
}

fn added() -> Vec<String> {
    vec!["six:2001:db8::1".into(), "four:10.0.0.1".into()]
}

/// `keep_image_lines` keeps the lines of the image and adds the name and
/// the added hosts once; without it the crate regenerates the file.
#[test]
fn write_hosts_keeps_the_lines_of_the_image_or_regenerates_them() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-wh-keep");
    let image = "127.0.0.1\tlocalhost\n10.9.9.9\tfrom-image";
    std::fs::write(d.at("etc/hosts"), image).unwrap();
    let f = write_hosts(&d.root(), Some("c1"), &added(), true).unwrap();
    assert_eq!(f.action, Action::Rewrote, "{f:?}");
    let got = std::fs::read_to_string(d.at("etc/hosts")).unwrap();
    assert_eq!(got, "127.0.0.1\tlocalhost\n10.9.9.9\tfrom-image\n127.0.0.1\tc1\n2001:db8::1\tsix\n10.0.0.1\tfour\n");
    let again = write_hosts(&d.root(), Some("c1"), &added(), true).unwrap();
    assert_eq!(again.action, Action::Unchanged, "{again:?}");

    let f = write_hosts(&d.root(), Some("c1"), &added(), false).unwrap();
    assert_eq!(f.action, Action::Rewrote, "{f:?}");
    let got = std::fs::read_to_string(d.at("etc/hosts")).unwrap();
    assert!(!got.contains("from-image"), "{got}");
    assert!(got.starts_with("127.0.0.1\tlocalhost\tc1\n::1\t"), "{got}");
    assert!(got.contains("2001:db8::1\tsix\n"), "{got}");
}

/// With no file in the image, `keep_image_lines` generates the file.
#[test]
fn write_hosts_with_no_image_file_generates_it() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-wh-none");
    let f = write_hosts(&d.root(), Some("c1"), &[], true).unwrap();
    assert_eq!(f.action, Action::Created, "{f:?}");
    let got = std::fs::read_to_string(d.at("etc/hosts")).unwrap();
    assert_eq!(got, "127.0.0.1\tlocalhost\tc1\n::1\tlocalhost ip6-localhost ip6-loopback\n");
}

/// A name or an added host that is not one word is refused, and nothing is
/// written.
#[test]
fn write_hosts_and_write_hostname_refuse_a_name_that_is_not_one_word() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-wh-bad");
    let root = d.root();
    for name in ["a b", "a\nb", "a#b", ""] {
        let e = write_hosts(&root, Some(name), &[], false).unwrap_err();
        assert_eq!(e.class, pod_core::Class::Usage, "{e}");
        let e = write_hostname(&root, name).unwrap_err();
        assert_eq!(e.class, pod_core::Class::Usage, "{e}");
    }
    let e = write_hosts(&root, None, &["nocolon".into()], true).unwrap_err();
    assert_eq!(e.class, pod_core::Class::Usage, "{e}");
    assert!(!d.at("etc/hosts").exists());
    assert!(!d.at("etc/hostname").exists());
}

/// A symlink at `etc/hosts` or `etc/hostname` is replaced, and the write
/// does not reach its target.
#[test]
fn write_hosts_and_write_hostname_replace_a_symlink() {
    if no_in_root() {
        return;
    }
    let d = Scratch::new("net-wh-link");
    let outside = Scratch::new("net-wh-canary");
    let canary = outside.at("canary");
    std::fs::write(&canary, b"host\n").unwrap();
    std::os::unix::fs::symlink(&canary, d.at("etc/hosts")).unwrap();
    std::os::unix::fs::symlink(&canary, d.at("etc/hostname")).unwrap();
    let f = write_hosts(&d.root(), Some("c1"), &[], true).unwrap();
    assert_eq!(f.action, Action::Rewrote, "{f:?}");
    let f = write_hostname(&d.root(), "c1").unwrap();
    assert_eq!(f.action, Action::Rewrote, "{f:?}");
    assert_eq!(std::fs::read(&canary).unwrap(), b"host\n");
    assert!(!std::fs::symlink_metadata(d.at("etc/hosts")).unwrap().file_type().is_symlink());
    assert_eq!(std::fs::read(d.at("etc/hostname")).unwrap(), b"c1\n");
    assert!(std::fs::read_to_string(d.at("etc/hosts")).unwrap().contains("localhost\tc1"));
}
