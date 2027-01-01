//! The watch of a target that takes no bytes: a write to it fails once the
//! target took no byte for a bound, so that a target that stands still does
//! not hold a slot.
//!
//! What counts is what the target acknowledged, and not what the send buffer
//! of this host took: a full buffer can take one more part from time to time
//! with no acknowledgement. Linux and Android tell the bytes of a socket that
//! the peer did not acknowledge ([`Up::queued`]). Where nothing tells them,
//! the bytes that the buffer takes count. The buffer is then tried at each
//! look, so that it is full soon.

use std::io;
use std::ops::Deref;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::task::{Context, Poll, ready};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time::{Instant, Sleep, sleep};

/// The longest time between two looks at a target that takes no bytes.
const LOOK: Duration = Duration::from_secs(1);

/// The stream of a target.
pub(crate) trait Up: AsyncRead + AsyncWrite + Send + Unpin {
    /// Write `bytes` with no wait, past what the runtime knows of the room.
    /// The kernel wakes a writer only when a large part of its buffer is
    /// free: a slow target can take bytes for minutes with no wake.
    fn push(&self, _bytes: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::WouldBlock.into())
    }

    /// The bytes that the stream took and that the target did not
    /// acknowledge, where the system tells them.
    fn queued(&self) -> Option<u64> {
        None
    }
}

impl Up for TcpStream {
    fn push(&self, bytes: &[u8]) -> io::Result<usize> {
        socket2::SockRef::from(self).send(bytes)
    }

    #[cfg(any(target_os = "linux", target_os = "android"))]
    fn queued(&self) -> Option<u64> {
        use std::os::fd::AsRawFd as _;
        let mut bytes: libc::c_int = 0;
        // SAFETY: the descriptor is open, and the call (SIOCOUTQ, with the
        // number of TIOCOUTQ) writes one int into `bytes`.
        let told = unsafe { libc::ioctl(self.as_raw_fd(), libc::TIOCOUTQ, &raw mut bytes) };
        if told == 0 { u64::try_from(bytes).ok() } else { None }
    }
}

/// What a [`Watched`] stream tells the other parts of its connection.
#[derive(Default)]
pub(crate) struct Held {
    /// Told at the failure.
    pub(crate) stalled: Notify,
    waits: AtomicBool,
    /// The waits that began.
    waited: AtomicU64,
}

impl Held {
    /// Whether a write waits for the target now: the client is not read then.
    pub(crate) fn waits(&self) -> bool {
        self.waits.load(Ordering::Relaxed)
    }

    /// The count of the waits that began: it tells one that ended already.
    pub(crate) fn waited(&self) -> u64 {
        self.waited.load(Ordering::Relaxed)
    }
}

/// A target that did not take the bytes of a write at once.
struct Wait {
    /// The last time that the target took a byte, or the start of the wait.
    since: Instant,
    /// The bytes that the target had acknowledged at the last look.
    acked: Option<u64>,
    /// The time of the next look.
    look: Pin<Box<Sleep>>,
}

/// The stream `up`, whose write fails with `TimedOut` once `up` took no byte
/// for `limit`. A write that does not wait makes no system call of its own.
pub(crate) struct Watched<I, H> {
    up: I,
    limit: Duration,
    /// The bytes that `up` took.
    sent: u64,
    /// It outlives a write that `up` took in a part, until the target
    /// acknowledges a byte.
    wait: Option<Wait>,
    /// Shared with the other parts of the connection.
    held: H,
}

impl<I: Up, H: Deref<Target = Held>> Watched<I, H> {
    pub(crate) fn new(up: I, limit: Duration, held: H) -> Watched<I, H> {
        Watched { up, limit, sent: 0, wait: None, held }
    }

    /// `up` ended a write with no push. A wait ends with it, unless the
    /// target acknowledged nothing since the last look.
    fn ended(&mut self, done: io::Result<usize>) -> Poll<io::Result<usize>> {
        self.took(&done);
        if let Some(wait) = &self.wait {
            let acked = self.up.queued().map(|queued| self.sent.saturating_sub(queued));
            if wait.acked.is_none() || acked.is_none() || acked > wait.acked {
                self.wait = None;
            }
        }
        Poll::Ready(done)
    }

    /// Count the bytes of a write that ended.
    fn took(&mut self, done: &io::Result<usize>) {
        self.held.waits.store(false, Ordering::Relaxed);
        self.sent += done.as_ref().map_or(0, |bytes| *bytes as u64);
    }

    /// The target took nothing for the limit.
    fn stalled(&mut self) -> Poll<io::Result<usize>> {
        self.held.waits.store(false, Ordering::Relaxed);
        self.held.stalled.notify_one();
        Poll::Ready(Err(io::Error::new(io::ErrorKind::TimedOut, words(self.limit))))
    }
}

/// The words of the failure.
pub(crate) fn words(limit: Duration) -> String {
    format!("the target took no bytes for {} s", limit.as_secs())
}

impl<I: Up, H: Deref<Target = Held> + Unpin> AsyncRead for Watched<I, H> {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_read(cx, buf)
    }
}

impl<I: Up, H: Deref<Target = Held> + Unpin> AsyncWrite for Watched<I, H> {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let this = self.get_mut();
        if let Poll::Ready(done) = Pin::new(&mut this.up).poll_write(cx, bytes) {
            return this.ended(done);
        }
        if !this.held.waits.swap(true, Ordering::Relaxed) {
            this.held.waited.fetch_add(1, Ordering::Relaxed);
        }
        let every = (this.limit / 8).min(LOOK);
        loop {
            let start = || Wait { since: Instant::now(), acked: None, look: Box::pin(sleep(every)) };
            let wait = this.wait.get_or_insert_with(start);
            ready!(wait.look.as_mut().poll(cx));
            let now = Instant::now();
            // This program itself stood still, as on a machine that was paused:
            // the target could not be seen.
            if now.duration_since(wait.look.deadline()) >= (this.limit / 4).max(LOOK * 2) {
                wait.since = now;
            }
            wait.look.as_mut().reset(now + every);
            let queued = this.up.queued();
            let acked = queued.map(|queued| this.sent.saturating_sub(queued));
            // With none queued, the target has all that this host sent: the
            // bytes that wait are in the memory of this program alone.
            if acked.is_some() && (queued == Some(0) || wait.acked.is_none() || acked > wait.acked) {
                wait.since = now;
            }
            wait.acked = acked;
            let over = now.duration_since(wait.since) >= this.limit;
            if over && acked.is_some() {
                return this.stalled();
            }
            match this.up.push(bytes) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock && over => return this.stalled(),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                done => {
                    if acked.is_none() {
                        wait.since = now;
                    }
                    this.took(&done);
                    return Poll::Ready(done);
                }
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_flush(cx)
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.get_mut().up).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[path = "stall_tests.rs"]
mod tests;
