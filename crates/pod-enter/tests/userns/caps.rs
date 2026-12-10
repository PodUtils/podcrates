//! The capability sets of the payload (`Plan::caps`, PodUtils/podvm#751):
//! with an empty set, the payload holds no capability in each of its five
//! sets, as root and as uid 0 of the user namespace of a caller with no
//! capabilities; with `CAP_CHOWN` alone, it holds that one. As root, the
//! chroot rung shows that `chown` works with `CAP_CHOWN` alone and that
//! `mknod` of a device then fails with `EPERM`.

use super::*;

/// A script that exits 3 unless each set of the payload is `mask` (16
/// hexadecimal digits).
fn each_set_is(mask: &str) -> String {
    format!(
        "for k in CapInh CapPrm CapEff CapBnd CapAmb; do want={mask}; test $k = CapInh && want=0000000000000000; \
         test $k = CapAmb && want=0000000000000000; \
         grep -q \"^$k:[[:space:]]*$want\\$\" /proc/self/status || {{ grep ^Cap /proc/self/status >&2; exit 3; }}; done"
    )
}

#[test]
fn the_payload_gets_the_caps_of_the_plan() {
    pid::as_root_then_nobody("caps::the_payload_gets_the_caps_of_the_plan", "caps", of_the_plan);
}

fn of_the_plan(root: &Path) {
    if !nobody::is_root() && !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let chown = pod_enter::caps::number("CHOWN").unwrap();
    for (set, mask) in [(CapSet::EMPTY, "0000000000000000"), (CapSet::EMPTY.with(chown), "0000000000000001")] {
        let mut p = plan(&each_set_is(mask), None);
        p.caps = Some(set);
        let mut err = Vec::new();
        let code = run_namespace(&dir, &p, &mut err);
        let err = String::from_utf8_lossy(&err);
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the set {set:?} on the namespace rung: {err}");
        assert!(!err.contains("entered chroot instead"), "{err}");
    }
    if nobody::is_root() {
        let script = "touch /tmp/caps-f || exit 5; busybox chown 1234:1234 /tmp/caps-f || exit 3; \
                      busybox mknod /tmp/caps-n c 4 1 2>&1 | grep -q 'not permitted' || exit 4";
        for (set, want) in [(CapSet::EMPTY.with(chown), 0), (CapSet::EMPTY, 3)] {
            let _ = fs::remove_file(root.join("tmp/caps-f"));
            let mut p = plan(script, None);
            p.caps = Some(set);
            let mut err = Vec::new();
            let code = pod_enter::spawn(&dir, &p, &mut err).and_then(|c| c.wait());
            let err = String::from_utf8_lossy(&err);
            assert_eq!(code.map_err(|e| e.to_string()), Ok(want), "the set {set:?} on the chroot rung: {err}");
            assert!(!root.join("tmp/caps-n").exists(), "mknod made a device with no CAP_MKNOD");
        }
    }
}

/// The caller holds no capability and gets a user namespace for the rung;
/// else a skip line.
pub(super) fn no_capabilities() -> bool {
    assert_eq!(nobody::effective_caps(), Some(0), "the caller must hold no capability");
    if let Err(why) = pod_testkit::host::userns() {
        skip_line(&format!("the kernel gives this caller no user namespace for the rung: {why}"));
        return false;
    }
    true
}
