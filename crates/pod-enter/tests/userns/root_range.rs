//! The mapped range of a caller that is uid 0 (PodUtils/podcrates#318).
//! With `Plan::userns_range` the payload of a root caller is in a user
//! namespace that maps `0 START COUNT`: its `uid_map` is that line, a file
//! that the root of the caller owns shows as owned by 65534, a file that it
//! makes on a bind mount belongs to `START` (and to `START + 5` after a
//! `chown 5`) on the host, and `kill(2)` of a process of the caller gives
//! `EPERM`. With no range the payload keeps the ids of the caller. A join of such
//! a run, which does not map the root of the caller, runs as uid 0 of the run
//! (`START` on the host), or as the ids of its plan in a lock with no uid 0; a
//! join of a run that maps the caller keeps the ids of the caller
//! (PodUtils/podvm#826). As another user the tests print nothing: only uid 0
//! gives a range to a namespace.

use std::os::unix::fs::MetadataExt;

use pod_enter::VolumeBind;
use pod_hostprobe::subid::Range;

use super::*;

/// The file of the root of the caller in the image.
pub(super) const OF_HOST_ROOT: &str = "of-the-host-root";

#[test]
fn root_range_maps_the_range_from_0_and_hides_the_root_of_the_caller() {
    with_image("root_range_maps", |root, range| {
        let dir = RootDir::open(root.to_str().unwrap()).unwrap();
        let host = std::process::id();
        let vols = root.with_extension("vol");
        let _ = fs::remove_dir_all(&vols);
        fs::create_dir_all(&vols).unwrap();
        std::os::unix::fs::chown(&vols, Some(range.start), Some(range.start)).unwrap();
        let script = format!(
            "test \"$(id -u)\" = 0 || exit 31; test \"$(id -g)\" = 0 || exit 32; \
             ls -ln /{OF_HOST_ROOT} | tr -s ' ' | grep -q ' 65534 65534 ' || exit 33; \
             kill -0 {host} 2>&1 | grep -q 'not permitted' || exit 34; \
             touch /vol/made || exit 35; touch /vol/five || exit 36; chown 5:5 /vol/five || exit 37; \
             exit 0"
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
        let mut err = Vec::new();
        let code = run_namespace(&dir, &plan, &mut err);
        let err = String::from_utf8_lossy(&err);
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "{err}");
        let owner = |name: &str| fs::metadata(vols.join(name)).map(|m| (m.uid(), m.gid()));
        assert_eq!(owner("made").unwrap(), (range.start, range.start), "{err}");
        assert_eq!(owner("five").unwrap(), (range.start + 5, range.start + 5), "{err}");
        let _ = fs::remove_dir_all(&vols);
    });
}

#[test]
fn root_range_is_the_map_of_the_payload_as_its_parent_reads_it() {
    with_image("root_range_map", |root, range| {
        let dir = RootDir::open(root.to_str().unwrap()).unwrap();
        let mut plan = plan("exec sleep 60", None);
        plan.userns_range = Some(range);
        let mut err = Vec::new();
        let run = spawn_namespace(&dir, &plan, &mut err).unwrap();
        pid::wait_for(&run, "sleep");
        let words = |name: &str| {
            let map = fs::read_to_string(format!("/proc/{}/{name}", run.pid)).unwrap();
            map.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>()
        };
        let (uid_map, gid_map) = (words("uid_map"), words("gid_map"));
        let setgroups = fs::read_to_string(format!("/proc/{}/setgroups", run.pid)).unwrap();
        let _ = sys::kill(run.pid, 9);
        let _ = run.wait();
        let line = format!("0 {} {}", range.start, range.count);
        let err = String::from_utf8_lossy(&err);
        assert_eq!((uid_map, gid_map), (vec![line.clone()], vec![line]), "{err}");
        assert_eq!(setgroups.trim(), "allow", "{err}");
    });
}

#[test]
fn root_range_a_payload_of_other_ids_changes_to_them_with_no_capability() {
    with_image("root_range_ids", |root, range| {
        let dir = RootDir::open(root.to_str().unwrap()).unwrap();
        let script = "test \"$(id -u)\" = 1001 || exit 41; test \"$(id -g)\" = 1002 || exit 42; \
                      grep -q '^CapEff:.0*$' /proc/self/status || exit 43; exit 0";
        let mut plan = plan(script, None);
        plan.userns_range = Some(range);
        plan.userns_ids = Some((1001, 1002));
        let mut err = Vec::new();
        let code = run_namespace(&dir, &plan, &mut err);
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "{}", String::from_utf8_lossy(&err));
    });
}

#[test]
fn root_range_none_keeps_the_map_of_the_caller() {
    with_image("root_range_none", |root, _| {
        let dir = RootDir::open(root.to_str().unwrap()).unwrap();
        // The nested lock of the payload of uid 0 maps the identity of each
        // line of the map of the caller.
        let mine = fs::read_to_string("/proc/self/uid_map").unwrap();
        let ident: String = mine
            .lines()
            .map(|l| {
                let f: Vec<&str> = l.split_whitespace().collect();
                format!("{} {} {}\n", f[0], f[0], f[2])
            })
            .collect();
        fs::write(root.join("expected"), ident).unwrap();
        let same = "test \"$(echo $(cat /proc/self/uid_map))\" = \"$(echo $(cat /expected))\"";
        let mut err = Vec::new();
        let code = run_namespace(&dir, &plan(same, None), &mut err);
        assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "{}", String::from_utf8_lossy(&err));
    });
}

/// A range that the map of the caller does not hold stops the payload at
/// the map, and the rung does not fall back to chroot.
#[test]
fn root_range_outside_the_map_of_the_caller_is_refused() {
    with_image("root_range_outside", |root, _| {
        let dir = RootDir::open(root.to_str().unwrap()).unwrap();
        let map = fs::read_to_string("/proc/self/uid_map").unwrap();
        // The last id that a caller of the map can name, plus one.
        let top = map
            .lines()
            .filter_map(|l| {
                let f: Vec<u64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
                (f.len() == 3).then(|| f[0] + f[2])
            })
            .max()
            .unwrap();
        // The initial map holds each id: no range is outside it (its top is
        // u32::MAX, which no range of a plan passes).
        let Ok(start) = u32::try_from(top) else { return };
        if start == u32::MAX {
            return;
        }
        let mut plan = plan("exit 0", None);
        plan.userns_range = Some(Range { start, count: 10 });
        let mut err = Vec::new();
        let e = run_namespace(&dir, &plan, &mut err).expect_err("the map is refused").to_string();
        assert!(e.contains("needs the namespace rung") && e.contains("uid_map"), "{e}");
    });
}

#[test]
fn root_range_a_join_runs_as_uid_0_of_the_run() {
    with_image("root_range_join", |root, range| {
        let script = "test \"$(id -u)\" = 0 || exit 51; test \"$(id -g)\" = 0 || exit 52; \
                      grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status && exit 53; \
                      touch /vol/joined || exit 54; exit 0";
        let (code, err, owner) = join_a_range_run(root, Some(range), None, script);
        assert_eq!(code, Ok(0), "the join as uid 0 of the run: {err}");
        assert_eq!(owner, Some((range.start, range.start)), "the kernel maps uid 0 of the run to START: {err}");
    });
}

#[test]
fn root_range_a_join_with_ids_takes_them_in_a_lock_with_no_uid_0() {
    with_image("root_range_join_ids", |root, range| {
        let Some(elf) = super::range::probe_elf() else { return skip_line("no setuid probe for this architecture") };
        let probe = root.join("bin/probe");
        fs::write(&probe, elf).unwrap();
        std::os::unix::fs::chown(&probe, Some(range.start), Some(range.start)).unwrap();
        fs::set_permissions(&probe, fs::Permissions::from_mode(0o4755)).unwrap();
        // The probe exits with its euid: 1001 gives 233, the file gives 0.
        let script = "/bin/probe; test $? = 233 || exit 3; test \"$(id -u)\" = 1001 || exit 4; \
                      test \"$(id -g)\" = 1002 || exit 5; \
                      grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status || exit 6; \
                      touch /vol/joined || exit 7; exit 0";
        let (code, err, owner) = join_a_range_run(root, Some(range), Some((1001, 1002)), script);
        assert_eq!(code, Ok(0), "the join into the range has the euid 0, or it has no lock: {err}");
        assert_eq!(owner, Some((range.start + 1001, range.start + 1002)), "{err}");
    });
}

#[test]
fn root_range_a_join_of_a_run_that_maps_the_caller_keeps_its_ids() {
    with_image("root_range_join_mapped", |root, _| {
        let groups = fs::read_to_string("/proc/self/status").unwrap();
        let groups = groups.lines().find(|l| l.starts_with("Groups:")).unwrap_or("Groups:").to_string();
        fs::write(root.join("groups"), format!("{}\n", groups.split_whitespace().collect::<Vec<_>>().join(" ")))
            .unwrap();
        let script = "test \"$(id -u)\" = 0 || exit 61; \
                      test \"$(echo $(grep '^Groups:' /proc/self/status))\" = \"$(cat /groups)\" || exit 62; \
                      touch /vol/joined || exit 63; exit 0";
        let (code, err, owner) = join_a_range_run(root, None, None, script);
        assert_eq!(code, Ok(0), "the join of a run that maps the caller: {err}");
        assert_eq!(owner, Some((0, 0)), "{err}");
    });
}

/// A run of `sleep` with the range `range` and a volume on `/vol`, then a
/// join of it with the ids `ids` that runs `script`: the code, the error
/// text and the owner of `/vol/joined` on the host.
fn join_a_range_run(
    root: &Path,
    range: Option<Range>,
    ids: Option<(u32, u32)>,
    script: &str,
) -> (Result<i32, String>, String, Option<(u32, u32)>) {
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let vols = root.with_extension("vol");
    let _ = fs::remove_dir_all(&vols);
    fs::create_dir_all(&vols).unwrap();
    fs::set_permissions(&vols, fs::Permissions::from_mode(0o777)).unwrap();
    let volume = VolumeBind {
        host: vols.to_str().unwrap().to_string(),
        guest: "/vol".to_string(),
        read_only: false,
        host_base: None,
        overlay: None,
    };
    let mut run_plan = plan("exec sleep 60", None);
    run_plan.userns_range = range;
    run_plan.volumes = vec![volume];
    let mut err = Vec::new();
    let run = spawn_namespace(&dir, &run_plan, &mut err).unwrap();
    pid::wait_for(&run, "sleep");
    let pidfd = sys::pidfd_open(run.pid).unwrap();
    let mut p = plan(script, None);
    p.userns_ids = ids;
    let code = spawn_joined(&dir, &p, pidfd, &mut err).and_then(|c| c.wait()).map_err(|e| e.to_string());
    let _ = sys::close(pidfd);
    let _ = sys::kill(run.pid, 9);
    let _ = run.wait();
    let owner = fs::metadata(vols.join("joined")).ok().map(|m| (m.uid(), m.gid()));
    let _ = fs::remove_dir_all(&vols);
    (code, String::from_utf8_lossy(&err).into_owned(), owner)
}

/// As root: the image with a file of the root of the caller, and the
/// range `1000` or `100000` of the map of the caller, then `body`.
pub(super) fn with_image(tag: &str, body: fn(&Path, Range)) {
    if !nobody::is_root() || std::env::var_os(IMAGE).is_some() {
        return;
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let Some(range) = range_of_the_map() else { return skip_line("the map of the caller holds too few ids") };
    let root = image(&bb, tag);
    fs::write(root.join(OF_HOST_ROOT), "x").unwrap();
    fs::set_permissions(root.join(OF_HOST_ROOT), fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink("busybox", root.join("bin/chown")).unwrap();
    body(&root, range);
    let _ = fs::remove_dir_all(&root);
}

/// A range inside the first line of `uid_map` and of `gid_map` that holds
/// the id 0, with the first ids left out.
fn range_of_the_map() -> Option<Range> {
    let room = |name: &str| {
        let map = fs::read_to_string(format!("/proc/self/{name}")).ok()?;
        map.lines().find_map(|l| {
            let f: Vec<u64> = l.split_whitespace().filter_map(|w| w.parse().ok()).collect();
            (f.len() == 3 && f[0] == 0).then(|| f[2])
        })
    };
    let room = room("uid_map")?.min(room("gid_map")?);
    let start = if room >= 165_536 { 100_000 } else { 1_000 };
    (room > start + 2000).then(|| Range { start: start as u32, count: (room - start).min(60_000) as u32 })
}
