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
