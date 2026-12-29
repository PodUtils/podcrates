//! The connect to a Unix socket at a path of any length, within a time.

use std::io::{Error, ErrorKind};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use super::alias;

/// A stream to the Unix socket at `path`, of any length, as
/// [`super::bind_staged`] makes it. A server that takes no connection has
/// a line of connects that is full after some of them, and `connect(2)` then
/// waits with no end: with `limit` it fails after that time, with `TimedOut`.
pub fn connect_unix(path: &Path, limit: Option<Duration>) -> std::io::Result<UnixStream> {
    connect_by(path, limit, &alias::auto())
}

/// [`connect_unix`] with the ways to a short path of `route`.
pub(super) fn connect_by(
    path: &Path,
    limit: Option<Duration>,
    route: &alias::Route<'_>,
) -> std::io::Result<UnixStream> {
    if path.as_os_str().len() <= super::SUN_PATH_MOST {
        return connect_short(path, limit);
    }
    let short = alias::to_socket(path, route, super::SUN_PATH_MOST)?;
    connect_short(&short.bind, limit)
}

/// [`connect_unix`] for a path that fits in `sun_path`.
fn connect_short(path: &Path, limit: Option<Duration>) -> std::io::Result<UnixStream> {
    let Some(limit) = limit else { return UnixStream::connect(path) };
    // SAFETY: a zeroed sockaddr_un is valid.
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    let bytes = path.as_os_str().as_bytes();
    if bytes.is_empty() || bytes.len() >= addr.sun_path.len() || bytes.contains(&0) {
        return Err(Error::new(ErrorKind::InvalidInput, "the path is not one of a Unix socket"));
    }
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    addr.sun_path.iter_mut().zip(bytes).for_each(|(to, byte)| *to = *byte as libc::c_char);
    // SAFETY: socket(2) gives a new descriptor, which the stream then owns.
    let stream = unsafe {
        match libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) {
            -1 => return Err(Error::last_os_error()),
            fd => UnixStream::from_raw_fd(fd),
        }
    };
    // SAFETY: fcntl(2) with an integer over an open descriptor.
    if unsafe { libc::fcntl(stream.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } != 0 {
        return Err(Error::last_os_error());
    }
    // A connect waits as long as a send.
    stream.set_write_timeout(Some(limit.max(Duration::from_millis(1))))?;
    let size = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    // SAFETY: `addr` lives for the call and has `size` bytes. The path ends with a
    // NUL: the rest of the zeroed array.
    if unsafe { libc::connect(stream.as_raw_fd(), (&raw const addr).cast(), size) } != 0 {
        let e = Error::last_os_error();
        return Err(match e.kind() {
            ErrorKind::WouldBlock => Error::new(ErrorKind::TimedOut, "the server takes no connection"),
            _ => e,
        });
    }
    stream.set_write_timeout(None)?;
    Ok(stream)
}
