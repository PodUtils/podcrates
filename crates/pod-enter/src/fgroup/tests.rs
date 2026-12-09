use super::*;

/// The fields of a stat line after the command: the state, the parent, the
/// group, the session, the terminal, the foreground group.
#[test]
fn tpgid_is_the_sixth_field_after_the_command() {
    assert_eq!(tpgid_of(b"42 (sh) S 1 42 42 34816 42 4194560 0"), Some(42));
    assert_eq!(tpgid_of(b"42 (sh) S 1 42 42 0 -1 4194560 0"), Some(-1));
}

/// The command can hold a space and a parenthesis: the fields start after
/// the last one.
#[test]
fn a_command_with_a_parenthesis_does_not_shift_the_fields() {
    assert_eq!(tpgid_of(b"7 (a) b (c d)) R 1 7 7 34816 77 0"), Some(77));
}

#[test]
fn a_short_or_bad_line_has_no_group() {
    for line in [&b""[..], b"1 (sh) S 1 1", b"1 (sh) S 1 1 1 0 x 0", b"1 sh S 1 1 1 0 5", b"1 (sh) S 1 1 1 0 - 0"] {
        assert_eq!(tpgid_of(line), None, "{:?}", String::from_utf8_lossy(line));
    }
}

/// The path of `/proc/PID/stat` is made with no allocation.
#[test]
fn the_decimal_of_a_pid_is_written_in_place() {
    for v in [0u64, 7, 10, 4_194_304, u64::MAX] {
        let mut buf = [0u8; 24];
        let at = put_decimal(&mut buf, 2, v);
        assert_eq!(std::str::from_utf8(&buf[2..at]).unwrap(), v.to_string());
    }
}

/// A process of this session reads the group of its own terminal, or finds
/// none; a pid that is not there gives none.
#[test]
fn the_group_of_this_process_is_a_positive_group_or_none() {
    let group = foreground_of(sys::getpid());
    assert!(group.is_none_or(|g| g > 0), "{group:?}");
    assert_eq!(foreground_of(i64::MAX), None);
    assert_eq!(foreground_of(-1), None);
}

/// The group of this process is never signalled: a payload with no terminal
/// of its own would give the sender's group.
#[test]
fn the_own_group_is_not_signalled() {
    if foreground_of(sys::getpid()) == Some(sys::getpgrp()) {
        assert!(!to_foreground(sys::getpid(), 0));
    }
}
