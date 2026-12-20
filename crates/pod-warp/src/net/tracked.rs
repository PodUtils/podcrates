//! Flow tracking and close-state bookkeeping for [`super::WarpNet`].

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use pod_netstack::StackReset;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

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
