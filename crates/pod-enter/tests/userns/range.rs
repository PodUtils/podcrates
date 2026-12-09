//! The ids of the plan in a user namespace of the caller that maps a range
//! (PodUtils/podvm#754, ask 2; T-3394): the child changes to the ids of
//! `Plan::userns_ids` before the exec, in a nested user namespace that maps
//! the identity of the range without the id 0, with a mount namespace in
//! it. As root, the test starts again as uid 0 of a user namespace that
//! maps the ids from 0 (`nobody::again_as_root_of_a_range`). The payload of
//! 1001 then has the map `1 1 COUNT-1`, holds no capability, cannot write a
//! file of uid 0 of the range, and runs a setuid-root file of the image with
//! its own euid: the mounts of the rung are locked, and that file has no
//! owner in the nested namespace. A namespace of one id (`userns/nested.rs`)
//! maps the ids of the plan itself. A join of the run takes the ids of the
//! run or of its plan, not uid 0 of the range. As another user the test
//! prints nothing: only root makes such a namespace. A host that maps
//! neither range of `nobody::range` gives a skip line.

use super::*;

/// The file of uid 0 of the namespace of the range, mode 0644.
pub(super) const OF_ROOT: &str = "of-the-root-of-the-range";

#[test]
fn the_userns_ids_of_a_range_need_no_nested_namespace() {
    in_a_range("range::the_userns_ids_of_a_range_need_no_nested_namespace", body);
}

#[test]
fn a_setuid_root_file_gives_no_euid_0_in_a_range() {
    in_a_range("range::a_setuid_root_file_gives_no_euid_0_in_a_range", setuid_root);
}

/// The setuid-root probe of the image: it exits with its euid.
const PROBE: &str = "probe";

/// The probe as an ELF file for this machine, or `None` where the test has
/// no code for it: the exit status is the euid, as `geteuid` and `exit`.
pub(super) fn probe_elf() -> Option<Vec<u8>> {
    let (machine, code): (u16, Vec<u8>) = if cfg!(target_arch = "x86_64") {
        // mov eax,107; syscall; mov edi,eax; mov eax,60; syscall
        (62, vec![0xb8, 107, 0, 0, 0, 0x0f, 0x05, 0x89, 0xc7, 0xb8, 60, 0, 0, 0, 0x0f, 0x05])
    } else if cfg!(target_arch = "aarch64") {
        // mov x8,#175; svc #0; mov x8,#93; svc #0
        (183, [0xd280_15e8u32, 0xd400_0001, 0xd280_0ba8, 0xd400_0001].iter().flat_map(|w| w.to_le_bytes()).collect())
    } else {
        return None;
    };
    let (base, header) = (0x40_0000u64, 120u64);
    let total = header + code.len() as u64;
    let mut elf = Vec::new();
    elf.extend_from_slice(&[0x7f, b'E', b'L', b'F', 2, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    elf.extend_from_slice(&2u16.to_le_bytes());
    elf.extend_from_slice(&machine.to_le_bytes());
    elf.extend_from_slice(&1u32.to_le_bytes());
    for v in [base + header, 64, 0] {
        elf.extend_from_slice(&v.to_le_bytes());
    }
    elf.extend_from_slice(&0u32.to_le_bytes());
    for v in [64u16, 56, 1, 0, 0, 0] {
        elf.extend_from_slice(&v.to_le_bytes());
    }
    elf.extend_from_slice(&1u32.to_le_bytes());
    elf.extend_from_slice(&5u32.to_le_bytes());
    for v in [0, base, base, total, total, 0x1000] {
        elf.extend_from_slice(&u64::to_le_bytes(v));
    }
    elf.extend_from_slice(&code);
    Some(elf)
}

/// The test of the probe: the payload of 1001 runs it, and its euid is not
/// the id 0 that the file would give it.
fn setuid_root(root: &Path) {
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut p = plan("/bin/probe; test $? = 233 || exit 3; id -u | grep -qx 1001 || exit 4", None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &p, &mut err);
    let err = String::from_utf8_lossy(&err);
    assert_eq!(
        code.map_err(|e| e.to_string()),
        Ok(0),
        "the probe has the euid 0, or the nested namespace is missing: {err}"
    );
}

/// As root: the image with a file of uid 0 of the range, then the test
/// again as uid 0 of the range.
pub(super) fn in_a_range(test: &str, body: fn(&Path)) {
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
    let (start, _) = nobody::range();
    fs::write(root.join(OF_ROOT), "x").unwrap();
    std::os::unix::fs::chown(root.join(OF_ROOT), Some(start), Some(start)).unwrap();
    fs::set_permissions(root.join(OF_ROOT), fs::Permissions::from_mode(0o644)).unwrap();
    let Some(elf) = probe_elf() else { return skip_line("no setuid probe for this architecture") };
    let probe = root.join("bin").join(PROBE);
    fs::write(&probe, elf).unwrap();
    std::os::unix::fs::chown(&probe, Some(start), Some(start)).unwrap();
    fs::set_permissions(&probe, fs::Permissions::from_mode(0o4755)).unwrap();
    let args = [test, "--exact", "--nocapture", "--test-threads=1"];
    let code = nobody::again_as_root_of_a_range(&args, &[(IMAGE, root.to_str().unwrap())]);
    let _ = fs::remove_dir_all(&root);
    match code {
        Ok(code) => assert_eq!(code, 0, "the test as uid 0 of a range failed"),
        Err(why) => skip_line(&why),
    }
}

fn body(root: &Path) {
    // This process is uid 0 of the range: its map gives the count.
    let map = fs::read_to_string("/proc/self/uid_map").unwrap();
    let count: u32 = map.split_whitespace().nth(2).unwrap().parse().unwrap();
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let script = format!(
        "test \"$(id -u)\" = 1001 || exit 3; test \"$(id -g)\" = 1002 || exit 4; \
         read a b c < /proc/self/uid_map; test \"$a $b $c\" = \"1 1 {}\" || exit 5; \
         grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status || exit 6; \
         echo y >> /{OF_ROOT} 2>/dev/null && exit 7; exit 0",
        count - 1
    );
    let mut p = plan(&script, None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &p, &mut err);
    let err = String::from_utf8_lossy(&err);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the namespace rung: {err}");
    assert!(!err.contains("entered chroot instead"), "{err}");
    joined(&dir);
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

/// A join of a run of 1001:1002 enters no user namespace: with no ids it
/// takes the ids of the run, with the ids of its plan it takes them, and
/// it never runs as uid 0 of the range (T-2400).
fn joined(dir: &RootDir) {
    let mut p = plan("exec sleep 60", None);
    p.userns_ids = Some((1001, 1002));
    let mut err = Vec::new();
    let run = spawn_namespace(dir, &p, &mut err).unwrap();
    let comm = format!("/proc/{}/comm", run.pid);
    for _ in 0..200 {
        if fs::read_to_string(&comm).is_ok_and(|c| c.trim_end() == "sleep") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let pidfd = sys::pidfd_open(run.pid).unwrap();
    let script = "test \"$(id -u)\" = 1001 || exit 3; test \"$(id -g)\" = 1002 || exit 4; \
                  grep -Eq '^CapEff:[[:space:]]+0+$' /proc/self/status || exit 5; \
                  echo y >> /{OF_ROOT} 2>/dev/null && exit 6; exit 0"
        .replace("{OF_ROOT}", OF_ROOT);
    let mut codes = Vec::new();
    for ids in [None, Some((1001, 1002))] {
        let mut p = plan(&script, None);
        p.userns_ids = ids;
        let mut joined = Vec::new();
        let code = spawn_joined(dir, &p, pidfd, &mut joined).and_then(|c| c.wait());
        codes.push((ids, code.map_err(|e| e.to_string()), String::from_utf8_lossy(&joined).into_owned()));
    }
    let _ = sys::close(pidfd);
    let _ = sys::kill(run.pid, 9);
    let _ = run.wait();
    for (ids, code, joined) in codes {
        assert_eq!(code, Ok(0), "the join with the ids {ids:?}: {joined}");
        assert!(!joined.contains("does not share the mounts"), "{joined}");
    }
}
