//! The subordinate range of the caller in the user namespace of the rung
//! (PodUtils/podvm#754, ask 1). Where the caller has a line in
//! `/etc/subuid` and `/etc/subgid` and the host has `newuidmap` and
//! `newgidmap`, the map of the payload, as this process reads it, is
//! `0 UID 1` and `1 START COUNT`. Else it is one line, and the entry says
//! why in one line.

use pod_hostprobe::subid;

use super::*;

#[test]
fn the_rung_maps_the_subid_range_of_the_caller() {
    as_nobody("subid::the_rung_maps_the_subid_range_of_the_caller", "subid", the_range);
}

/// The range that the entry can map for this caller, or `None`.
pub fn range_of_this_caller() -> Option<(subid::Range, subid::Range)> {
    let uid = ids_of_this_process().0;
    let passwd = fs::read_to_string("/etc/passwd").unwrap_or_default();
    let name = subid::user_name(&passwd, uid);
    let uids = subid::read(subid::SUBUID, name.as_deref(), uid).ok()?;
    let gids = subid::read(subid::SUBGID, name.as_deref(), uid).ok()?;
    subid::tool(subid::NEWUIDMAP, None)?;
    subid::tool(subid::NEWGIDMAP, None)?;
    Some((uids, gids))
}

/// The effective uid and gid of this process.
fn ids_of_this_process() -> (u32, u32) {
    let id = |nr| unsafe { sys::syscall6(nr, 0, 0, 0, 0, 0, 0) } as u32;
    (id(sys::SYS_GETEUID), id(sys::SYS_GETEGID))
}

fn the_range(root: &Path) {
    if !no_capabilities() {
        return;
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut err = Vec::new();
    let run = spawn_namespace(&dir, &plan("exec sleep 60", None), &mut err).unwrap();
    pid::wait_for(&run, "sleep");
    let uid_map = fs::read_to_string(format!("/proc/{}/uid_map", run.pid)).unwrap();
    let gid_map = fs::read_to_string(format!("/proc/{}/gid_map", run.pid)).unwrap();
    let _ = sys::kill(run.pid, 9);
    let _ = run.wait();
    let err = String::from_utf8_lossy(&err);
    let words = |map: &str| map.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>();
    let (uid, gid) = ids_of_this_process();
    match range_of_this_caller() {
        Some((uids, gids)) => {
            assert_eq!(words(&uid_map), [format!("0 {uid} 1"), format!("1 {} {}", uids.start, uids.count)], "{err}");
            assert_eq!(words(&gid_map), [format!("0 {gid} 1"), format!("1 {} {}", gids.start, gids.count)], "{err}");
            assert!(!err.contains("maps one id"), "{err}");
        }
        None => {
            assert_eq!(words(&uid_map), [format!("0 {uid} 1")], "{err}");
            let line = err.lines().find(|l| l.contains("the user namespace maps one id: ")).unwrap_or_default();
            let named = ["/etc/subuid", "/etc/subgid", "newuidmap", "newgidmap"].iter().any(|w| line.contains(w));
            assert!(named, "no line of the cause: {err}");
        }
    }
}
