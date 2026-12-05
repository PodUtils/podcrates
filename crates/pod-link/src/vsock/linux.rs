//! The vsock stream of Linux: `socket(AF_VSOCK)`, a non-blocking connect
//! and the reads and writes under the `AsyncFd` of tokio.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use tokio::io::unix::AsyncFd;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::VsockAddr;

/// The class of an error of the kernel: the family or the transport that
/// is not there is `Unsupported` or `Unavailable`, not a failure of the
/// peer; else the class of the kind of the error.
pub(super) fn failure(step: String, e: io::Error) -> Failure {
    let class = match e.raw_os_error() {
        Some(libc::EAFNOSUPPORT | libc::EPROTONOSUPPORT | libc::ESOCKTNOSUPPORT) => Class::Unsupported,
        // No transport reaches the CID (`ENODEV`), or no route to it.
        Some(libc::ENODEV | libc::EHOSTUNREACH | libc::ENETUNREACH) => Class::Unavailable,
        _ => return Failure::io(Stage::Connect, step, e),
    };
    Failure::caused(Stage::Connect, class, step, e)
}

/// A connected vsock stream. Its write half closes alone with `shutdown`;
/// the descriptor closes when the stream, or each of its halves, drops.
#[derive(Debug)]
pub struct VsockStream(Arc<AsyncFd<OwnedFd>>);

/// The read half of a [`VsockStream`].
#[derive(Debug)]
pub struct ReadHalf(Arc<AsyncFd<OwnedFd>>);

/// The write half of a [`VsockStream`]; its shutdown is the half-close of
/// the stream, as with TCP.
#[derive(Debug)]
pub struct WriteHalf(Arc<AsyncFd<OwnedFd>>);

impl VsockStream {
    /// The two halves, each owned, for the two sides of a forward.
    pub fn into_split(self) -> (ReadHalf, WriteHalf) {
        (ReadHalf(self.0.clone()), WriteHalf(self.0))
    }
}

/// A new socket of a vsock stream, non-blocking and closed on exec.
fn socket() -> io::Result<OwnedFd> {
    let kind = libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK;
    // SAFETY: socket(2) with constant arguments; the descriptor is owned below.
    let fd = unsafe { libc::socket(libc::AF_VSOCK, kind, 0) };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new descriptor that nothing else owns.
    Ok(unsafe { OwnedFd::from_raw_fd(fd) })
}

pub(super) fn probe() -> Result<(), Failure> {
    socket().map(drop).map_err(|e| failure("a socket of the family AF_VSOCK".into(), e))
}

/// The error that the socket keeps: the result of its connect.
fn kept_error(fd: RawFd) -> io::Result<i32> {
    let mut err: libc::c_int = 0;
    let mut len = size_of::<libc::c_int>() as libc::socklen_t;
    // SAFETY: getsockopt writes one int, of the size in `len`, into `err`.
    let rc = unsafe { libc::getsockopt(fd, libc::SOL_SOCKET, libc::SO_ERROR, (&raw mut err).cast(), &mut len) };
    if rc != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(err)
}

/// The `sockaddr_vm` of `addr`.
pub(super) fn sockaddr(addr: VsockAddr) -> libc::sockaddr_vm {
    // SAFETY: an all-zero sockaddr_vm is valid, and its padding must be zero.
    let mut sa: libc::sockaddr_vm = unsafe { std::mem::zeroed() };
    sa.svm_family = libc::AF_VSOCK as libc::sa_family_t;
    sa.svm_cid = addr.cid;
    sa.svm_port = addr.port;
    sa
}

pub(super) async fn connect(addr: VsockAddr, limit: Duration) -> Result<VsockStream, Failure> {
    let step = format!("the connect to {addr}");
    let fd = socket().map_err(|e| failure("a socket of the family AF_VSOCK".into(), e))?;
    let sa = sockaddr(addr);
    let size = size_of::<libc::sockaddr_vm>() as libc::socklen_t;
    // SAFETY: `sa` is a sockaddr_vm of `size` bytes, alive for the call.
    let rc = unsafe { libc::connect(fd.as_raw_fd(), (&raw const sa).cast(), size) };
    let pending = rc != 0;
    if pending {
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::EINPROGRESS) {
            return Err(failure(step, e));
        }
    }
    // SAFETY: the AsyncFd owns the descriptor, which stays open and the
    // same until the AsyncFd drops it.
    let fd = unsafe { AsyncFd::register(fd) }.map_err(|e| failure(step.clone(), e.into_parts().1))?;
    if pending {
        // The kernel ends a connect that no peer answers by its own limit;
        // this one holds where the caller's limit is shorter.
        let Ok(ready) = tokio::time::timeout(limit, fd.writable()).await else {
            let why = format!("no answer within {} ms", limit.as_millis());
            return Err(Failure::caused(
                Stage::Connect,
                Class::Timeout,
                step,
                io::Error::new(io::ErrorKind::TimedOut, why),
            ));
        };
        drop(ready.map_err(|e| failure(step.clone(), e))?);
        match kept_error(fd.get_ref().as_raw_fd()) {
            Ok(0) => {}
            Ok(code) => return Err(failure(step, io::Error::from_raw_os_error(code))),
            Err(e) => return Err(failure(step, e)),
        }
    }
    Ok(VsockStream(Arc::new(fd)))
}

fn poll_read(fd: &AsyncFd<OwnedFd>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
    loop {
        let mut guard = ready!(fd.poll_read_ready(cx))?;
        let unfilled = buf.initialize_unfilled();
        let read = guard.try_io(|fd| {
            // SAFETY: read into the initialized part of the buffer.
            let n = unsafe { libc::read(fd.as_raw_fd(), unfilled.as_mut_ptr().cast(), unfilled.len()) };
            if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
        });
        match read {
            Ok(Ok(n)) => {
                buf.advance(n);
                return Poll::Ready(Ok(()));
            }
            Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
            Ok(Err(e)) => return Poll::Ready(Err(e)),
            // Not ready after all: the guard cleared the readiness.
            Err(_would_block) => continue,
        }
    }
}

fn poll_write(fd: &AsyncFd<OwnedFd>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
    loop {
        let mut guard = ready!(fd.poll_write_ready(cx))?;
        let written = guard.try_io(|fd| {
            // SAFETY: send from the caller's bytes. MSG_NOSIGNAL: a gone peer
            // is an error, never SIGPIPE.
            let n = unsafe { libc::send(fd.as_raw_fd(), data.as_ptr().cast(), data.len(), libc::MSG_NOSIGNAL) };
            if n < 0 { Err(io::Error::last_os_error()) } else { Ok(n as usize) }
        });
        match written {
            Ok(Ok(n)) => return Poll::Ready(Ok(n)),
            Ok(Err(e)) if e.kind() == io::ErrorKind::Interrupted => continue,
            Ok(Err(e)) => return Poll::Ready(Err(e)),
            Err(_would_block) => continue,
        }
    }
}

/// The half-close: the peer reads its end, and its answer still comes. A
/// stream that the peer ended is closed already (`ENOTCONN`).
fn shutdown_write(fd: &AsyncFd<OwnedFd>) -> Poll<io::Result<()>> {
    // SAFETY: shutdown(2) on a descriptor that the stream owns.
    if unsafe { libc::shutdown(fd.get_ref().as_raw_fd(), libc::SHUT_WR) } != 0 {
        let e = io::Error::last_os_error();
        if e.raw_os_error() != Some(libc::ENOTCONN) {
            return Poll::Ready(Err(e));
        }
    }
    Poll::Ready(Ok(()))
}

impl AsyncRead for VsockStream {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        poll_read(&self.0, cx, buf)
    }
}

impl AsyncRead for ReadHalf {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        poll_read(&self.0, cx, buf)
    }
}

impl AsyncWrite for VsockStream {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        poll_write(&self.0, cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        shutdown_write(&self.0)
    }
}

impl AsyncWrite for WriteHalf {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<io::Result<usize>> {
        poll_write(&self.0, cx, data)
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        shutdown_write(&self.0)
    }
}
