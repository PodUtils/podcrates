//! The list of node keys, from podssh's `serve/derp_tests.rs` and
//! `relay_serve/derp_keys.rs` (PodUtils/podssh@f88aedc9).

use super::*;

const A: &str = "nodekey:0101010101010101010101010101010101010101010101010101010101010101";
const DAY: Duration = Duration::from_secs(86_400);

/// A new empty directory of this test.
fn dir() -> PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-derp-keys").expect("a temp dir")
}

#[test]
fn a_list_takes_nodekey_lines_hex_comments_and_blanks() {
    let text = format!("# the two nodes\n{A}\n\n  {}  \r\n", "02".repeat(32));
    assert_eq!(parse_keys(&text).unwrap(), vec![Key([1; 32]), Key([2; 32])]);
    assert_eq!(parse_keys("").unwrap(), vec![]);
}

#[test]
fn a_line_that_is_no_key_is_named_and_admits_nobody() {
    let bads = ["nodekey:01".to_string(), "mkey:0101".to_string(), "zz".repeat(32), format!("{A}0")];
    for bad in &bads {
        let why = parse_keys(&format!("{A}\n{bad}\n")).expect_err(bad);
        assert!(why.starts_with("line 2: "), "{bad}: {why}");
    }
}

#[test]
fn a_member_s_ed25519_line_admits_the_derp_key_of_its_node_alone() {
    // Made-up seeds: a member, and a node that is not one.
    let member = pod_identity::Identity::from_seed(&[5u8; 32]);
    let stranger = pod_identity::Identity::from_seed(&[6u8; 32]);
    let text = format!("{} node://lab\n", member.public().openssh());
    let keys = parse_keys(&text).unwrap();
    assert_eq!(keys, vec![crate::Secret::of_node(&member).public()]);
    assert!(!keys.contains(&crate::Secret::of_node(&stranger).public()));
    // A line of the type with no key, and a key of small order, admit nobody.
    let weak = pod_identity::PublicKey([0u8; 32]).openssh();
    for bad in ["ssh-ed25519".to_string(), "ssh-ed25519 AAAA".to_string(), weak] {
        let why = parse_keys(&format!("{A}\n{bad}\n")).expect_err(&bad);
        assert_eq!(why, "line 2: not an Ed25519 key of a member", "{bad}");
    }
}

#[test]
fn a_file_that_cannot_be_read_admits_nobody() {
    let admission = Admission::File(PathBuf::from("/nonexistent/derp-keys"));
    let why = admission.admits(&Key([1; 32]), SystemTime::now()).expect_err("a missing file");
    assert!(why.starts_with("/nonexistent/derp-keys: "), "{why}");
    assert!(!admission.ready(SystemTime::now()));
}

#[test]
fn the_file_admits_its_keys_alone_and_a_key_added_without_a_restart() {
    let dir = dir();
    let path = dir.join("keys");
    std::fs::write(&path, format!("{A}\n")).unwrap();
    let admission = Admission::File(path.clone());
    let now = SystemTime::now();
    assert_eq!(admission.admits(&Key([1; 32]), now), Ok(true), "a listed key");
    assert_eq!(admission.admits(&Key([2; 32]), now), Ok(false), "a key that the file does not list");
    std::fs::write(&path, format!("{A}\n{}\n", "02".repeat(32))).unwrap();
    assert_eq!(admission.admits(&Key([2; 32]), now), Ok(true), "read again at each login");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_open_server_admits_each_key() {
    assert_eq!(Admission::Open.admits(&Key([1; 32]), SystemTime::now()), Ok(true));
    assert_eq!(Admission::Open.admits(&Key([0xfe; 32]), SystemTime::now()), Ok(true));
    assert!(Admission::Open.ready(SystemTime::now()));
}

#[test]
fn a_fetched_copy_admits_nobody_before_its_first_answer_and_past_its_grace() {
    let dir = dir();
    let file = dir.join("keys");
    let admission = Admission::Fetched { file: file.clone(), stale: 30 * DAY };
    let now = SystemTime::now();
    let why = admission.admits(&Key([1; 32]), now).expect_err("no copy yet");
    assert!(why.contains("no list of node keys was fetched yet"), "{why}");
    assert!(!admission.ready(now));
    std::fs::write(&file, format!("{A}\n")).unwrap();
    // The age is exact: a fine mtime after `now` would give 31 days less a tick.
    std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_modified(now).unwrap();
    assert_eq!(admission.admits(&Key([1; 32]), now), Ok(true));
    assert_eq!(admission.admits(&Key([2; 32]), now), Ok(false));
    assert!(admission.ready(now));
    // Within its 30 days the copy holds; a day past them it admits nobody.
    assert_eq!(admission.admits(&Key([1; 32]), now + 29 * DAY), Ok(true));
    let why = admission.admits(&Key([1; 32]), now + 31 * DAY).expect_err("a stale copy");
    assert!(why.contains("fetched 31 days ago, past its 30 days"), "{why}");
    assert!(!admission.ready(now + 31 * DAY));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_list_is_written_whole_over_the_copy_and_a_touch_makes_it_fresh() {
    let dir = dir();
    let file = dir.join("derp-keys");
    write_whole(&file, b"old\n").unwrap();
    write_whole(&file, b"new\n").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"new\n");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "no new file is left");
    let old = SystemTime::now() - 10 * DAY;
    std::fs::OpenOptions::new().write(true).open(&file).unwrap().set_modified(old).unwrap();
    assert!(copy_age(&file, SystemTime::now()).unwrap() >= 10 * DAY - Duration::from_secs(5));
    touch(&file).unwrap();
    assert!(copy_age(&file, SystemTime::now()).unwrap() < DAY);
    assert!(touch(&dir.join("none")).is_err(), "a touch makes no copy");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_file_of_node_keys_has_a_size_limit() {
    let dir = dir();
    let path = dir.join("keys");
    let mut text = vec![b'#'; 4 << 20];
    std::fs::write(&path, &text).unwrap();
    assert!(read_keys(&path).unwrap().is_empty());
    text.push(b'#');
    std::fs::write(&path, text).unwrap();
    let result = read_keys(&path);
    std::fs::remove_dir_all(dir).unwrap();
    assert!(result.is_err());
}
