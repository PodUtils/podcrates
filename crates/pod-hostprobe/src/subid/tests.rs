use super::*;

const R: fn(u32, u32) -> Option<Range> = |start, count| Some(Range { start, count });

/// The bytes of a file, the name and the uid of the caller, and the range
/// or words of the refusal.
type Case = (&'static [u8], Option<&'static str>, u32, Result<Option<Range>, &'static str>);

#[test]
fn the_subid_reader_finds_the_line_of_a_name_or_of_a_uid() {
    let table: [Case; 14] = [
        (b"runner:100000:65536\n", Some("runner"), 1001, Ok(R(100000, 65536))),
        (b"1001:100000:65536\n", Some("runner"), 1001, Ok(R(100000, 65536))),
        (b"1001:100000:65536\n", None, 1001, Ok(R(100000, 65536))),
        (b"other:1:2\nrunner:5:6\nrunner:7:8\n", Some("runner"), 1001, Ok(R(5, 6))),
        (b"# runner:1:2\n\n  \nrunner:3:4", Some("runner"), 1001, Ok(R(3, 4))),
        (b"runner:9:0\nrunner:10:20\n", Some("runner"), 1001, Ok(R(10, 20))),
        (b"other:1:2\n", Some("runner"), 1001, Ok(None)),
        (b"", Some("runner"), 1001, Ok(None)),
        (b"runner:1:2\n\xff:1:2\n", Some("runner"), 1001, Err("not UTF-8")),
        (b"runner:1\n", Some("runner"), 1001, Err("line 1: not NAME:START:COUNT")),
        (b"runner:1:2:3\n", Some("runner"), 1001, Err("not NAME:START:COUNT")),
        (b"runner:x:2\n", Some("runner"), 1001, Err("line 1: a start or a count")),
        (b"runner:+1:2\n", Some("runner"), 1001, Err("a start or a count")),
        (b"other:4294901760:65536\nrunner:1:2\n", Some("runner"), 1001, Err("line 1: the range goes past the last id")),
    ];
    for (bytes, name, id, want) in table {
        let got = find(bytes, name, id);
        match want {
            Ok(r) => assert_eq!(got, Ok(r), "{:?}", String::from_utf8_lossy(bytes)),
            Err(words) => {
                let e = got.expect_err(&format!("{:?} parsed", String::from_utf8_lossy(bytes)));
                assert!(e.contains(words), "{e}");
            }
        }
    }
    assert_eq!(find(b"runner:4294901759:65536\n", Some("runner"), 1), Ok(R(4294901759, 65536)), "the last range");
    assert!(find(b":1:2\n", Some("runner"), 1).unwrap_err().contains("no name"));
}

#[test]
fn the_subid_file_names_why_it_gives_no_range() {
    let d = std::env::temp_dir().join(format!("pod-hostprobe-subid-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("subuid");
    let p = f.to_str().unwrap();
    assert!(read(p, Some("runner"), 1001).unwrap_err().ends_with("is missing"));
    std::fs::write(&f, "other:1:2\n").unwrap();
    assert!(read(p, Some("runner"), 1001).unwrap_err().ends_with("has no line of runner or 1001"));
    std::fs::write(&f, "runner:1:x\n").unwrap();
    assert!(read(p, Some("runner"), 1001).unwrap_err().contains("is not used: line 1"));
    std::fs::write(&f, "runner:100000:65536\n").unwrap();
    assert_eq!(read(p, Some("runner"), 1001), Ok(Range { start: 100000, count: 65536 }));
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_subid_user_name_is_the_first_entry_of_the_uid() {
    let passwd = "#runner:x:1001:\n+nis:x:1001:\nroot:x:0:0::/root:/bin/sh\nrunner:x:1001:1001::/home/r:/bin/sh\nsecond:x:1001:\n";
    assert_eq!(user_name(passwd, 1001).as_deref(), Some("runner"));
    assert_eq!(user_name(passwd, 0).as_deref(), Some("root"));
    assert_eq!(user_name(passwd, 7), None);
    assert_eq!(user_name("bad name:x:7:\n:x:7:\n", 7), None);
}

#[test]
fn the_subid_tools_are_found_on_path_or_in_the_fixed_directories() {
    use std::os::unix::fs::PermissionsExt;
    let d = std::env::temp_dir().join(format!("pod-hostprobe-subid-tool-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("a")).unwrap();
    std::fs::create_dir_all(d.join("b")).unwrap();
    std::fs::write(d.join("a/newuidmap"), "").unwrap();
    std::fs::set_permissions(d.join("a/newuidmap"), std::fs::Permissions::from_mode(0o644)).unwrap();
    std::fs::write(d.join("b/newuidmap"), "").unwrap();
    std::fs::set_permissions(d.join("b/newuidmap"), std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::join_paths([d.join("a"), d.join("b"), PathBuf::from("relative")]).unwrap();
    assert_eq!(tool(NEWUIDMAP, Some(&path)), Some(d.join("b/newuidmap")), "the first file that runs");
    assert_eq!(tool(NEWGIDMAP, Some(&path)), None);
    // An empty PATH: the fixed directories, as the shell of the host has.
    let fixed = TOOL_DIRS.iter().map(|t| Path::new(t).join("sh")).find(|p| p.is_file());
    assert_eq!(tool("sh", Some(OsStr::new(""))), fixed);
    assert_eq!(tool("sh", None), fixed);
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn the_subid_reader_finds_the_line_of_root_by_uid_0_and_by_name() {
    let file = b"runner:100000:65536\nroot:1000000:1000000000\n";
    assert_eq!(find(file, Some("root"), 0), Ok(R(1000000, 1000000000)));
    assert_eq!(find(b"0:7:8\n", Some("root"), 0), Ok(R(7, 8)));
    assert_eq!(find(b"0:7:8\nroot:9:9\n", None, 0), Ok(R(7, 8)), "the first line");
    assert_eq!(find(b"runner:1:2\n", Some("root"), 0), Ok(None));
}

#[test]
fn a_subid_file_gives_a_word_for_each_lack() {
    let d = std::env::temp_dir().join(format!("pod-hostprobe-subid-word-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    let f = d.join("subuid");
    let p = f.to_str().unwrap();
    assert_eq!(word(p, Some("root"), 0), "missing");
    std::fs::write(&f, "runner:1:2\n").unwrap();
    assert_eq!(word(p, Some("root"), 0), "no line");
    std::fs::write(&f, "root:1:x\n").unwrap();
    assert_eq!(word(p, Some("root"), 0), "bad line");
    std::fs::write(&f, "root:1000000:1000000000\n").unwrap();
    assert_eq!(word(p, Some("root"), 0), "1000000:1000000000");
    std::fs::remove_file(&f).unwrap();
    std::fs::create_dir(&f).unwrap();
    assert_eq!(word(p, Some("root"), 0), "unreadable");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn a_map_tool_is_setuid_only_with_the_bit_and_the_owner_0() {
    assert_eq!(tool_state(0o104755, 0, false), "present+setuid");
    assert_eq!(tool_state(0o104755, 1000, false), "present");
    assert_eq!(tool_state(0o100755, 0, false), "present");
    assert_eq!(tool_state(0o100755, 0, true), "present+caps");
    assert_eq!(tool_state(0o104755, 0, true), "present+setuid");
}
