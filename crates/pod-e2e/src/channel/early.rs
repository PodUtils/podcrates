//! The operator's first data, which goes with its proof and does not wait
//! for the node's verdict: a round trip less at the start of each session.
//! The operator checked the node's key before its proof, so the data goes to
//! that node alone. The node reads it after its verdict lets the operator
//! in: until then it waits in the stream under the channel. A node that
//! refuses reads it and drops it.

use std::time::Duration;

use snow::StatelessTransportState;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite};
use zeroize::Zeroizing;

use super::{Channel, Start, receive, send};
use crate::frame::{self, DATA, END, VERDICT};
use crate::{Error, MAX_EARLY};

/// How long a node that refused reads on for the end of the refused one's
/// bytes: the way there and back of a slow road.
const REFUSED_WAIT: Duration = Duration::from_secs(5);
/// The most bytes of a refused end that the node reads and drops: the pipe
/// under the channel.
const REFUSED_BYTES: u64 = 256 * 1024;
/// The bytes of one read of the application before the verdict.
const READ: usize = 4 * 1024;

/// The node's verdict, the first message after the handshake, from `r`. It
/// can give the `seed` of the session's tokens of one leg.
pub(super) async fn verdict<R: AsyncRead + Unpin>(
    state: &StatelessTransportState,
    received: &mut u64,
    r: &mut R,
    seed: &mut Option<Zeroizing<[u8; 32]>>,
) -> Result<(), Error> {
    let (mut cipher, mut plain) = (Vec::new(), Vec::new());
    match receive(state, received, r, &mut cipher, &mut plain).await? {
        None => Err(Error::Cut),
        Some((VERDICT, n)) => {
            *seed = frame::seed_of(&plain[1..n]).map(Zeroizing::new);
            frame::answer(&plain[1..n])?.map_err(Error::Refused)
        }
        Some((kind, _)) => Err(Error::Malformed(format!("a message of type {kind} before the verdict"))),
    }
}

/// Read what a refused end still sends, and drop it, until its end or a
/// bound.
pub(super) async fn drop_rest<R: AsyncRead + Unpin>(r: &mut R) {
    let mut rest = r.take(REFUSED_BYTES);
    let read = async {
        let mut buf = vec![0u8; READ];
        while matches!(rest.read(&mut buf).await, Ok(n) if n > 0) {}
    };
    let _ = tokio::time::timeout(REFUSED_WAIT, read).await;
}

impl<T: AsyncRead + AsyncWrite + Unpin> Channel<T> {
    /// The node's verdict, while the first [`MAX_EARLY`] bytes of `app` go out
    /// as data. The result is where the carry goes on with `app`.
    pub(crate) async fn verdict_beside<A: AsyncRead + Unpin>(&mut self, app: &mut A) -> Result<Start, Error> {
        let Channel { transport, state, sent, received, seed, chunk, .. } = self;
        let (state, chunk) = (&*state, *chunk);
        let (mut from_node, mut to_node) = tokio::io::split(transport);
        let verdict = verdict(state, received, &mut from_node, seed);
        tokio::pin!(verdict);
        let (mut start, mut left) = (Start::default(), MAX_EARLY);
        let mut plain = vec![0u8; READ];
        loop {
            let most = left.min(chunk).min(READ);
            tokio::select! {
                biased;
                verdict = &mut verdict => return verdict.map(|()| start),
                // A read that the verdict cuts took nothing.
                read = app.read(&mut plain[..most]), if most > 0 && !start.out_ended => {
                    let n = read.map_err(Error::Io)?;
                    let kind = if n == 0 { END } else { DATA };
                    // A node reads nothing before its verdict: this fits the
                    // pipe under the channel.
                    send(state, sent, &mut to_node, kind, &plain[..n]).await?;
                    left -= n;
                    start.out_ended = n == 0;
                }
            }
        }
    }
}
