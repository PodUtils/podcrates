use super::*;

#[test]
fn the_word_of_the_dispatch_sysctl_is_its_value_or_its_absence() {
    use std::io::ErrorKind;
    let table: [(Result<&str, ErrorKind>, &str); 9] = [
        (Ok("0\n"), "0"),
        (Ok("1\n"), "1"),
        (Ok(" 1 "), "1"),
        (Ok("2\n"), "2"),
        (Ok(""), "unparsed"),
        (Ok("on\n"), "unparsed"),
        (Ok("-1\n"), "unparsed"),
        (Err(ErrorKind::NotFound), "absent"),
        (Err(ErrorKind::PermissionDenied), "unreadable"),
    ];
    for (read, want) in table {
        assert_eq!(sysctl_word(read), want, "{read:?}");
    }
    assert_eq!(sysctl_word(Ok(&"9".repeat(21))), "unparsed", "no number of 21 digits");
}

#[test]
fn the_dispatch_row_gives_the_errno_of_the_arm_and_the_sysctl() {
    let ok = outcome(Ok(()), Some(Ok(())), "1");
    assert_eq!((ok.verdict, ok.errno), (crate::verdict::Verdict::Ok, None));
    assert_eq!(ok.value("sysctl"), Some("1"));
    let denied = outcome(Err(sys::EPERM), None, "0");
    assert_eq!((denied.verdict, denied.errno), (crate::verdict::Verdict::Denied, Some(sys::EPERM)));
    assert_eq!(denied.value("sysctl"), Some("0"));
    let skip = outcome(Err(sys::EINVAL), None, "absent");
    assert_eq!((skip.verdict, skip.errno), (crate::verdict::Verdict::Skip, Some(sys::EINVAL)));
    assert_eq!(skip.value("sysctl"), Some("absent"));
    let stuck = outcome(Ok(()), Some(Err(sys::EPERM)), "1");
    assert_eq!(stuck.value("disarm"), Some("EPERM"), "{stuck:?}");
}

/// The body arms in this thread with a selector that lets each call
/// through, then disarms: the test goes on with no dispatch.
#[test]
fn the_dispatch_row_runs_on_this_host() {
    let o = p_syscall_user_dispatch();
    let word = sysctl_word(std::fs::read_to_string(SYSCTL).as_deref().map_err(std::io::Error::kind));
    assert_eq!(o.value("sysctl"), Some(word.as_str()), "{o:?}");
    assert_eq!(o.value("disarm"), None, "the disarm failed: {o:?}");
    match o.verdict {
        crate::verdict::Verdict::Ok => assert_eq!(o.errno, None),
        crate::verdict::Verdict::Denied => assert!(o.errno.is_some(), "{o:?}"),
        crate::verdict::Verdict::Skip => assert_eq!(o.errno, Some(sys::EINVAL), "{o:?}"),
    }
    if word == "0" {
        assert_eq!(o.errno, Some(sys::EPERM), "the sysctl 0 refuses each new arm: {o:?}");
    }
    // A call after the disarm returns as usual.
    assert!(sys::getpid() > 0);
}
