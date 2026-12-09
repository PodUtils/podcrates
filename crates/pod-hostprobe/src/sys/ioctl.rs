//! `ioctl(2)` with a buffer of the caller: the row `netns wire` opens a TUN
//! with it.

use super::{Sysres, sys};

pub const SYS_IOCTL: i64 = nr!(ioctl, __NR_ioctl);

/// `ioctl(fd, request, arg)`, where the kernel reads and writes at most
/// `arg.len()` bytes of the argument.
pub fn ioctl(fd: i64, request: u64, arg: &mut [u8]) -> Sysres {
    // SAFETY: `arg` lives until the call returns; the request names a
    // struct that `arg` holds whole.
    unsafe { sys(SYS_IOCTL, [fd as u64, request, arg.as_mut_ptr() as u64, 0, 0, 0]) }
}
