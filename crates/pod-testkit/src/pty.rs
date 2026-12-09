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
        if libc::grantpt(m) != 0 || libc::unlockpt(m) != 0 || slave_name(m, &mut name) != 0 {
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

/// The path of the slave into `name` (128 bytes): 0, or -1 with errno set.
/// macOS has no `ptsname_r`; its `TIOCPTYGNAME` gives the path in a buffer.
///
/// # Safety
/// `m` is a descriptor of a pty master.
#[cfg(target_vendor = "apple")]
unsafe fn slave_name(m: libc::c_int, name: &mut [libc::c_char; 128]) -> libc::c_int {
    // SAFETY: the request fills a buffer of 128 bytes, which `name` is.
    unsafe { libc::ioctl(m, libc::TIOCPTYGNAME as _, name.as_mut_ptr()) }
}

/// The path of the slave into `name`: 0, or the error number that `ptsname_r` gives.
///
/// # Safety
/// `m` is a descriptor of a pty master.
#[cfg(not(target_vendor = "apple"))]
unsafe fn slave_name(m: libc::c_int, name: &mut [libc::c_char; 128]) -> libc::c_int {
    // SAFETY: `name` is a buffer of the length that is passed.
    unsafe { libc::ptsname_r(m, name.as_mut_ptr(), name.len()) }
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
