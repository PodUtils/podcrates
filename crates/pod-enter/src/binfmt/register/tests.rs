//! The parts of a registration that need no user namespace. The
//! registration itself runs in `tests/userns/binfmt.rs`.

use super::*;
use crate::binfmt::arch::by_name;

#[test]
fn a_prepared_registration_holds_its_name_and_its_line() {
    let a = by_name("s390x").unwrap();
    let p = Prepared::new(a, Path::new("/usr/bin/qemu-s390x-static"), "podvm-qemu-").unwrap();
    assert_eq!(p.name(), "podvm-qemu-s390x");
    let line = String::from_utf8(p.line().to_vec()).unwrap();
    assert!(line.starts_with(":podvm-qemu-s390x:M:0:\\x7f\\x45"), "{line}");
    assert!(line.ends_with(":/usr/bin/qemu-s390x-static:POF"), "{line}");
    assert!(Prepared::new(a, Path::new("qemu"), "p-").unwrap_err().contains("must be absolute"));
    assert!(Prepared::new(a, Path::new("/q"), "a/").unwrap_err().contains("registration name"));
    let mount = p.refusal((Step::Mount, sys::EPERM));
    assert!(mount.contains("EPERM") && mount.contains("Linux 6.7"), "{mount}");
    let taken = p.refusal((Step::NotTaken, Errno(0)));
    assert!(taken.contains("podvm-qemu-s390x is not enabled with the flag F"), "{taken}");
}

#[test]
fn the_read_back_needs_enabled_the_flag_f_and_the_interpreter() {
    let text = "enabled\ninterpreter /usr/bin/qemu-s390x-static\nflags: POF\noffset 0\nmagic 7f\n";
    let interp = b"/usr/bin/qemu-s390x-static";
    assert!(taken(text.as_bytes(), interp));
    assert!(!taken(text.as_bytes(), b"/usr/bin/qemu-s390x"));
    assert!(!taken(text.replacen("enabled", "disabled", 1).as_bytes(), interp));
    assert!(!taken(text.replacen("POF", "PO", 1).as_bytes(), interp));
}

/// The guard: no user namespace of the caller, or the initial one, is a
/// refusal with words. The test calls `register` only where this process
/// is in the initial user namespace, where the guard refuses before each
/// change.
#[test]
fn the_initial_user_namespace_is_refused() {
    let a = by_name("s390x").unwrap();
    let e = register(a, Path::new("/q"), "pod-enter-test-", false).unwrap_err();
    assert!(e.contains("made no user namespace"), "{e}");
    let map = std::fs::read_to_string("/proc/self/uid_map").unwrap();
    if pod_hostprobe::userns::is_initial_map(&map) {
        let e = register(a, Path::new("/q"), "pod-enter-test-", true).unwrap_err();
        assert!(e.contains("initial user namespace"), "{e}");
    } else {
        pod_testkit::host::skip_line("this test runs in a user namespace: the refusal of the initial one is not seen");
    }
}
