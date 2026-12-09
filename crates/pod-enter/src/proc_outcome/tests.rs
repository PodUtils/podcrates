use super::*;

/// Each form crosses the pipe message, with its errno.
#[test]
fn each_outcome_survives_the_message() {
    for o in [
        ProcOutcome::Fresh,
        ProcOutcome::Bound,
        ProcOutcome::NotMade,
        ProcOutcome::None(sys::EACCES),
        ProcOutcome::None(sys::EPERM),
        ProcOutcome::None(Errno(0x1234)),
    ] {
        assert_eq!(ProcOutcome::decode(&o.encode()), Some(o), "{o:?}");
    }
}

/// A short, long or unknown message is no outcome.
#[test]
fn a_bad_message_gives_no_outcome() {
    assert_eq!(ProcOutcome::decode(&[]), None);
    assert_eq!(ProcOutcome::decode(&[1, 0, 0]), None);
    assert_eq!(ProcOutcome::decode(&[1, 0, 0, 0, 0]), None);
    assert_eq!(ProcOutcome::decode(&[9, 0, 0, 0]), None);
}

/// The words of the outcomes are different.
#[test]
fn the_words_differ() {
    let w = [ProcOutcome::Fresh, ProcOutcome::Bound, ProcOutcome::None(sys::EPERM), ProcOutcome::NotMade];
    for (i, a) in w.iter().enumerate() {
        for b in &w[i + 1..] {
            assert_ne!(a.word(), b.word());
        }
    }
}

/// The pipe carries the outcome from the child side to the parent side,
/// and an empty pipe (a child that sent none) gives `None`.
#[test]
fn the_pipe_carries_the_outcome() {
    let mut p = [0i32; 2];
    sys::pipe2(&mut p, sys::O_CLOEXEC).unwrap();
    send(i64::from(p[1]), ProcOutcome::None(sys::EACCES));
    send(-1, ProcOutcome::Fresh);
    let _ = sys::close(i64::from(p[1]));
    assert_eq!(receive(i64::from(p[0]), true), Some(ProcOutcome::None(sys::EACCES)));
    sys::pipe2(&mut p, sys::O_CLOEXEC).unwrap();
    let _ = sys::close(i64::from(p[1]));
    assert_eq!(receive(i64::from(p[0]), true), None);
    sys::pipe2(&mut p, sys::O_CLOEXEC).unwrap();
    send(i64::from(p[1]), ProcOutcome::Bound);
    let _ = sys::close(i64::from(p[1]));
    assert_eq!(receive(i64::from(p[0]), false), None, "a failed run gives no outcome");
    assert_eq!(receive(-1, true), None);
}
