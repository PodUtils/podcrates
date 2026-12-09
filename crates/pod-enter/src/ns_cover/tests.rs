use super::*;

const HOST: &str = "\
1 0 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
22 1 0:21 / /sys rw,nosuid,nodev,noexec,relatime shared:7 - sysfs sysfs rw
23 1 0:22 / /proc rw,nosuid,nodev,noexec,relatime shared:13 - proc proc rw
24 22 0:6 / /sys/kernel/security rw,nosuid shared:8 - securityfs securityfs rw
25 23 0:40 / /proc/sys/fs/binfmt_misc rw,relatime shared:29 - autofs systemd-1 rw
30 1 0:50 / /srv/my\\040tree rw - ext4 /dev/sdb1 rw
";

fn of(table: &str, root: &str) -> Option<Vec<String>> {
    paths(table, root.as_bytes()).map(|v| v.into_iter().map(|p| String::from_utf8(p).unwrap()).collect())
}

/// Each whole sysfs and proc of the host gets a cover on a directory of
/// its own filesystem; the other types get none.
#[test]
fn each_sysfs_and_proc_of_the_host_gets_a_cover() {
    assert_eq!(of(HOST, "/srv/img").unwrap(), ["/sys/kernel", "/proc/sys"]);
    assert_eq!(of(HOST, "/srv/img/").unwrap(), ["/sys/kernel", "/proc/sys"]);
    let more = format!("{HOST}40 1 0:60 / /run/other\\040proc rw - proc proc rw\n");
    assert_eq!(of(&more, "/srv/img").unwrap(), ["/sys/kernel", "/proc/sys", "/run/other proc/sys"]);
    // The kernel does not count a mount of a part of a superblock.
    let part = format!("{HOST}41 1 0:22 /sys /mnt/p rw - proc proc rw\n");
    assert_eq!(of(&part, "/srv/img").unwrap().len(), 2);
}

/// A mount that no path reaches, or one under the root path, cannot be
/// covered: the root does not move.
#[test]
fn a_hidden_mount_or_one_in_the_root_stops_the_move() {
    let over = format!("{HOST}42 22 0:70 / /sys rw - tmpfs tmpfs rw\n");
    assert_eq!(of(&over, "/srv/img"), None, "a mount on the sysfs hides it");
    let above = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\
                 2 1 0:21 / /a/sys rw - sysfs sysfs rw\n\
                 3 1 0:9 / /a rw - tmpfs tmpfs rw\n";
    assert_eq!(of(above, "/srv/img"), None, "a later mount above the point hides it");
    let parent = "1 0 8:1 / / rw - ext4 /dev/sda1 rw\n\
                  3 1 0:9 / /a rw - tmpfs tmpfs rw\n\
                  2 3 0:21 / /a/sys rw - sysfs sysfs rw\n";
    assert_eq!(of(parent, "/srv/img").unwrap(), ["/a/sys/kernel"]);
    let inside = format!("{HOST}43 30 0:22 / /srv/my\\040tree/proc rw - proc proc rw\n");
    assert_eq!(of(&inside, "/srv/my tree"), None, "a proc under the root path");
    assert_eq!(of(HOST, "/srv/my tree").unwrap().len(), 2, "the root path is not a sysfs or a proc");
    assert_eq!(of("1 0 8:1 / /\n", "/srv/img"), None, "a line that does not read");
    assert!(!at_or_above(b"/sy", b"/sys") && at_or_above(b"/sys", b"/sys/kernel"));
}
