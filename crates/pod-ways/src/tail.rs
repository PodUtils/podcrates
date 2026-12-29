//! A link whose last bytes go out after its drop, and the wait for them.

use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};

use pod_core::BoxFuture;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::runtime::Handle;
use tokio::task::JoinSet;

use crate::health::lock;

/// What the dropped links of one road still do.
#[derive(Clone, Default)]
pub(crate) struct Tails(Arc<Mutex<JoinSet<()>>>);

impl Tails {
    /// `link`, given to `last` when it drops, with whether anything was written
    /// to it: the future ends once its last bytes went out.
    pub fn link<L, F>(&self, link: L, last: F) -> Tail<L>
    where
        F: FnOnce(L, bool) -> BoxFuture<'static, ()> + Send + 'static,
    {
        Tail { link: Some((link, Box::new(last))), spoke: false, tails: self.clone() }
    }

    /// Until the last bytes of each link that dropped so far went out.
    pub async fn settle(&self) {
        let mut set = std::mem::take(&mut *lock(&self.0));
        while set.join_next().await.is_some() {}
    }
}

type Last<L> = Box<dyn FnOnce(L, bool) -> BoxFuture<'static, ()> + Send>;

/// A link of [`Tails::link`].
pub(crate) struct Tail<L> {
    /// Until the drop.
    link: Option<(L, Last<L>)>,
    spoke: bool,
    tails: Tails,
}

impl<L: Unpin> Tail<L> {
    fn with<T>(&mut self, run: impl FnOnce(Pin<&mut L>) -> Poll<io::Result<T>>) -> Poll<io::Result<T>> {
        match &mut self.link {
            Some((link, _)) => run(Pin::new(link)),
            None => Poll::Ready(Err(io::ErrorKind::NotConnected.into())),
        }
    }
}

impl<L> Drop for Tail<L> {
    fn drop(&mut self) {
        // With no runtime no byte goes out: the link drops here.
        if let (Some((link, last)), Ok(runtime)) = (self.link.take(), Handle::try_current()) {
            let mut set = lock(&self.tails.0);
            while set.try_join_next().is_some() {}
            set.spawn_on(last(link, self.spoke), &runtime);
        }
    }
}

impl<L: AsyncRead + Unpin> AsyncRead for Tail<L> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        self.with(|link| link.poll_read(cx, buf))
    }
}

impl<L: AsyncWrite + Unpin> AsyncWrite for Tail<L> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        self.spoke = true;
        self.with(|link| link.poll_write(cx, buf))
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.with(|link| link.poll_flush(cx))
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.with(|link| link.poll_shutdown(cx))
    }
}
