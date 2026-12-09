//! The registration of a qemu-user in the `binfmt_misc` instance of a
//! user namespace of the caller (T-1731, PodUtils/podvm#719). The test
//! binary starts again as uid 0 of its own user, mount and PID namespaces
//! over a fresh proc (`pod_testkit::nobody`), registers itself as the
//! interpreter of a foreign architecture with the flags `POF`, reads the
//! registration back through the reader of `pod-hostprobe`, and registers
//! again. The host's instance gets no registration. Where the kernel gives
//! the namespace no instance (before Linux 6.7), the child says `skipping`:
//! `scripts/ci/userns-tests.sh` fails on that line.

use pod_enter::binfmt::{Arch, BINFMT_DIR, arch::ARCHES, find_for_header, register::register};
use pod_hostprobe::binfmt::SELF_HEADER;

use super::*;

/// Set in the child in the user namespace.
const CHILD: &str = "POD_ENTER_USERNS_BINFMT";
/// The prefix of the name of the registration.
const PREFIX: &str = "pod-enter-test-";

/// The last row of the table that is not the architecture of this binary:
/// a registration for its own would give each exec of the child to the
/// interpreter.
fn foreign() -> &'static Arch {
    ARCHES.iter().rev().find(|a| !a.selects(&SELF_HEADER)).expect("a foreign row")
}

pub fn run(test: &str) {
    if std::env::var_os(CHILD).is_some() {
        return in_the_namespace();
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let name = format!("{PREFIX}{}", foreign().qemu);
    let args = [test, "--exact", "--nocapture", "--test-threads=1"];
    match nobody::again_as_root_of_a_user_namespace(&args, &[(CHILD, "1")]) {
        Ok(code) => assert_eq!(code, 0, "the registration in the user namespace failed"),
        Err(why) => return skip_line(&why),
    }
    assert!(!Path::new(BINFMT_DIR).join(&name).exists(), "the registration {name} is in the host's instance");
}

fn in_the_namespace() {
    let row = foreign();
    let exe = std::env::current_exe().expect("the path of this test binary");
    let name = match register(row, &exe, PREFIX, true) {
        Err(e) if e.starts_with("mount -t binfmt_misc") => {
            return skip_line(&format!("the kernel gives this user namespace no binfmt_misc instance: {e}"));
        }
        r => r.expect("the registration"),
    };
    assert_eq!(name, format!("{PREFIX}{}", row.qemu));
    let (found, count) = find_for_header(Path::new(BINFMT_DIR), &row.magic);
    let r = found.expect("the reader finds the registration");
    assert_eq!((r.name.as_str(), r.interpreter.as_str()), (name.as_str(), exe.to_str().unwrap()));
    assert!(r.fix_binary, "the flag F");
    assert_eq!(r.magic, row.magic.to_vec());
    assert_eq!(r.mask, row.mask.to_vec());
    // The instance of a new user namespace starts empty: the host's
    // registrations are not in it.
    assert_eq!(count, 1, "the instance holds the registration alone");
    // A second call reads the registration back and writes no line (the
    // kernel refuses a second line of one name with EEXIST).
    assert_eq!(register(row, &exe, PREFIX, true).as_deref(), Ok(name.as_str()));
    // The same name for another interpreter is refused with words.
    let e = register(row, Path::new("/bin/sh"), PREFIX, true).unwrap_err();
    assert!(e.contains("is not enabled with the flag F and the interpreter /bin/sh"), "{e}");
}

/// Set in the test of the rung again as uid 65534.
const RUNG: &str = "POD_ENTER_USERNS_BINFMT_RUNG";

/// The namespace rung registers the qemu of the plan in its own user
/// namespace before the pivot (T-1732, PodUtils/podvm#719 ask 3). The
/// "qemu" is the static busybox of the image, and the foreign program is
/// `/x/echo`: the ELF header of a foreign row and nothing else. With the
/// flags `POF` the kernel gives busybox `/x/echo` as its first argument,
/// and busybox runs its applet `echo`. With no registration the exec of
/// `/x/echo` fails with `ENOEXEC`. As root, the test runs as the host root
/// (the rung makes a user namespace for the registration, also for a root in a user namespace that is not the initial one), then again as
/// uid 65534; as another user, as this user. The host's instance gets no
/// registration.
pub fn rung(test: &str) {
    if let Some(root) = std::env::var_os(RUNG) {
        return through_the_rung(Path::new(&root));
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let root = foreign_image(&bb, "binfmt-rung");
    through_the_rung(&root);
    if nobody::is_root() {
        let args = [test, "--exact", "--nocapture", "--test-threads=1"];
        let code = nobody::again(&args, &[(RUNG, root.to_str().unwrap())]);
        let _ = fs::remove_dir_all(&root);
        match code {
            Ok(code) => assert_eq!(code, 0, "the registration of the rung as uid 65534 failed"),
            Err(why) => return skip_line(&why),
        }
    }
    let _ = fs::remove_dir_all(&root);
    let name = format!("{}-qemu-{}", Names::DEFAULT.product, foreign().qemu);
    assert!(!Path::new(BINFMT_DIR).join(&name).exists(), "the registration {name} is in the host's instance");
}

/// Removes an entry of the caller's instance when it drops.
struct Remove(PathBuf);

impl Drop for Remove {
    fn drop(&mut self) {
        let _ = fs::write(&self.0, "-1");
    }
}

/// A root in a user namespace that is not the initial one has an instance
/// of `binfmt_misc` of its own. The rung gives the registration of its plan
/// a user namespace of its own, so an entry of that instance with the same
/// name stays as it is, and the run neither fails nor leaves an entry.
#[test]
fn the_rung_leaves_the_binfmt_entry_of_a_caller_in_a_user_namespace() {
    if std::env::var_os(RUNG).is_some() || !nobody::is_root() || pod_testkit::host::initial_userns() {
        return println!("not seen here: the instance of the caller is for a root in a user namespace");
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let root = foreign_image(&bb, "binfmt-keep");
    let prefix = format!("{}-qemu-", Names::DEFAULT.product);
    // The interpreter of the entry is another file than the one of the run.
    let name = match pod_enter::binfmt::register::register(foreign(), &bb, &prefix, true) {
        Err(e) if e.starts_with("mount -t binfmt_misc") => return skip_line(&e),
        r => r.expect("the entry of the caller"),
    };
    let entry = Path::new(BINFMT_DIR).join(&name);
    let _remove = Remove(entry.clone());
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let mut p = plan("out=$(/x/echo hello) || exit 3; test \"$out\" = '/x/echo hello' || exit 4", None);
    p.qemu = Some(pod_enter::Qemu { arch: *foreign(), interpreter: root.join("bin/busybox") });
    let mut err = Vec::new();
    let code = run_namespace(&dir, &p, &mut err);
    let _ = fs::remove_dir_all(&root);
    assert_eq!(code.ok(), Some(0), "the run with an entry of the caller: {}", String::from_utf8_lossy(&err));
    let text = fs::read_to_string(&entry).expect("the entry of the caller stays");
    assert!(text.contains(&format!("interpreter {}", bb.display())), "{text}");
}

/// The image of the test of the rung: `/x/echo` holds the ELF header of a
/// foreign row alone.
fn foreign_image(bb: &Path, tag: &str) -> PathBuf {
    let root = image(bb, tag);
    fs::create_dir_all(root.join("x")).unwrap();
    fs::set_permissions(root.join("x"), fs::Permissions::from_mode(0o755)).unwrap();
    let mut head = foreign().magic.to_vec();
    head.resize(64, 0);
    fs::write(root.join("x/echo"), &head).unwrap();
    fs::set_permissions(root.join("x/echo"), fs::Permissions::from_mode(0o755)).unwrap();
    root
}

/// The user namespace that the rung makes for the qemu of a host root is
/// the identity of each id (T-1925): a file of uid and gid 33 shows as
/// 33:33 in the payload, not as 65534, and a file of root as 0. The nested
/// namespace of the lock keeps the identity too, and the lock holds: the
/// payload cannot unmount the tmpfs of `/tmp`. Only a host root sees it:
/// as another user the test says so and passes, and
/// `scripts/ci/root-enter-confine-tests.sh` runs it as root.
pub fn owners() {
    if !nobody::is_root() {
        return println!("not seen here: the identity of the rung is for a host root alone");
    }
    if !pod_testkit::host::initial_userns() {
        return skip_line(
            "this root is in a user namespace that is not the initial one: it cannot map each id to itself",
        );
    }
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let bb = match busybox() {
        Ok(bb) => bb,
        Err(why) => return skip_line(&format!("no static busybox: {why}")),
    };
    let root = foreign_image(&bb, "binfmt-owners");
    for applet in ["stat", "umount"] {
        std::os::unix::fs::symlink("busybox", root.join("bin").join(applet)).unwrap();
    }
    fs::write(root.join("x/of-33"), "x").unwrap();
    std::os::unix::fs::chown(root.join("x/of-33"), Some(33), Some(33)).unwrap();
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let script = "test \"$(stat -c %u:%g /x/of-33)\" = 33:33 || exit 5; \
                  test \"$(stat -c %u:%g /bin/busybox)\" = 0:0 || exit 6; \
                  test \"$(cat /proc/self/uid_map | tr -s ' ')\" = ' 0 0 4294967295' || exit 7; \
                  out=$(/x/echo hello) || exit 3; test \"$out\" = '/x/echo hello' || exit 4; \
                  if umount /tmp; then exit 8; fi";
    let mut p = plan(script, None);
    p.qemu = Some(pod_enter::Qemu { arch: *foreign(), interpreter: root.join("bin/busybox") });
    let mut err = Vec::new();
    let code = run_namespace(&dir, &p, &mut err);
    let _ = fs::remove_dir_all(&root);
    let err = String::from_utf8_lossy(&err);
    if let Err(e) = &code
        && e.to_string().contains("mount -t binfmt_misc")
    {
        return skip_line(&format!("the kernel gives this user namespace no binfmt_misc instance: {e}"));
    }
    // 5: an owner of the image is not its own id; 7: the maps are not the
    // identity; 8: the payload unmounted a mount of the rung.
    assert_eq!(code.map_err(|e| e.to_string()), Ok(0), "the owners of the image as a host root with a qemu: {err}");
    assert!(!err.contains("entered chroot instead"), "{err}");
}

fn through_the_rung(root: &Path) {
    if !nobody::is_root() && pod_testkit::host::userns().is_err() {
        return skip_line("the kernel gives this caller no user namespace for the rung");
    }
    let dir = RootDir::open(root.to_str().unwrap()).unwrap();
    let qemu = pod_enter::Qemu { arch: *foreign(), interpreter: root.join("bin/busybox") };
    let script = "out=$(/x/echo hello) || exit 3; test \"$out\" = '/x/echo hello' || exit 4";
    // The payload sees the registration on the proc of the tree, read-only.
    let name = format!("{}-qemu-{}", Names::DEFAULT.product, foreign().qemu);
    let held = format!(
        "{script}; test -f {BINFMT_DIR}/{name} || exit 5; if echo 1 > {BINFMT_DIR}/status 2>/dev/null; then exit 6; fi"
    );
    let mut p = plan(&held, None);
    p.qemu = Some(qemu.clone());
    // Without a PID namespace, the bind of the host's `/proc` carries the
    // mount of the instance on the host's path into the tree. With one, the
    // tree gets a fresh proc, and no other mount holds the instance after
    // the pivot (PodUtils/podvm#749, ask 1).
    for pid_namespace in [false, true] {
        p.pid_namespace = pid_namespace;
        let mut err = Vec::new();
        let code = run_namespace(&dir, &p, &mut err);
        let err = String::from_utf8_lossy(&err);
        if let Err(e) = &code
            && e.to_string().contains("mount -t binfmt_misc")
        {
            return skip_line(&format!("the kernel gives this user namespace no binfmt_misc instance: {e}"));
        }
        // 3: ENOEXEC of the foreign program; 5: no registration in the
        // tree; 6: the payload wrote to the instance.
        assert_eq!(
            code.map_err(|e| e.to_string()),
            Ok(0),
            "the foreign program through the qemu of the plan, PID namespace {pid_namespace}: {err}"
        );
        assert!(!err.contains("entered chroot instead"), "{err}");
    }
    p.pid_namespace = false;
    // With no qemu the same program does not run.
    let mut err = Vec::new();
    let code = run_namespace(&dir, &plan(script, None), &mut err);
    assert_ne!(code.ok(), Some(0), "the foreign program ran with no qemu");
    // The chroot rung refuses the plan before the fork.
    let mut err = Vec::new();
    let e = pod_enter::run(&dir, &p, &mut err).unwrap_err().to_string();
    assert!(e.contains("needs the namespace rung"), "{e}");
}
