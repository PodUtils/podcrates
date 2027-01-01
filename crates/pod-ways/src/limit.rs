//! The allowance belongs to the road across each link of this session.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, ready};

use pod_core::{BoxFuture, BoxedIo};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

use crate::health::{Entry, lock};

/// Why a road with no bytes left carries nothing.
pub(crate) const REACHED: &str = "The road reached its byte limit.";

#[derive(Debug)]
struct Reached;

impl std::fmt::Display for Reached {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        out.write_str(REACHED)
    }
}

impl std::error::Error for Reached {}

pub(crate) fn is_reached(error: &io::Error) -> bool {
    error.get_ref().is_some_and(|inner| inner.is::<Reached>())
}

fn reached() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, Reached)
}

pub(crate) struct Budget {
    pub data: Arc<Allowance>,
    close: OnceLock<Arc<Allowance>>,
}

impl Budget {
    pub fn new(bytes: u64) -> Self {
        Self { data: Arc::new(Allowance::new(bytes)), close: OnceLock::new() }
    }

    fn reserve_close(&self, greeting: u64, open: usize, entry: &Entry) {
        self.close.get_or_init(|| {
            let mut left = lock(&self.data.left);
            let reserved = (*left).min(greeting.saturating_add(pod_session::byte_limit::CLOSE_BYTES));
            *left -= reserved;
            // A new ACCEPT has a tag, a session id and a public key.
            // A resume needs at least this much for PROOF and ACCEPT.
            const ACCEPT: usize =
                pod_session::record::HEADER + 1 + pod_session::secret::ID_LEN + pod_session::secret::KEY_LEN;
            if *left < open.saturating_add(ACCEPT) as u64 {
                // A partial ACCEPT leaves a target with no client to resume it.
                *left = 0;
            }
            if *left == 0 && !self.data.spent() {
                self.data.spent.send_replace(true);
                drop(left);
                entry.retire();
            }
            Arc::new(Allowance::new(reserved))
        });
    }
}

pub(crate) struct Allowance {
    left: Mutex<u64>,
    spent: watch::Sender<bool>,
}

impl Allowance {
    pub fn new(bytes: u64) -> Self {
        Self { left: Mutex::new(bytes), spent: watch::channel(bytes == 0).0 }
    }

    pub fn spent(&self) -> bool {
        *self.spent.borrow()
    }

    pub fn notice(&self) -> BoxFuture<'static, ()> {
        let mut rx = self.spent.subscribe();
        Box::pin(async move {
            let _ = rx.wait_for(|spent| *spent).await;
        })
    }
}

struct Limited {
    io: BoxedIo,
    greeting: Option<u64>,
    entry: Option<Arc<Entry>>,
    budget: Arc<Allowance>,
    read_notice: BoxFuture<'static, ()>,
    write_notice: BoxFuture<'static, ()>,
}

pub(crate) fn wrap(io: BoxedIo, entry: Arc<Entry>, capped: bool) -> BoxedIo {
    let Some(budget) = &entry.budget else { return io };
    limited(io, budget.data.clone(), Some(entry), capped.then_some(0))
}

/// The link of a check, inside the `budget` of all checks.
pub(crate) fn check(io: BoxedIo, budget: Arc<Allowance>) -> BoxedIo {
    limited(io, budget, None, None)
}

pub(crate) async fn closing(entry: &Entry) -> Option<BoxedIo> {
    let budget = entry.budget.as_ref()?.close.get()?;
    if budget.spent() || entry.busy().is_some() {
        return None;
    }
    let io = entry.road.link().await.ok()?;
    Some(limited(io, budget.clone(), None, None))
}

fn limited(io: BoxedIo, budget: Arc<Allowance>, entry: Option<Arc<Entry>>, greeting: Option<u64>) -> BoxedIo {
    Box::new(Limited { read_notice: budget.notice(), write_notice: budget.notice(), io, entry, budget, greeting })
}

impl Allowance {
    fn transfer(
        &self,
        entry: Option<&Entry>,
        poll: impl FnOnce(usize) -> Poll<io::Result<usize>>,
    ) -> Poll<io::Result<usize>> {
        // Hold the allowance only for one nonblocking poll. Concurrent links share it.
        let mut left = lock(&self.left);
        if *left == 0 {
            return Poll::Ready(Err(reached()));
        }
        let n = ready!(poll(usize::try_from(*left).unwrap_or(usize::MAX)))?;
        *left -= n as u64;
        if *left == 0 {
            self.spent.send_replace(true);
            drop(left);
            if let Some(entry) = entry {
                entry.retire();
            }
        }
        Poll::Ready(Ok(n))
    }
}

impl AsyncRead for Limited {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        if buf.remaining() == 0 {
            return Poll::Ready(Ok(()));
        }
        let this = self.get_mut();
        if this.budget.spent() || this.read_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(reached()));
        }
        let n = ready!(this.budget.transfer(this.entry.as_deref(), |left| {
            let room = buf.remaining().min(left);
            let mut chunk = ReadBuf::new(buf.initialize_unfilled_to(room));
            ready!(Pin::new(&mut this.io).poll_read(cx, &mut chunk))?;
            Poll::Ready(Ok(chunk.filled().len()))
        }))?;
        if let Some(size) = &mut this.greeting {
            *size += n as u64;
        }
        buf.advance(n);
        Poll::Ready(Ok(()))
    }
}

impl AsyncWrite for Limited {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        if bytes.is_empty() {
            return Poll::Ready(Ok(0));
        }
        let this = self.get_mut();
        // Keep the close inside the cap before the OPEN can create a target.
        if let Some(greeting) = this.greeting.take()
            && bytes.first() == Some(&pod_session::record::kind::OPEN)
            && let Some(entry) = &this.entry
            && let Some(budget) = &entry.budget
        {
            budget.reserve_close(greeting, bytes.len(), entry);
        }
        if this.budget.spent() || this.write_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(reached()));
        }
        this.budget.transfer(this.entry.as_deref(), |left| {
            Pin::new(&mut this.io).poll_write(cx, &bytes[..left.min(bytes.len())])
        })
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
