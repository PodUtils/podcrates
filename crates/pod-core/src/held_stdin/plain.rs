use super::Movement;
use std::fs::File;
use std::future::{Future, poll_fn};
use std::io;
#[cfg(unix)]
use std::io::Read;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, ready};
use tokio::io::ReadBuf;
use tokio::task::JoinHandle;

type ReadTask = JoinHandle<(Vec<u8>, io::Result<usize>)>;

#[derive(Default)]
pub(super) struct Reader {
    #[cfg(unix)]
    direct: Option<tokio::io::unix::AsyncFd<Arc<File>>>,
    #[cfg(unix)]
    checked: bool,
    #[cfg(windows)]
    active: Arc<super::system::Active>,
    task: Option<ReadTask>,
    bytes: Vec<u8>,
    at: usize,
}

impl Reader {
    // Keep the pending read in the reader when a select cancels its future.
    fn complete(&mut self, movement: &mut Movement, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let Some(task) = &mut self.task else {
            return Poll::Ready(Ok(()));
        };
        let result = ready!(Pin::new(task).poll(cx));
        self.task = None;
        let (mut bytes, n) = result?;
        let n = n?;
        movement.taken |= n != 0;
        bytes.truncate(n);
        self.bytes = bytes;
        self.at = 0;
        Poll::Ready(Ok(()))
    }

    pub(super) async fn settle(&mut self, movement: &mut Movement) {
        #[cfg(windows)]
        if let Some(task) = &self.task {
            task.abort();
            while !task.is_finished() && !self.active.cancel() {
                tokio::task::yield_now().await;
            }
        }
        let _ = poll_fn(|cx| self.complete(movement, cx)).await;
    }

    pub(super) fn poll(
        &mut self,
        file: &Arc<File>,
        movement: &mut Movement,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        #[cfg(unix)]
        {
            use std::io::IsTerminal;
            use std::os::fd::AsRawFd;
            use std::os::unix::fs::FileTypeExt;
            if !self.checked {
                let ty = file.metadata()?.file_type();
                if ty.is_fifo() || ty.is_socket() || file.is_terminal() {
                    // SAFETY: the registered Arc owns this descriptor until deregistration.
                    self.direct = Some(unsafe {
                        tokio::io::unix::AsyncFd::register_with_interest(file.clone(), tokio::io::Interest::READABLE)
                    }?);
                }
                self.checked = true;
            }
            if let Some(fd) = &self.direct {
                loop {
                    let mut guard = ready!(fd.poll_read_ready(cx))?;
                    // A previous read can leave stale readiness. Keep the caller's O_NONBLOCK flag intact.
                    let mut poll = libc::pollfd { fd: file.as_raw_fd(), events: libc::POLLIN, revents: 0 };
                    match unsafe { libc::poll(&mut poll, 1, 0) } {
                        -1 => {
                            let e = io::Error::last_os_error();
                            if e.kind() == io::ErrorKind::Interrupted {
                                continue;
                            }
                            return Poll::Ready(Err(e));
                        }
                        0 => {
                            guard.clear_ready();
                            continue;
                        }
                        _ => {}
                    }
                    match file.as_ref().read(buf.initialize_unfilled()) {
                        Ok(n) => {
                            movement.taken |= n != 0;
                            buf.advance(n);
                            return Poll::Ready(Ok(()));
                        }
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => guard.clear_ready(),
                        Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                        Err(e) => return Poll::Ready(Err(e)),
                    }
                }
            }
        }
        if self.bytes.len() == self.at {
            if self.task.is_none() {
                let file = file.clone();
                let mut bytes = std::mem::take(&mut self.bytes);
                self.at = 0;
                let len = buf.remaining().min(1024 * 1024);
                #[cfg(windows)]
                let active = self.active.clone();
                self.task = Some(tokio::task::spawn_blocking(move || {
                    bytes.resize(len, 0);
                    #[cfg(windows)]
                    let n = active.read(file, &mut bytes);
                    #[cfg(unix)]
                    let n = file.as_ref().read(&mut bytes);
                    (bytes, n)
                }));
            }
            ready!(self.complete(movement, cx))?;
        }
        let n = buf.remaining().min(self.bytes.len() - self.at);
        buf.put_slice(&self.bytes[self.at..self.at + n]);
        self.at += n;
        Poll::Ready(Ok(()))
    }
}
