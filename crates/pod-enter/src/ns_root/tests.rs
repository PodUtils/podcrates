use super::*;
use crate::ns_setup_step;

/// The bind, the pivot and the detach are setup steps of the rung, each
/// with its name; the read-only root and its `/dev` are not: they stop
/// the payload with a refusal that names the read-only root.
#[test]
fn the_steps_of_the_root_have_names_and_kinds() {
    assert_eq!(ns_setup_step(NS_ROOT_BIND_STEP), Some("binding the root onto itself"));
    assert_eq!(ns_setup_step(NS_PIVOT_STEP), Some("pivot_root into the root"));
    assert_eq!(ns_setup_step(NS_OLD_ROOT_STEP), Some("detaching the old root"));
    assert_eq!(ns_setup_step(NS_MOVE_STEP), Some("moving the root mount onto / (pivot_root gave EPERM)"));
    assert_eq!(ns_setup_step(NS_MOVE_CHROOT_STEP), Some("chroot into the moved root mount"));
    let cover = ns_setup_step(crate::ns_cover::NS_COVER_STEP).unwrap();
    assert!(cover.starts_with("covering a sysfs or a proc of the host"), "{cover}");
    for b in [NS_READ_ONLY_STEP, NS_DEV_KEEP_STEP, NS_TMP_POINT_STEP, crate::ns_mask::NS_PROC_MASK_STEP] {
        assert_eq!(ns_setup_step(b), None, "the byte {b}");
    }
    let e = failure(NS_READ_ONLY_STEP, sys::EPERM, 0).unwrap().to_string();
    assert!(e.contains("the read-only root of the plan: remounting the root read-only failed with EPERM (1)"), "{e}");
    assert!(e.ends_with("the payload did not run"), "{e}");
    let e = failure(NS_READ_ONLY_STEP, sys::EROFS, 1).unwrap().to_string();
    assert!(e.contains("the root does not read as read-only after its read-only remount"), "{e}");
    let e = failure(NS_DEV_KEEP_STEP, sys::ELOOP, 1).unwrap().to_string();
    assert!(e.contains("opening /dev of the root with no link followed failed with ELOOP"), "{e}");
    let e = failure(NS_TMP_POINT_STEP, sys::ELOOP, 0).unwrap().to_string();
    assert!(e.contains("the /tmp of the image is not a directory, and the entry does not fall back"), "{e}");
    let e = failure(crate::ns_mask::NS_PROC_MASK_STEP, sys::EPERM, 3).unwrap().to_string();
    assert!(e.contains("the mask of /proc/sys for a payload of uid 0 of the host failed with EPERM"), "{e}");
    assert!(failure(NS_PIVOT_STEP, sys::EINVAL, 0).is_none());
    let mut all = vec![NS_ROOT_BIND_STEP, NS_PIVOT_STEP, NS_OLD_ROOT_STEP, NS_READ_ONLY_STEP, NS_DEV_KEEP_STEP];
    all.extend([NS_TMP_POINT_STEP, crate::ns_mask::NS_PROC_MASK_STEP]);
    all.extend([NS_MOVE_STEP, NS_MOVE_CHROOT_STEP, crate::ns_cover::NS_COVER_STEP]);
    all.extend([crate::NS_LOCK_USER_STEP, crate::NS_NESTED_NS_STEP, crate::ns_join::NS_JOIN_OWNER_STEP]);
    let mut d = all.clone();
    d.sort_unstable();
    d.dedup();
    assert_eq!(d.len(), all.len(), "each step has a byte of its own");
    assert!(all.iter().all(|b| *b > crate::NS_TMPFS_LIMIT_STEP));
}

/// The tmpfs of `/dev` only for a read-only root, whatever the tree holds
/// at `/dev`: the child opens it with no link followed (T-1639).
#[test]
fn dev_is_a_tmpfs_only_for_a_read_only_root() {
    let tree = std::env::temp_dir().join(format!("pod-enter-ns-root-{}", std::process::id()));
    std::fs::create_dir_all(tree.join("dev")).unwrap();
    let root = RootDir::open(tree.to_str().unwrap()).unwrap();
    let mut plan = crate::ns_user::tests::plan(None);
    assert!(RootMount::of(&plan, &root).unwrap().dev.is_none());
    plan.read_only_root = true;
    let m = RootMount::of(&plan, &root).unwrap();
    assert!(m.read_only && m.dev.is_some());
    std::fs::remove_dir(tree.join("dev")).unwrap();
    std::os::unix::fs::symlink("/dev", tree.join("dev")).unwrap();
    assert!(RootMount::of(&plan, &root).unwrap().dev.is_some(), "the child refuses the link");
    let _ = std::fs::remove_dir_all(&tree);
}

/// The root mount moves onto `/` only for the range of the plan with no
/// host uid 0 and no host gid 0 in it (T-3864): not for one id, not for a
/// range from 0 of either map, and not with no user namespace.
#[test]
fn the_root_moves_only_for_a_range_with_no_host_root() {
    use pod_hostprobe::userns::Maps;
    let initial = "0 0 4294967295\n";
    let both = |uid: &str, gid: &str| moves_with(&Maps::of_lines(uid.into(), gid.into()), initial, initial);
    assert!(both("0 100000 65536\n", "0 100000 65536\n"));
    assert!(!both("0 100000 65536\n", "0 0 65536\n"), "a range of gids from the host gid 0");
    assert!(!both("0 0 65536\n", "0 100000 65536\n"), "a range of uids from the host uid 0");
    assert!(!both("0 4294967295 2\n", "0 100000 65536\n"), "a range past the last id");
    let ranged = |ranged: bool| {
        let mut m = crate::ns_user::tests::own_mount(Maps::of_lines(b"0 1 1\n".to_vec(), b"0 1 1\n".to_vec()));
        m.ranged = ranged;
        m
    };
    assert!(!moves_root(&ranged(false)), "one id of the caller is not a range of the plan");
    let mut m = ranged(true);
    m.user = None;
    assert!(!moves_root(&m));
}

/// The range is checked through the map of the caller: an id of the
/// caller's namespace that its map gives as id 0 of the parent is host
/// root, also where the range does not start at 0.
#[test]
fn the_range_maps_through_the_map_of_the_caller() {
    let initial = "0 0 4294967295\n";
    assert!(holds_no_root("0 100000 65536\n", initial));
    assert!(!holds_no_root("0 0 1\n1 100000 65536\n", initial), "a second line from 0");
    // A rootless runner: uid 0 of its namespace is uid 1000 of the host.
    let rootless = "0 1000 1\n1 100000 65536\n";
    assert!(holds_no_root("0 1 65536\n", rootless), "id 0 of the caller is not in the range");
    assert!(holds_no_root("0 0 1\n", rootless), "id 0 of the caller is the host uid 1000");
    // A namespace that maps its id 5000 to the host uid 0.
    let remapped = "0 100000 5000\n5000 0 1\n";
    assert!(!holds_no_root("0 4000 2000\n", remapped), "the range holds 5000: the host uid 0");
    assert!(holds_no_root("0 0 5000\n", remapped), "0 to 4999 are host ids from 100000");
    assert!(!holds_no_root("0 4294967295 2\n", initial), "past the last id");
    assert!(!holds_no_root("0 100000\n", initial), "a line that does not read");
    assert!(!holds_no_root("0 100000 65536\n", "garbage"), "a caller map that does not read");
}

/// The refusal of a payload of uid 0 names seccomp only for the `EPERM`
/// of `pivot_root`.
#[test]
fn the_seccomp_hint_follows_the_eperm_of_the_pivot() {
    let hint = seccomp_hint("the namespace rung refused at pivot_root into the root (EPERM (1))");
    assert!(hint.contains("seccomp") && hint.contains("Docker") && hint.starts_with(". "), "{hint}");
    assert_eq!(seccomp_hint("the namespace rung refused at pivot_root into the root (EINVAL (22))"), "");
    assert_eq!(seccomp_hint("the namespace rung refused at unshare(CLONE_NEWNS) (EPERM (1))"), "");
}
