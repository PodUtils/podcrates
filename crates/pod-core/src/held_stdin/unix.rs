use super::{Capability, Movement, changed};
use std::fs::File;
use std::io;
#[cfg(target_os = "linux")]
use std::io::Read;
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::fs::{FileTypeExt, MetadataExt};

pub(super) fn stdin() -> io::Result<File> {
    // Duplicate by number so a closed stdin fails before we borrow it.
    let fd = unsafe { libc::fcntl(0, libc::F_DUPFD_CLOEXEC, 3) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { File::from_raw_fd(fd) })
}

pub(super) enum Look {
    Socket,
    #[cfg(target_os = "linux")]
    Pipe(std::io::PipeReader, std::io::PipeWriter),
}

pub(super) fn classify(file: &File, limit: usize) -> io::Result<(Capability, Option<Look>)> {
    #[cfg(not(target_os = "linux"))]
    let _ = limit;
    let meta = file.metadata()?;
    let kind = meta.file_type();
    if kind.is_file() {
        return Ok((Capability::SeekBack, None));
    }
    if kind.is_char_device() && std::fs::metadata("/dev/null").is_ok_and(|null| null.rdev() == meta.rdev()) {
        return Ok((Capability::Empty, None));
    }
    if kind.is_socket() {
        let mut ty = 0i32;
        let mut len = size_of_val(&ty) as libc::socklen_t;
        // Datagram reads can discard the tail of a message.
        if unsafe {
            libc::getsockopt(file.as_raw_fd(), libc::SOL_SOCKET, libc::SO_TYPE, (&raw mut ty).cast(), &mut len)
        } == 0
            && ty == libc::SOCK_STREAM
        {
            return Ok((Capability::Socket, Some(Look::Socket)));
        }
    }
    #[cfg(target_os = "linux")]
    if kind.is_fifo() {
        let (read, write) = std::io::pipe()?;
        // tee starts at the head on every call. More slots can expose a larger full prefix.
        let source = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPIPE_SZ) };
        let current = unsafe { libc::fcntl(write.as_raw_fd(), libc::F_GETPIPE_SZ) };
        let wanted = source.min(i32::try_from(limit).unwrap_or(i32::MAX));
        if wanted > current && current > 0 {
            unsafe { libc::fcntl(write.as_raw_fd(), libc::F_SETPIPE_SZ, wanted) };
        }
        let look = Look::Pipe(read, write);
        match look.peek(file, &mut [0]) {
            Ok(_) => return Ok((Capability::Pipe, Some(look))),
            Err(e)
                if matches!(
                    e.raw_os_error(),
                    Some(libc::ENOSYS | libc::EPERM | libc::EACCES | libc::EINVAL | libc::EOPNOTSUPP)
                ) => {}
            Err(e) => return Err(e),
        }
    }
    Ok((Capability::WaitForYes, None))
}

fn count(result: isize) -> io::Result<usize> {
    usize::try_from(result).map_err(|_| io::Error::last_os_error())
}

impl Look {
    pub(super) fn peek(&self, file: &File, buf: &mut [u8]) -> io::Result<(usize, bool)> {
        let fd = file.as_raw_fd();
        // Test hangup first. A concurrent final write must be in the snapshot below.
        let events = libc::POLLHUP;
        #[cfg(target_os = "linux")]
        let events = events | libc::POLLRDHUP;
        let mut poll = libc::pollfd { fd, events, revents: 0 };
        let closed = unsafe { libc::poll(&mut poll, 1, 0) } > 0 && poll.revents & events != 0;
        let result = match self {
            Self::Socket => count(unsafe {
                libc::recv(fd, buf.as_mut_ptr().cast(), buf.len(), libc::MSG_PEEK | libc::MSG_DONTWAIT)
            }),
            #[cfg(target_os = "linux")]
            Self::Pipe(read, write) => {
                let n = count(unsafe { libc::tee(fd, write.as_raw_fd(), buf.len(), libc::SPLICE_F_NONBLOCK) });
                match n {
                    Ok(n) => {
                        (&*read).read_exact(&mut buf[..n])?;
                        Ok(n)
                    }
                    Err(err) => Err(err),
                }
            }
        };
        match result {
            Ok(0) => Ok((0, true)),
            Ok(n) => {
                let mut queued = 0i32;
                let all =
                    closed && unsafe { libc::ioctl(fd, libc::FIONREAD, &raw mut queued) } == 0 && queued as usize == n;
                Ok((n, all))
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => Ok((0, false)),
            Err(e) => Err(e),
        }
    }

    pub(super) fn commit(&self, file: &File, prefix: &[u8], movement: &mut Movement) -> io::Result<()> {
        let mut copy = vec![0; prefix.len()];
        if self.peek(file, &mut copy)?.0 != prefix.len() || copy != prefix {
            return Err(changed());
        }
        let mut at = 0;
        while at < prefix.len() {
            let buf = &mut copy[at..];
            let result = match self {
                Self::Socket => count(unsafe {
                    libc::recv(file.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len(), libc::MSG_DONTWAIT)
                }),
                #[cfg(target_os = "linux")]
                Self::Pipe(read, write) => {
                    // SPLICE_F_NONBLOCK also protects this drain if a competing reader wins.
                    let n = count(unsafe {
                        libc::splice(
                            file.as_raw_fd(),
                            std::ptr::null_mut(),
                            write.as_raw_fd(),
                            std::ptr::null_mut(),
                            buf.len(),
                            libc::SPLICE_F_NONBLOCK,
                        )
                    });
                    if let Ok(n) = n {
                        movement.taken |= n != 0;
                        (&*read).read_exact(&mut buf[..n])?;
                    }
                    n
                }
            };
            let n = match result {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                result => result?,
            };
            movement.taken |= n != 0;
            if n == 0 || prefix[at..at + n] != buf[..n] {
                return Err(changed());
            }
            at += n;
        }
        Ok(())
    }
}
