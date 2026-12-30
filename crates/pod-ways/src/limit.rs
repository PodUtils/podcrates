//! The allowance belongs to the road across each link of this session.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, ready};

use pod_core::{BoxFuture, BoxedIo};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::watch;

use crate::health::{Entry, lock};
use crate::{Cause, Miss};

pub(crate) struct Budget {
    left: Mutex<u64>,
    spent: watch::Sender<bool>,
}

impl Budget {
    pub fn new(bytes: u64) -> Self {
        Self { left: Mutex::new(bytes), spent: watch::channel(bytes == 0).0 }
    }

    pub fn spent(&self) -> bool {
        *self.spent.borrow()
    }

    fn notice(&self) -> BoxFuture<'static, ()> {
        let mut rx = self.spent.subscribe();
        Box::pin(async move {
            let _ = rx.wait_for(|spent| *spent).await;
        })
    }
}

pub(crate) fn retire(entry: &Entry) {
    let why = Miss::Over(Cause::Config, "The road reached its byte limit.".into());
    let mut health = entry.health();
    health.failure = Some(why);
    entry.emit("way.limit", &health);
}

struct Limited {
    io: BoxedIo,
    entry: Arc<Entry>,
    read_notice: BoxFuture<'static, ()>,
    write_notice: BoxFuture<'static, ()>,
}

pub(crate) fn wrap(io: BoxedIo, entry: Arc<Entry>) -> BoxedIo {
    let Some(budget) = &entry.budget else { return io };
    Box::new(Limited { read_notice: budget.notice(), write_notice: budget.notice(), io, entry })
}

impl Budget {
    fn transfer(&self, entry: &Entry, poll: impl FnOnce(usize) -> Poll<io::Result<usize>>) -> Poll<io::Result<usize>> {
        // Hold the allowance only for one nonblocking poll. Concurrent links share it.
        let mut left = lock(&self.left);
        if *left == 0 {
            return Poll::Ready(Err(io::Error::new(
                io::ErrorKind::ConnectionAborted,
                "The road reached its byte limit.",
            )));
        }
        let n = ready!(poll(usize::try_from(*left).unwrap_or(usize::MAX)))?;
        *left -= n as u64;
        if *left == 0 {
            self.spent.send_replace(true);
            drop(left);
            retire(entry);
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
        if this.entry.spent() || this.read_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        let n = ready!(this.entry.budget.as_ref().unwrap().transfer(&this.entry, |left| {
            let room = buf.remaining().min(left);
            let mut chunk = ReadBuf::new(buf.initialize_unfilled_to(room));
            ready!(Pin::new(&mut this.io).poll_read(cx, &mut chunk))?;
            Poll::Ready(Ok(chunk.filled().len()))
        }))?;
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
        if this.entry.spent() || this.write_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(io::ErrorKind::ConnectionAborted.into()));
        }
        this.entry
            .budget
            .as_ref()
            .unwrap()
            .transfer(&this.entry, |left| Pin::new(&mut this.io).poll_write(cx, &bytes[..left.min(bytes.len())]))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
