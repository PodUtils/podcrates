use std::os::unix::fs::PermissionsExt;

use pod_hostprobe::sys;

use super::*;

fn dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("pod-enter-subid-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A stand-in tool that writes its arguments to `out` and exits `code`.
fn tool(d: &std::path::Path, name: &str, out: &std::path::Path, code: i32) -> std::path::PathBuf {
    let p = d.join(name);
    std::fs::write(&p, format!("#!/bin/sh\necho \"$*\" >> {}\nexit {code}\n", out.display())).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[test]
fn the_subid_tools_get_the_pid_and_each_word_of_the_lines() {
    pod_testkit::need_tool!("/bin/sh");
    let d = dir("args");
    let out = d.join("args.txt");
    let tools = [tool(&d, "u", &out, 0), tool(&d, "g", &out, 0)];
    let lines: (&[u8], &[u8]) = (b"0 1000 1\n1 100000 65536\n", b"0 1001 1\n1 200000 10\n");
    assert_eq!(write(&tools, 4242, lines), Ok(()));
    let got = std::fs::read_to_string(&out).unwrap();
    assert_eq!(got, "4242 0 1000 1 1 100000 65536\n4242 0 1001 1 1 200000 10\n");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_subid_tool_that_fails_or_is_missing_gives_an_errno() {
    pod_testkit::need_tool!("/bin/sh");
    let d = dir("fail");
    let out = d.join("args.txt");
    let lines: (&[u8], &[u8]) = (b"0 1000 1\n", b"0 1000 1\n");
    let failed = [tool(&d, "u", &out, 1), tool(&d, "g", &out, 0)];
    assert_eq!(write(&failed, 1, lines), Err(sys::EPERM));
    assert_eq!(std::fs::read_to_string(&out).unwrap().lines().count(), 1, "the gid tool ran after a failed uid tool");
    let missing = [d.join("none"), d.join("none")];
    assert_eq!(write(&missing, 1, lines), Err(sys::ENOENT));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_subid_step_and_the_line_of_the_cause_have_words() {
    assert!(step_name(NS_SUBID_STEP).is_some_and(|s| s.contains("newuidmap")));
    assert_eq!(step_name(NS_SUBID_STEP - 1), None);
    let line = one_id_line("podvm", "/etc/subuid has no line of runner or 1001");
    assert_eq!(line, "podvm: the user namespace maps one id: /etc/subuid has no line of runner or 1001");
    assert!(crate::ns_setup_step(NS_SUBID_STEP).is_some(), "a refusal of the tools is a setup step of the rung");
}

#[test]
fn the_subid_maps_keep_one_id_for_ids_outside_the_range() {
    // No file of this test names the range: the words of the cause.
    match rung_maps((70000, 70000), (1000, 1000)) {
        Ok(_) => panic!("ids past each range of a test host"),
        Err(why) => assert!(!why.is_empty()),
    }
}
