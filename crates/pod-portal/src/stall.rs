//! The watch of a target that takes no bytes: a write to it that waits past
//! a bound fails, so that a target that stands still does not hold a slot.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time::{Sleep, sleep};

/// The stream of a target.
pub(crate) trait Up: AsyncRead + AsyncWrite + Send + Unpin {
    /// Write `bytes` with no wait, past what the runtime knows of the room.
    /// The kernel wakes a writer only when a large part of its buffer is
    /// free: a slow target can take bytes for minutes with no wake.
    fn push(&self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::WouldBlock.into())
    }
}

impl Up for TcpStream {
    fn push(&self, bytes: &[u8]) -> io::Result<usize> {
        socket2::SockRef::from(self).send(bytes)
    }
}

/// The stream `up`, whose write fails with `TimedOut` once `up` took no byte
/// for `limit`.
pub(crate) struct Watched<'a, I> {
    up: I,
    limit: Duration,
    /// The end of the wait of the write that waits now.
    wait: Option<Pin<Box<Sleep>>>,
    /// Told at the failure.
    stalled: &'a Notify,
}

impl<'a, I: Up> Watched<'a, I> {
    pub(crate) fn new(up: I, limit: Duration, stalled: &'a Notify) -> Watched<'a, I> {
        Watched { up, limit, wait: None, stalled }
    }
}

/// The words of the failure.
pub(crate) fn words(limit: Duration) -> String {
    format!("the target took no bytes for {} s", limit.as_secs())
}

impl<I: Up> AsyncRead for Watched<'_, I> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_read(cx, buf)
    }
}

impl<I: Up> AsyncWrite for Watched<'_, I> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if let Poll::Ready(done) = Pin::new(&mut this.up).poll_write(cx, bytes) {
            this.wait = None;
            return Poll::Ready(done);
        }
        let limit = this.limit;
        ready!(this.wait.get_or_insert_with(|| Box::pin(sleep(limit))).as_mut().poll(cx));
        this.wait = None;
        match this.up.push(bytes) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                this.stalled.notify_one();
                Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, words(limit))))
            }
            done => Poll::Ready(done),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_shutdown(cx)
    }
}
