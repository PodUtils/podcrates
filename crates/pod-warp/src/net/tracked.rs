//! Flow tracking and close-state bookkeeping for [`super::WarpNet`].

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_netstack::StackReset;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::oneshot;

/// The cause of the close of a session: the first cause stays.
#[derive(Clone)]
pub(super) struct Closed {
    pub(super) flag: Arc<AtomicBool>,
    pub(super) reason: Arc<Mutex<Option<String>>>,
    /// Active TCP flows currently open on this session.
    pub(super) open_flows: Arc<AtomicUsize>,
    /// Active TCP flows open at the moment the session first closed.
    pub(super) cut_flows: Arc<AtomicUsize>,
    /// The reset of each socket of the stack at the first cause.
    reset: StackReset,
}

impl Closed {
    pub(super) fn new(reset: StackReset) -> Closed {
        Closed {
            flag: Arc::default(),
            reason: Arc::default(),
            open_flows: Arc::default(),
            cut_flows: Arc::default(),
            reset,
        }
    }

    /// Mark the session closed for `why`. At the first cause, snapshot active
    /// flows before resetting each open stream and UDP socket of the stack
    /// (PodUtils/podnet issue 125).
    pub(super) fn mark(&self, why: String) {
        let mut slot = self.reason.lock().unwrap_or_else(|e| e.into_inner());
        let first = slot.is_none();
        if first {
            *slot = Some(why.clone());
            self.cut_flows.store(self.open_flows.load(Ordering::Acquire), Ordering::Release);
        }
        self.flag.store(true, Ordering::Relaxed);
        drop(slot);
        if first {
            self.reset.reset(closed_text(&why));
        }
    }
}

/// The longest wait of a send that failed for the end of the receive.
pub(super) const CAUSE_WAIT: Duration = Duration::from_millis(500);

/// Wait until the receive loop ended (`received` is dropped after its mark),
/// at most [`CAUSE_WAIT`]. One death of the connection ends both loops, and
/// only the receive gets its cause (a `1009` of the relay): a send that
/// fails says "no send capacity". So the send marks the session after it.
pub(super) async fn cause_of_receive(received: oneshot::Receiver<()>) {
    let _ = tokio::time::timeout(CAUSE_WAIT, received).await;
}

/// The text of an operation on a closed session.
pub(super) fn closed_text(why: &str) -> String {
    format!("the WARP session is closed: {why}")
}

/// Increments `active` on creation and decrements it on drop.
pub(super) struct TrackedStream<S> {
    inner: S,
    active: Arc<AtomicUsize>,
}

impl<S> TrackedStream<S> {
    pub(super) fn new(inner: S, active: Arc<AtomicUsize>) -> Self {
        active.fetch_add(1, Ordering::AcqRel);
        Self { inner, active }
    }
}

impl<S> Drop for TrackedStream<S> {
    fn drop(&mut self) {
        self.active.fetch_sub(1, Ordering::AcqRel);
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for TrackedStream<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for TrackedStream<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A send that fails first leaves the cause to the receive, and marks
    /// the session itself when the receive goes on.
    #[tokio::test(start_paused = true)]
    async fn a_failed_send_leaves_the_cause_to_the_receive() {
        for (receive_ends, want) in [(true, "1009 session byte cap"), (false, "a send failed")] {
            let config = pod_netstack::StackConfig::default();
            let stack = pod_netstack::NetStack::over_link(config);
            let closed = Closed::new(stack.resetter());
            let (done, received) = oneshot::channel::<()>();
            let receive = closed.clone();
            tokio::spawn(async move {
                let _done = done;
                match receive_ends {
                    true => tokio::time::sleep(CAUSE_WAIT / 2).await,
                    false => std::future::pending().await,
                }
                receive.mark("1009 session byte cap".into());
            });
            cause_of_receive(received).await;
            closed.mark("a send failed".into());
            assert_eq!(closed.reason.lock().unwrap().as_deref(), Some(want));
        }
    }
}
