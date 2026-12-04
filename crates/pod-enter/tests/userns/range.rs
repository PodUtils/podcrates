//! The ids of the plan with no nested user namespace (PodUtils/podvm#754,
//! ask 2): where the user namespace of the caller maps a range of ids, the
//! child changes to the ids of `Plan::userns_ids` before the exec. As
//! root, the test starts again as uid 0 of a user namespace that maps 0 to
//! 65535 (`nobody::again_as_root_of_a_range`). The payload of 1001 then
//! has the map of the caller, not `1001 0 1`, holds no capability, and
//! cannot write a file of uid 0 of that namespace: in a nested namespace
//! of one id it would be that uid. A namespace of one id keeps the nested
//! namespace (`userns/nested.rs`). As another user the test prints
//! nothing: only root makes such a namespace.

use super::*;

/// The file of uid 0 of the namespace of the range, mode 0644.
const OF_ROOT: &str = "of-the-root-of-the-range";

#[test]
fn the_userns_ids_of_a_range_need_no_nested_namespace() {
    in_a_range("range::the_userns_ids_of_a_range_need_no_nested_namespace");
}

/// As root: the image with a file of uid 0 of the range, then the test
/// again as uid 0 of the range.
fn in_a_range(test: &str) {
    if std::env::var_os(IMAGE).is_some() {
        return body(Path::new(&std::env::var_os(IMAGE).unwrap()));
    }
    if !nobody::is_root() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let root = image(&bb, "range");
    let start = nobody::RANGE_START;
    fs::write(root.join(OF_ROOT), "x").unwrap();
    std::os::unix::fs::chown(root.join(OF_ROOT), Some(start), Some(start)).unwrap();
    fs::set_permissions(root.join(OF_ROOT), fs::Permissions::from_mode(0o644)).unwrap();
    let args = [test, "--exact", "--nocapture", "--test-threads=1"];
    let code = nobody::again_as_root_of_a_range(&args, &[(IMAGE, root.to_str().unwrap())]);
    let _ = fs::remove_dir_all(&root);
    match code {
        Ok(code) => assert_eq!(code, 0, "the test as uid 0 of a range failed"),
        Err(why) => skip_line(&why),
    }
}

fn body(root: &Path) {
    let count = nobody::RANGE_COUNT;
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let script = format!(
        "test \"$(id -u)\" = 1001 || exit 3; test \"$(id -g)\" = 1002 || exit 4; \
         read a b c < /proc/self/uid_map; test \"$a $c\" = \"0 {count}\" || exit 5; \
         grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status || exit 6; \
         echo y >> /{OF_ROOT} 2>/dev/null && exit 7; exit 0"
    );
    let mut p = plan(&script, None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &p, &mut err);
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the namespace rung: {err}");
    assert!(!err.contains("entered chroot instead"), "{err}");
    // The chroot rung: the same ids. The image has no proc there.
    let mut p =
        plan(&format!("test \"$(id -u)\" = 1001 || exit 3; echo y >> /{OF_ROOT} 2>/dev/null && exit 7; exit 0"), None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let code = pod_enter::spawn(&dir, &p, &mut err).and_then(|c| c.wait());
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the chroot rung: {err}");
    assert_eq!(fs::read_to_string(root.join(OF_ROOT)).unwrap(), "x", "the payload wrote a file of root");
}
