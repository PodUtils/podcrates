//! A payload of uid 0 where `pivot_root` gives `EPERM` (T-3864,
//! PodUtils/podvm#809, ask 2). The default seccomp profile of Docker gives
//! that `EPERM`; here a seccomp filter on the thread of the entry gives it.
//! With the range of the plan, the root mount moves onto `/`: the payload
//! is uid 0 inside and the first id of the range on the host, it cannot
//! unmount its root, and the kernel does not see it in a `chroot(2)` (it
//! makes a user namespace). Where the move is refused too, or with no
//! range, the entry refuses with the line of T-1637, and with no range the
//! line names seccomp. The old tree of the host stays under the moved root:
//! its sysfs and proc have covers (`ns_cover`), so the payload in a network
//! or a PID namespace of its own cannot mount a new sysfs or proc.

use std::os::unix::fs::MetadataExt;

use pod_enter::VolumeBind;
use pod_hostprobe::subid::Range;

use super::root_range::{OF_HOST_ROOT, with_image};
use super::*;

/// The entry of `plan` on `root` in a thread with a filter that gives
/// `EPERM` to `pivot_root`, and to a mount with `MS_MOVE` where `moves` is
/// false. `None` where the kernel takes no filter.
fn denied(root: &Path, plan: &Plan, moves: bool) -> Option<(Result<i32, String>, String)> {
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut rules = vec![pod_confine::Deny::call("pivot_root", sys::SYS_PIVOT_ROOT, sys::EPERM.0 as u16)];
    if !moves {
        let call = pod_confine::Deny::call("mount", sys::SYS_MOUNT, sys::EPERM.0 as u16);
        rules.push(call.when_equal(3, u32::MAX, sys::MS_MOVE as u32));
    }
    std::thread::scope(|s| {
        s.spawn(|| {
            sys::set_no_new_privs().unwrap();
            match sys::seccomp_set_filter(&pod_confine::deny::program(&rules).unwrap(), 0) {
                Err(sys::ENOSYS) if pod_testkit::host::emulated() => {
                    skip_line("qemu-user gives ENOSYS to seccomp(2): no filter refuses pivot_root");
                    return None;
                }
                r => r.map(drop).unwrap(),
            }
            let mut err = Vec::new();
            let code = run_namespace(&dir, plan, &mut err).map_err(|e| e.to_string());
            Some((code, String::from_utf8_lossy(&err).into_owned()))
        })
        .join()
        .unwrap()
    })
}

#[test]
fn pivot_move_a_payload_in_a_range_runs_where_pivot_root_gives_eperm() {
    with_image("pivot_move", |root, range| {
        // A read-only mount passes the check of the read-only lock of the
        // kernel on each host. No /proc in the image: a fresh proc of the rung with no masks is
        // fully visible after a pivot too, so only the host's proc counts.
        fs::remove_dir(root.join("proc")).unwrap();
        for applet in ["umount", "unshare", "true", "mount", "mkdir"] {
            let _ = std::os::unix::fs::symlink("busybox", root.join("bin").join(applet));
        }
        let vols = root.with_extension("vol");
        let _ = fs::remove_dir_all(&vols);
        fs::create_dir_all(&vols).unwrap();
        std::os::unix::fs::chown(&vols, Some(range.start), Some(range.start)).unwrap();
        let script = format!(
            "test \"$(id -u)\" = 0 || exit 31; touch /vol/made || exit 32; test -e /{OF_HOST_ROOT} || exit 33; \
             umount -l / && exit 34; unshare -U true || exit 35; mkdir -p /tmp/m || exit 36; \
             unshare -n true || exit 37; unshare -n mount -o ro -t sysfs sysfs /tmp/m && exit 38; \
             unshare -p -f true || exit 39; unshare -p -f mount -o ro -t proc proc /tmp/m && exit 40; exit 0"
        );
        let mut plan = plan(&script, None);
        plan.userns_range = Some(range);
        plan.volumes = vec![VolumeBind {
            host: vols.to_str().unwrap().to_string(),
            guest: "/vol".to_string(),
            read_only: false,
            host_base: None,
            overlay: None,
        }];
        let Some((code, err)) = denied(root, &plan, true) else { return };
        assert_eq!(code, Ok(0), "{err}");
        assert!(!err.contains("chroot"), "no fallback: {err}");
        let made = fs::metadata(vols.join("made")).map(|m| (m.uid(), m.gid()));
        assert_eq!(made.unwrap(), (range.start, range.start), "the payload is the first id of the range: {err}");
        let _ = fs::remove_dir_all(&vols);
    });
}

#[test]
fn pivot_move_a_refused_move_keeps_the_refusal_of_the_range() {
    with_image("pivot_move_refused", |root, range| {
        let mut plan = plan("exit 0", None);
        plan.userns_range = Some(range);
        let Some((code, err)) = denied(root, &plan, false) else { return };
        let e = code.expect_err("the move is refused");
        let step = "moving the root mount onto / (pivot_root gave EPERM) (EPERM (1))";
        assert!(e.contains("needs the namespace rung") && e.contains(step), "the move names its own step: {e}");
        assert!(!err.contains("chroot"), "no line of a fallback: {err}");
    });
}

#[test]
fn pivot_move_no_range_refuses_uid_0_and_names_seccomp() {
    with_image("pivot_move_none", |root, _: Range| {
        let Some((code, _)) = denied(root, &plan("exit 0", None), true) else { return };
        let e = code.expect_err("a payload of uid 0 with no range");
        let old = "a payload of uid 0 needs the pivot and the lock of the namespace rung, and the namespace rung \
                   refused at pivot_root into the root (EPERM (1)); it does not run on the chroot rung";
        assert!(e.contains(old) && e.contains("seccomp"), "{e}");
    });
}
