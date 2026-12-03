//! A pty in a unit of a caller with no capabilities (PodUtils/podvm#469):
//! the namespace rung mounts a new devpts instance on the `/dev/pts` of the
//! image and binds its `ptmx` on `/dev/ptmx`. The image has a `/dev/pts`
//! directory and no `/dev/ptmx`, as `pod-rootfs` leaves it in a user
//! namespace. With `PtsSource::Caller` the payload keeps the pty of a
//! caller in its own user namespace (PodUtils/podvm#736, [`of_the_caller`]).

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use pod_enter::{DEVPTS_FLAGS, DEVPTS_OPTIONS, Names, PtsSource, RootDir, devpts_refused, run_namespace};
use pod_hostprobe::sys;
use pod_testkit::nobody;

/// The `/dev` of [`a_pty`], of the caller of the test: the child makes the
/// mount point of `/dev/ptmx` in it. Also the `stat` and `tty` applets.
pub fn of_the_image(root: &Path) {
    std::os::unix::fs::symlink("busybox", root.join("bin/stat")).unwrap();
    std::os::unix::fs::symlink("busybox", root.join("bin/tty")).unwrap();
    let dev = root.join("dev");
    fs::create_dir_all(dev.join("pts")).unwrap();
    if nobody::is_root() {
        std::os::unix::fs::chown(&dev, Some(nobody::NOBODY), Some(nobody::NOBODY)).unwrap();
    }
}

/// `/dev/ptmx` is a character device that opens, `/dev/pts` is not the
/// host's devpts, its `ptmx` has mode 0666, the first pty of the unit is
/// `/dev/pts/0` and the only one, and the bind of `/dev/ptmx` is `nosuid`
/// and `noexec`. The payload gets no line of a refusal.
pub fn a_pty(root: &Path) {
    if !super::no_capabilities() {
        return;
    }
    let host = fs::metadata("/dev/pts").map(|m| m.dev()).unwrap_or(0);
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let script = format!(
        "test -c /dev/ptmx || exit 41; test \"$(stat -c %d /dev/pts)\" != {host} || exit 42; \
         test \"$(stat -c %a /dev/pts/ptmx)\" = 666 || exit 43; \
         out=$({{ ls /dev/pts; }} 3<>/dev/ptmx) || exit 44; test \"$out\" = \"$(printf '0\\nptmx')\" || exit 45; \
         grep -Eq ' /dev/ptmx [^ ]*nosuid[^ ]*noexec' /proc/self/mountinfo || exit 46"
    );
    // The child writes the line of a refusal to the standard error of the
    // payload: a file here.
    let lines = std::env::temp_dir().join(format!("pod-enter-userns-pts-err-{}", std::process::id()));
    let file = fs::File::create(&lines).unwrap();
    let mut plan = super::plan(&script, None);
    plan.fds.pass.push((2, i64::from(std::os::fd::AsRawFd::as_raw_fd(&file))));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &plan, &mut err);
    let (err, payload) = (String::from_utf8_lossy(&err), fs::read_to_string(&lines).unwrap_or_default());
    let _ = fs::remove_file(&lines);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the payload as uid {}: {err}{payload}", nobody::NOBODY);
    assert!(!err.contains("entered chroot instead"), "{err}");
    let product = Names::DEFAULT.product;
    assert!(!payload.contains(&format!("{product}: the namespace rung")), "no line of a refusal: {payload}");
    assert_eq!(fs::metadata(root.join("dev/ptmx")).map(|m| m.len()).ok(), Some(0), "the mount point of the bind");
}

/// Where the kernel refuses the new devpts instance, the payload gets the
/// line of the refusal, `/dev/pts` is the host's devpts, and `/dev/ptmx` is
/// its `ptmx`, which opens where the host's `ptmxmode` lets each user open
/// it. A seccomp filter on this thread, which the child takes, refuses with
/// `EPERM` each `mount(2)` with the flags of the instance and no other
/// mount: the kernels of CI mount the instance.
pub fn a_refused_instance(root: &Path) {
    if !super::no_capabilities() {
        return;
    }
    refuse_the_instance();
    let pts = fs::metadata("/dev/pts").map(|m| m.dev()).unwrap_or(0);
    let opens = fs::metadata("/dev/pts/ptmx").is_ok_and(|m| m.mode() & 0o006 == 0o006);
    let opens = u8::from(opens);
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let script = format!(
        "test -c /dev/ptmx || exit 41; test \"$(stat -c %d /dev/pts)\" = {pts} || exit 42; \
         test \"$(stat -c %d /dev/ptmx)\" = {pts} || exit 43; \
         if {{ :; }} 3<>/dev/ptmx 2>/dev/null; then test {opens} = 1 || exit 44; else test {opens} = 0 || exit 45; fi"
    );
    let lines = std::env::temp_dir().join(format!("pod-enter-userns-pts-refused-{}", std::process::id()));
    let file = fs::File::create(&lines).unwrap();
    let mut plan = super::plan(&script, None);
    plan.fds.pass.push((2, i64::from(std::os::fd::AsRawFd::as_raw_fd(&file))));
    let mut err = Vec::new();
    let code = run_namespace(&dir, &plan, &mut err);
    let (err, payload) = (String::from_utf8_lossy(&err), fs::read_to_string(&lines).unwrap_or_default());
    let _ = fs::remove_file(&lines);
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the payload as uid {}: {err}{payload}", nobody::NOBODY);
    assert!(!err.contains("entered chroot instead"), "{err}");
    let line = format!("{}{}\n", devpts_refused(&Names::DEFAULT), sys::EPERM.0);
    assert!(payload.contains(&line), "the line of the refusal: {payload}");
}

/// The pty of the caller (PodUtils/podvm#736). The test runs as uid 0 of a
/// user namespace of its own, as podvm's foreground run: it mounts a devpts
/// instance of its own on `/dev/pts`, opens a pty there and gives the slave
/// to the payload as descriptor 0. With `PtsSource::Caller` the payload's
/// `tty` names `/dev/pts/N`, `/dev/pts` is the devpts of the caller, and
/// `/dev/ptmx` opens; a link `pts/ptmx` at `/dev/ptmx` of the image opens
/// with no line. With `PtsSource::New` (the default) the payload has a new
/// instance, and `tty` finds no name.
pub fn of_the_caller(root: &Path) {
    let initial = pod_hostprobe::userns::is_initial_map(&fs::read_to_string("/proc/self/uid_map").unwrap());
    assert!(nobody::is_root() && !initial, "the test must run as uid 0 of a user namespace");
    let lit = |s: &str| sys::CBuf::new(s).unwrap();
    let (devpts, data) = (lit("devpts"), lit(DEVPTS_OPTIONS));
    if let Err(e) = sys::mount_data(&devpts, &lit("/dev/pts"), &devpts, DEVPTS_FLAGS, &data) {
        return pod_testkit::host::skip_line(&format!("no devpts instance of the caller: {}", e.name()));
    }
    let Some((_master, slave, n)) = super::ctty::pty_at("/dev/pts/ptmx") else { return };
    let pts = fs::metadata("/dev/pts").map(|m| m.dev()).unwrap();
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let run = |script: &str, source: PtsSource| {
        let lines = std::env::temp_dir().join(format!("pod-enter-userns-pts-caller-{}", std::process::id()));
        let file = fs::File::create(&lines).unwrap();
        let mut plan = super::plan(script, None);
        plan.pts = source;
        let fd = |f: &fs::File| i64::from(std::os::fd::AsRawFd::as_raw_fd(f));
        plan.fds.pass.extend([(0, fd(&slave)), (2, fd(&file))]);
        let mut err = Vec::new();
        let code = run_namespace(&dir, &plan, &mut err).map_err(|e| e.to_string());
        let (err, payload) = (String::from_utf8_lossy(&err), fs::read_to_string(&lines).unwrap_or_default());
        let _ = fs::remove_file(&lines);
        assert_eq!(code, Ok(0), "{source:?}: {err}{payload}");
        assert!(!err.contains("entered chroot instead"), "{err}");
        let product = Names::DEFAULT.product;
        assert!(!payload.contains(&format!("{product}: the namespace rung")), "{source:?}: a line: {payload}");
    };
    let caller = format!(
        "test \"$(tty)\" = /dev/pts/{n} || exit 51; test \"$(stat -c %d /dev/pts)\" = {pts} || exit 52; \
         {{ :; }} 3<>/dev/ptmx || exit 53"
    );
    run(&caller, PtsSource::Caller);
    // The mount point of the bind of `/dev/ptmx` stays in the image.
    let ptmx = root.join("dev/ptmx");
    fs::remove_file(&ptmx).unwrap();
    std::os::unix::fs::symlink("pts/ptmx", &ptmx).unwrap();
    run(&caller, PtsSource::Caller);
    let new = format!("tty >/dev/null && exit 61; test \"$(stat -c %d /dev/pts)\" != {pts} || exit 62; exit 0");
    run(&new, PtsSource::default());
}

/// A filter on this thread alone: `mount(2)` with the flags of the devpts
/// instance gets `EPERM`. The thread ends with its test.
fn refuse_the_instance() {
    let deny = [pod_confine::Deny::call("mount", sys::SYS_MOUNT, 1).when_equal(3, u32::MAX, DEVPTS_FLAGS as u32)];
    let filter = pod_confine::deny::program(&deny).unwrap();
    sys::set_no_new_privs().unwrap();
    sys::seccomp_set_filter(&filter, 0).unwrap();
}
