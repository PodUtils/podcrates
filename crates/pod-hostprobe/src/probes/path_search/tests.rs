use super::*;
use std::collections::HashMap;

fn denied() -> io::Error {
    io::Error::from_raw_os_error(13)
}

fn missing() -> io::Error {
    io::Error::from_raw_os_error(2)
}

/// A fake file system: the path maps to its answer; any other path is absent.
fn fake(table: &[(&str, Stat)]) -> impl Fn(&Path) -> Stat + use<> {
    let map: HashMap<PathBuf, (bool, u32, bool)> = table
        .iter()
        .map(|(p, s)| match s {
            Ok((f, m)) => (PathBuf::from(p), (*f, *m, false)),
            Err(_) => (PathBuf::from(p), (false, 0, true)),
        })
        .collect();
    move |p| match map.get(p) {
        Some((_, _, true)) => Err(denied()),
        Some((f, m, false)) => Ok((*f, *m)),
        None => Err(missing()),
    }
}

fn os(s: &str) -> Option<&OsStr> {
    Some(OsStr::new(s))
}

#[test]
fn a_present_executable_is_found_in_the_first_directory_that_holds_it() {
    let stat = fake(&[("/a/qemu", Ok((true, 0o755))), ("/b/qemu", Ok((true, 0o755)))]);
    assert_eq!(search_with("qemu", os("/x:/a:/b"), stat), Search::Found("/a/qemu".into()));
}

#[test]
fn an_absent_emulator_with_no_refusal_lists_no_directory() {
    let stat = fake(&[]);
    assert_eq!(search_with("qemu", os("/a:/b"), stat), Search::Absent { refused: vec![] });
}

#[test]
fn a_directory_that_refuses_the_search_and_holds_no_file_is_named() {
    let stat = fake(&[("/closed/qemu", Err(denied()))]);
    let got = search_with("qemu", os("/a:/closed:/b"), stat);
    assert_eq!(got, Search::Absent { refused: vec!["/closed".into()] });
}

#[test]
fn a_found_file_wins_over_a_directory_that_refused() {
    let stat = fake(&[("/closed/qemu", Err(denied())), ("/b/qemu", Ok((true, 0o755)))]);
    assert_eq!(search_with("qemu", os("/closed:/b"), stat), Search::Found("/b/qemu".into()));
}

#[test]
fn a_file_with_no_execute_bit_is_found_so_the_spawn_gives_the_denial() {
    let stat = fake(&[("/a/qemu", Ok((true, 0o644)))]);
    assert_eq!(search_with("qemu", os("/a"), stat), Search::Found("/a/qemu".into()));
}

#[test]
fn an_executable_later_in_the_path_wins_over_a_file_with_no_execute_bit() {
    let stat = fake(&[("/a/qemu", Ok((true, 0o644))), ("/b/qemu", Ok((true, 0o755)))]);
    assert_eq!(search_with("qemu", os("/a:/b"), stat), Search::Found("/b/qemu".into()));
}

#[test]
fn a_directory_of_the_name_is_not_a_file() {
    let stat = fake(&[("/a/qemu", Ok((false, 0o755)))]);
    assert_eq!(search_with("qemu", os("/a"), stat), Search::Absent { refused: vec![] });
}

#[test]
fn an_empty_path_entry_is_the_working_directory_and_an_unset_path_is_the_default() {
    let stat = fake(&[("./qemu", Ok((true, 0o755)))]);
    assert_eq!(search_with("qemu", os(":/a"), stat), Search::Found("./qemu".into()));
    let stat = fake(&[("/usr/bin/qemu", Ok((true, 0o755)))]);
    assert_eq!(search_with("qemu", None, stat), Search::Found("/usr/bin/qemu".into()));
}

#[test]
fn the_real_search_finds_a_file_and_misses_an_absent_name() {
    let dir = std::env::temp_dir().join(format!("hostprobe-pathsearch-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a temp dir");
    let file = dir.join("prog");
    std::fs::write(&file, "x").expect("a file");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).expect("mode");
    assert_eq!(search("prog", Some(dir.as_os_str())), Search::Found(file));
    assert_eq!(search("none", Some(dir.as_os_str())), Search::Absent { refused: vec![] });
    let _ = std::fs::remove_dir_all(&dir);
}
