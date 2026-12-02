//! A word of the argv and a value of the environment that are not UTF-8
//! reach the payload with each byte (PodUtils/podvm#701), on each rung
//! that the host can run: `execve` takes bytes.

use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};

use pod_enter::userland::Maps;
use pod_enter::{RootDir, spawn, spawn_namespace, spawn_userland};
use pod_hostprobe::sys as k;
use pod_testkit::host::skip_line;

use super::payload::run;
use super::{dir, image, plan, text};

/// The first argument of the binary as the payload that shows its bytes.
pub const BYTES: &str = "bytes";

/// The word and the value of the test: Latin-1, a lone continuation byte,
/// and an `=` in the value.
const WORD: &[u8] = b"caf\xe9-\x80";
const VALUE: &[u8] = b"\xff=\xfe";

fn hex(b: &[u8]) -> String {
    b.iter().map(|c| format!("{c:02x}")).collect()
}

/// The payload: one line with the hex of its first argument and of the
/// value of `X`, then the wait for the end of descriptor 3.
pub fn payload(args: &[OsString]) -> i32 {
    let word = args.first().map(|a| a.as_bytes()).unwrap_or_default();
    let value = std::env::var_os("X").map(OsString::into_vec).unwrap_or_default();
    let _ = k::write(4, format!("word={} x={}\n", hex(word), hex(&value)).as_bytes());
    let _ = k::close(4);
    let mut b = [0u8; 1];
    while let Ok(1..) = k::read(3, &mut b) {}
    0
}

fn want() -> String {
    format!("word={} x={}\n", hex(WORD), hex(VALUE))
}

fn bytes_plan(exe: &str) -> pod_enter::Plan {
    let mut p = plan(Vec::new(), None);
    p.argv = vec![exe.into(), BYTES.into(), OsString::from_vec(WORD.to_vec())];
    p.env = vec![OsString::from_vec([b"X=", VALUE].concat())];
    p
}

/// The entry with no chroot, the chroot sequence and the namespace rung.
pub fn a_word_that_is_not_utf8_reaches_the_payload() {
    let d = dir("bytes-userland");
    let exe = text(&std::fs::canonicalize(std::env::current_exe().unwrap()).unwrap());
    let mut p = bytes_plan(&exe);
    let m = Maps::of_root(&text(&d));
    let root = RootDir::open(m.rootfs()).unwrap();
    let argv = p.argv.clone();
    let r = run(&mut p, 0, |p| spawn_userland(&root, p, &m, argv, "userland", None, &mut std::io::sink())).unwrap();
    assert_eq!((r.line.as_str(), r.code), (want().as_str(), 0), "userland");
    let _ = std::fs::remove_dir_all(&d);

    if let Err(why) = pod_testkit::host::root() {
        skip_line(&format!("the rungs with a chroot need chroot(2): {why}"));
        return;
    }
    let d = dir("bytes-image");
    image::build(&d);
    let root = RootDir::open(&text(&d)).unwrap();
    let mut p = bytes_plan(image::GUEST_EXE);
    let r = run(&mut p, 0, |p| spawn(&root, p, &mut std::io::sink())).unwrap();
    assert_eq!((r.line.as_str(), r.code), (want().as_str(), 0), "chroot");
    let mut banner = Vec::new();
    let r = run(&mut p, 0, |p| spawn_namespace(&root, p, &mut banner)).unwrap();
    assert_eq!((r.line.as_str(), r.code), (want().as_str(), 0), "namespace");
    if !banner.is_empty() {
        skip_line(&format!("the namespace rung fell back to chroot: {}", String::from_utf8_lossy(&banner).trim_end()));
    }
    let _ = std::fs::remove_dir_all(d);
}

/// A word with a NUL byte is refused before the fork, with one line.
pub fn a_word_with_a_nul_byte_is_refused() {
    let d = dir("bytes-nul");
    let m = Maps::of_root(&text(&d));
    let root = RootDir::open(m.rootfs()).unwrap();
    let mut p = bytes_plan("/bin/true");
    p.argv.push(OsString::from_vec(b"a\0b".to_vec()));
    let argv = p.argv.clone();
    let e = spawn_userland(&root, &p, &m, argv, "userland", None, &mut std::io::sink()).unwrap_err().to_string();
    assert!(e.contains(r#"the argument "a\0b" contains a NUL byte"#), "{e}");
    let mut p = bytes_plan("/bin/true");
    p.env.push(OsString::from_vec(b"Y=\xff\0".to_vec()));
    let e = spawn(&root, &p, &mut std::io::sink()).unwrap_err().to_string();
    assert!(e.contains(r#"the environment entry "Y=\xFF\0" contains a NUL byte"#), "{e}");
    let _ = std::fs::remove_dir_all(d);
}
