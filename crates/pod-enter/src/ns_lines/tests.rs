use super::*;

/// The bytes that `flush_to` wrote to a pipe.
fn flushed(l: &Lines) -> Vec<u8> {
    let mut fds = [0i32; 2];
    sys::pipe2(&mut fds, sys::O_CLOEXEC).unwrap();
    let (r, w) = (i64::from(fds[0]), i64::from(fds[1]));
    l.flush_to(w);
    let _ = sys::close(w);
    let mut out = Vec::new();
    let mut buf = [0u8; 512];
    while let Ok(n @ 1..) = sys::read(r, &mut buf) {
        out.extend_from_slice(&buf[..n as usize]);
    }
    let _ = sys::close(r);
    out
}

#[test]
fn the_pieces_wait_for_the_flush_and_go_once() {
    let l = Lines::new();
    l.put(b"a: no /proc: errno ");
    l.put(b"13");
    l.put(b"\n");
    assert_eq!(flushed(&l), b"a: no /proc: errno 13\n");
    assert_eq!(flushed(&l), b"", "the flush empties the buffer");
}

#[test]
fn a_buffer_that_is_never_flushed_writes_nothing() {
    let l = Lines::new();
    l.put(b"line\n");
    drop(l);
}

#[test]
fn a_piece_that_does_not_fit_is_dropped_whole() {
    let l = Lines::new();
    l.put(&[b'x'; SIZE - 2]);
    l.put(b"abc");
    l.put(b"yz");
    let out = flushed(&l);
    assert_eq!(out.len(), SIZE);
    assert!(out.ends_with(b"yz") && !out.contains(&b'a'));
}
