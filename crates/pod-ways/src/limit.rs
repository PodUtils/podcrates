//! The allowance belongs to the road across each link of this session.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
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

struct Limited {
    io: BoxedIo,
    allowance: Allowance,
    read_notice: BoxFuture<'static, ()>,
    write_notice: BoxFuture<'static, ()>,
}

enum Allowance {
    Session(Arc<Entry>),
    Check(Arc<Budget>),
}

impl Allowance {
    fn budget(&self) -> &Budget {
        match self {
            Self::Session(entry) => entry.budget.as_ref().unwrap(),
            Self::Check(budget) => budget,
        }
    }

    fn wrap(self, io: BoxedIo) -> BoxedIo {
        let budget = self.budget();
        Box::new(Limited { read_notice: budget.notice(), write_notice: budget.notice(), io, allowance: self })
    }
}

pub(crate) fn wrap(io: BoxedIo, entry: Arc<Entry>) -> BoxedIo {
    if entry.budget.is_some() { Allowance::Session(entry).wrap(io) } else { io }
}

pub(crate) fn check(io: BoxedIo, budget: Arc<Budget>) -> BoxedIo {
    Allowance::Check(budget).wrap(io)
}

impl Budget {
    fn transfer(
        &self,
        allowance: &Allowance,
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
            if let Allowance::Session(entry) = allowance {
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
        if this.allowance.budget().spent() || this.read_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(reached()));
        }
        let n = ready!(this.allowance.budget().transfer(&this.allowance, |left| {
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
        if this.allowance.budget().spent() || this.write_notice.as_mut().poll(cx).is_ready() {
            return Poll::Ready(Err(reached()));
        }
        this.allowance
            .budget()
            .transfer(&this.allowance, |left| Pin::new(&mut this.io).poll_write(cx, &bytes[..left.min(bytes.len())]))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.io).poll_shutdown(cx)
    }
}
