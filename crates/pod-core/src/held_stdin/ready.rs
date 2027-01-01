use std::fs::File;
use std::io::{self, IsTerminal, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileTypeExt;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use tokio::io::{Interest, ReadBuf, unix::AsyncFd};

enum Method {
    #[cfg(target_os = "linux")]
    Pipe {
        nonblocking: bool,
        scratch: Option<(io::PipeReader, io::PipeWriter)>,
    },
    Nonblocking,
    Socket,
    CheckReady,
}

pub(super) struct ReadyFile {
    fd: AsyncFd<Arc<File>>,
    method: Method,
}

impl ReadyFile {
    pub(super) fn open(file: &Arc<File>) -> io::Result<Option<Self>> {
        let meta = file.metadata()?;
        let ty = meta.file_type();
        if !(ty.is_fifo() || ty.is_socket() || file.is_terminal()) {
            return Ok(None);
        }
        let owned = file.clone();
        #[cfg(target_os = "linux")]
        let owned = if ty.is_fifo() {
            use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
            // dup shares O_NONBLOCK. A separate description leaves the caller's flags alone.
            let path = format!("/proc/self/fd/{}", file.as_raw_fd());
            File::options()
                .read(true)
                .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
                .open(path)
                .ok()
                .filter(|f| f.metadata().is_ok_and(|m| m.dev() == meta.dev() && m.ino() == meta.ino()))
                .map(Arc::new)
                .unwrap_or(owned)
        } else {
            owned
        };
        let flags = unsafe { libc::fcntl(owned.as_raw_fd(), libc::F_GETFL) };
        let method = if ty.is_socket() {
            Method::Socket
        } else if flags >= 0 && flags & libc::O_NONBLOCK != 0 {
            Method::Nonblocking
        } else {
            Method::CheckReady
        };
        #[cfg(target_os = "linux")]
        let method = if ty.is_fifo() {
            Method::Pipe { nonblocking: matches!(method, Method::Nonblocking), scratch: None }
        } else {
            method
        };
        // SAFETY: the registered Arc owns this descriptor until deregistration.
        let fd = unsafe { AsyncFd::register_with_interest(owned, Interest::READABLE) }?;
        Ok(Some(Self { fd, method }))
    }

    pub(super) fn poll(&mut self, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<usize>> {
        let budget = ready!(tokio::task::coop::poll_proceed(cx));
        let file = self.fd.get_ref().as_ref();
        let raw = file.as_raw_fd();
        loop {
            let mut guard = ready!(self.fd.poll_read_ready(cx))?;
            let bytes = buf.initialize_unfilled();
            let read = match &mut self.method {
                #[cfg(target_os = "linux")]
                Method::Pipe { nonblocking, scratch } => {
                    if *nonblocking && bytes.len() >= libc::PIPE_BUF {
                        (&*file).read(bytes)
                    } else {
                        // The writer can enable packet mode. A short read discards its tail.
                        if scratch.is_none() {
                            *scratch = Some(io::pipe()?);
                        }
                        let (reader, writer) = scratch.as_mut().unwrap();
                        let n = unsafe {
                            libc::splice(
                                raw,
                                std::ptr::null_mut(),
                                writer.as_raw_fd(),
                                std::ptr::null_mut(),
                                bytes.len(),
                                libc::SPLICE_F_NONBLOCK,
                            )
                        };
                        usize::try_from(n).map_err(|_| io::Error::last_os_error()).and_then(|n| {
                            reader.read_exact(&mut bytes[..n])?;
                            Ok(n)
                        })
                    }
                }
                Method::Socket => {
                    let n = unsafe { libc::recv(raw, bytes.as_mut_ptr().cast(), bytes.len(), libc::MSG_DONTWAIT) };
                    usize::try_from(n).map_err(|_| io::Error::last_os_error())
                }
                Method::CheckReady => {
                    // A prior read may have used the bytes behind this readiness event.
                    let mut poll = libc::pollfd { fd: raw, events: libc::POLLIN, revents: 0 };
                    match unsafe { libc::poll(&mut poll, 1, 0) } {
                        -1 => Err(io::Error::last_os_error()),
                        0 => Err(io::ErrorKind::WouldBlock.into()),
                        _ => (&*file).read(bytes),
                    }
                }
                Method::Nonblocking => (&*file).read(bytes),
            };
            match read {
                Ok(n) => {
                    budget.made_progress();
                    buf.advance(n);
                    return Poll::Ready(Ok(n));
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                    guard.clear_ready();
                }
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => return Poll::Ready(Err(e)),
            }
        }
    }
}
