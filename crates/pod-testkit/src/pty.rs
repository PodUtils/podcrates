//! A pty of the host for a test: the master, and the slave that a payload
//! takes as its terminal.

use std::fs::File;
use std::os::fd::{FromRawFd, OwnedFd};

use crate::host::skip_line;

/// The master and the slave of a new pty, or `None` with a skip line where
/// the host gives no pty. Neither one is the controlling terminal of the
/// test process (`O_NOCTTY`).
pub fn pair() -> Option<(File, File)> {
    // SAFETY: each call takes the descriptor that the call before gave, or
    // a buffer of the size that it names; `fail` closes the master.
    unsafe {
        let m = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        if m < 0 {
            skip_line(&format!("no pty here: {}", std::io::Error::last_os_error()));
            return None;
        }
        let master = OwnedFd::from_raw_fd(m);
        let mut name = [0 as libc::c_char; 128];
        if libc::grantpt(m) != 0 || libc::unlockpt(m) != 0 || libc::ptsname_r(m, name.as_mut_ptr(), name.len()) != 0 {
            skip_line(&format!("no pty here: {}", std::io::Error::last_os_error()));
            return None;
        }
        let s = libc::open(name.as_ptr(), libc::O_RDWR | libc::O_NOCTTY | libc::O_CLOEXEC);
        if s < 0 {
            skip_line(&format!("the slave of the pty does not open: {}", std::io::Error::last_os_error()));
            return None;
        }
        Some((File::from(master), File::from_raw_fd(s)))
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    /// A byte on the slave reads on the master with the line discipline.
    #[test]
    fn the_slave_writes_to_the_master() {
        let Some((mut master, mut slave)) = super::pair() else { return };
        slave.write_all(b"x").unwrap();
        let mut b = [0u8; 1];
        master.read_exact(&mut b).unwrap();
        assert_eq!(&b, b"x");
    }
}
