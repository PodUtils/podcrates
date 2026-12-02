//! A program name and a directory of `PATH` that are not UTF-8: the ladder
//! and the entry with no chroot resolve them as the kernel of the guest
//! does, as bytes.

use std::ffi::{OsStr, OsString};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

use super::*;
use crate::Plan;
use crate::userland::{Maps, invocation_path, loader_argv_for, loader_plan};

fn bytes(b: &[u8]) -> OsString {
    OsString::from_vec(b.to_vec())
}

/// A root with `/bin/pr\xffog`, a directory `/b\xffin` with `tool`, and a
/// link `/bin/via` whose target is `pr\xffog`.
fn root(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pod-enter-bytes-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("bin")).unwrap();
    let odd_dir = d.join(OsStr::from_bytes(b"b\xffin"));
    std::fs::create_dir_all(&odd_dir).unwrap();
    std::fs::write(d.join("bin").join(OsStr::from_bytes(b"pr\xffog")), b"#!/bin/sh\n").unwrap();
    std::fs::write(odd_dir.join("tool"), b"\x7fELF").unwrap();
    std::os::unix::fs::symlink(OsStr::from_bytes(b"pr\xffog"), d.join("bin/via")).unwrap();
    d
}

/// The ladder: a name that is not UTF-8 on `PATH`, by path, through a link
/// whose target is not UTF-8, and a directory of `PATH` that is not UTF-8.
#[test]
fn a_name_that_is_not_utf8_resolves_on_the_ladder() {
    let d = root("ladder");
    let r = d.as_path();
    let odd = bytes(b"pr\xffog");
    let dirs = [OsString::from("/bin"), bytes(b"/b\xffin")];
    let want = d.join("bin").join(&odd);
    assert_eq!(resolve_payload(r, &odd, &dirs).unwrap(), want);
    assert_eq!(resolve_payload(r, &bytes(b"/bin/pr\xffog"), &dirs).unwrap(), want);
    assert_eq!(resolve_payload(r, "via", &dirs).unwrap(), want);
    assert_eq!(guest_exe(r, "via", &dirs), Some(bytes(b"/bin/pr\xffog")));
    assert_eq!(guest_invoked(r, &odd, &dirs), Some(bytes(b"/bin/pr\xffog")));
    let tool = d.join(OsStr::from_bytes(b"b\xffin")).join("tool");
    assert_eq!(resolve_payload(r, "tool", &dirs).unwrap(), tool);
    assert_eq!(guest_invoked(r, "tool", &dirs), Some(bytes(b"/b\xffin/tool")));
    let head = payload_head(r, &odd, &dirs).unwrap();
    assert_eq!((head.path, head.head), (want, b"#!/bin/sh\n".to_vec()));
    // The refusal shows the name with the replacement character, on one line.
    let e = resolve_payload(r, &bytes(b"no\xffne"), &dirs).unwrap_err().to_string();
    assert!(e.contains("no\u{fffd}ne names no file in the image"), "{e}");
    let _ = std::fs::remove_dir_all(&d);
}

/// The entry with no chroot: the loader plan, the path that the loader
/// opens and the argv of the loader keep the bytes of the name, through the
/// table of the run.
#[test]
fn a_name_that_is_not_utf8_resolves_on_the_entry_with_no_chroot() {
    let d = root("userland");
    std::fs::create_dir_all(d.join("lib")).unwrap();
    std::fs::write(d.join("lib/ld.so"), b"\x7fELF").unwrap();
    std::fs::set_permissions(d.join("lib/ld.so"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let maps = Maps::of_root(&d.to_string_lossy());
    let odd = bytes(b"pr\xffog");
    let dirs = Plan::path_from(&[bytes(b"PATH=/nope:/bin")]);
    let host = resolve_payload(&maps, &odd, &dirs).unwrap();
    assert_eq!(invocation_path(&maps, &odd, &dirs, &host), host);
    assert_eq!(invocation_path(&maps, "via", &dirs, &host), d.join("bin/via"));
    let plan = loader_plan(&maps, "/lib/ld.so", &host).unwrap();
    assert_eq!(plan.payload_host, host);
    let (argv, applet) = loader_argv_for(&plan.loader_host, &plan.payload_host, &odd, &[bytes(b"a\xfe")]);
    assert!(!applet);
    assert_eq!(argv, vec![OsString::from(&plan.loader_host), host.clone().into_os_string(), bytes(b"a\xfe")]);
    assert!(Path::new(&argv[1]).is_file());
    let _ = std::fs::remove_dir_all(&d);
}

/// The plan of the child: a directory of `PATH` that is not UTF-8 gives
/// its candidate path as bytes.
#[test]
fn the_candidates_of_the_child_keep_a_directory_that_is_not_utf8() {
    let dirs = Plan::path_from(&[bytes(b"PATH=/b\xffin/:/bin")]);
    assert_eq!(dirs, vec![bytes(b"/b\xffin/"), OsString::from("/bin")]);
    assert_eq!(crate::plan::on_path(&dirs[0], OsStr::new("sh")), bytes(b"/b\xffin/sh"));
    assert_eq!(crate::plan::on_path(OsStr::new("/"), OsStr::new("sh")), OsString::from("/sh"));
}
