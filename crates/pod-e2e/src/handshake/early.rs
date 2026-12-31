//! The first flights of the operator, with nothing in them that waits.

use std::future::Future;

use tokio::io::{AsyncRead, AsyncWrite};

use super::Offered;
use crate::Error;
use crate::channel::{Channel, Start};

impl<T: AsyncRead + AsyncWrite + Unpin> Offered<T> {
    /// [`Offered::accept_granted`], which sends the first bytes of `app` with
    /// the proof and does not wait for the verdict with them:
    /// [`MAX_EARLY`](crate::MAX_EARLY) bytes at most, in messages of `chunk`
    /// bytes at most. The node reads them once it let this end in, and drops
    /// them when it refuses. [`Channel::carry_held`] goes on with `app` from
    /// the [`Start`].
    pub async fn accept_early<A: AsyncRead + Unpin>(
        self,
        route: Option<&str>,
        grant: Option<&[u8]>,
        app: &mut A,
        chunk: usize,
    ) -> Result<(Channel<T>, Start), Error> {
        let mut channel = self.prove(route, grant).await?.chunked(chunk);
        let start = verdict_within(channel.verdict_beside(app)).await?;
        Ok((channel, start))
    }
}

/// The wait for the node's verdict, which a node's person can answer first
/// ([`crate::person`]): longer than a step's.
pub(super) async fn verdict_within<R>(step_future: impl Future<Output = Result<R, Error>>) -> Result<R, Error> {
    tokio::time::timeout(crate::VERDICT_LIMIT, step_future).await.map_err(|_| Error::Timeout(crate::VERDICT_STEP))?
}
