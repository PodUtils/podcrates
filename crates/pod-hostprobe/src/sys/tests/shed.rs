//! The shed of the registered descriptors at a fork.

use super::*;

/// A second [`clone_fork`] keeps a descriptor whose number the first child
/// reused. The first child closed the registered number and holds its own
/// file at that number; a shed of the old slot in the grandchild closes that
/// file, and the writer of `ns_lock::by_fork` read `EBADF` from its pipe.
///
/// The child and the grandchild run only raw system calls on buffers that
/// exist: the test process has other threads.
#[test]
fn a_second_clone_fork_keeps_a_descriptor_that_the_child_reused() {
    let mut fds = [0i32; 2];
    pipe2(&mut fds, 0).expect("pipe2");
    let (r, w) = (fds[0] as i64, fds[1] as i64);
    assert!(close_in_children(w), "no free slot to register the fd of the test in");
    // SAFETY: a fork with no CLONE_VM; the child calls only raw system calls.
    let child = unsafe { clone_fork(SIGCHLD) };
    if matches!(child, Ok(0)) {
        // The first shed closed `w`. Give the number a new file.
        if read(w, &mut []).is_ok() {
            exit_group(3);
        }
        if dup2(r, w).is_err() {
            exit_group(4);
        }
        // SAFETY: as above.
        match unsafe { clone_fork(SIGCHLD) } {
            Ok(0) => exit_group(if read(w, &mut []).is_ok() { 0 } else { 1 }),
            Ok(pid) => {
                let mut status = 0i32;
                if wait4(pid, &mut status).is_err() || status & 0x7f != 0 {
                    exit_group(5);
                }
                exit_group((status >> 8) & 0xff)
            }
            Err(_) => exit_group(6),
        }
    }
    stop_closing_in_children(w);
    let _ = close(w);
    let _ = close(r);
    let pid = child.expect("clone_fork");
    let mut status = 0i32;
    wait4(pid, &mut status).expect("wait4 of the child");
    assert_eq!(status & 0x7f, 0, "the child ended by a signal: status {status:#x}");
    let code = (status >> 8) & 0xff;
    assert_ne!(code, 3, "the first fork did not shed the registered fd, so the test proves nothing");
    assert_eq!(code, 0, "the second fork closed the fd that the child reused at the registered number (exit {code})");
}
