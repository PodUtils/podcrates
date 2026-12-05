//! A FIFO with no writer at a path that a reader takes, and a time limit on
//! the read: an open in blocking mode of such a FIFO waits for ever, and the
//! test of a reader must fail, not hang.

use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;
use std::time::Duration;

/// Make a FIFO of mode 0600 at `path`.
pub fn make(path: &Path) {
    let name = std::ffi::CString::new(path.as_os_str().as_encoded_bytes()).expect("a path with no NUL");
    // SAFETY: mkfifo with a path that ends in NUL.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0, "mkfifo {}", path.display());
}

/// The value of `read`, which must come in 5 seconds. A read that waits
/// fails the test: an open of `fifo` for writing then frees the reader.
pub fn within<T: Send + 'static>(fifo: &Path, read: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(read());
    });
    match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(value) => value,
        Err(_) => {
            let _ = std::fs::OpenOptions::new().write(true).custom_flags(libc::O_NONBLOCK).open(fifo);
            panic!("the read of the FIFO {} with no writer waited", fifo.display());
        }
    }
}
