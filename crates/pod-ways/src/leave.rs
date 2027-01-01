//! The last word of a session over any road.

use std::future::poll_fn;
use std::task::Poll;
use std::time::Duration;

use pod_core::{BoxFuture, BoxedIo};
use pod_session::client::{Client, ClientError, Outcome};
use pod_session::{Ask, HandshakeError, OsEntropy, RefuseCode, Secret, SessionId, Settings};
use tokio::time::{Instant, sleep, timeout_at};

use crate::Ways;
use crate::ways::greet;

/// The wait between two tries on one road.
const AGAIN: Duration = Duration::from_millis(700);

/// What names a session at its node, for [`Ways::leave`]. Take it before the
/// session runs. It holds the session's secret.
pub struct Farewell {
    id: SessionId,
    secret: Secret,
}

impl Farewell {
    /// `None` when the far end has no layer: the end of the link is the end.
    pub fn of(client: &Client<BoxedIo>) -> Option<Farewell> {
        let session = client.established()?;
        Some(Farewell { id: session.id, secret: Secret::from_bytes(*session.secret.bytes()) })
    }
}

impl Ways {
    /// End the session of `farewell` at its node, within `within`: for a
    /// program that stops while the road of the session is dead, or while its
    /// last bytes wait behind an upload. Drop the future of [`Ways::carry`]
    /// first. Each road that the session may take is asked at the same time,
    /// a rescue road and one that refused too, and the first answer of the
    /// node counts. Whether the node no longer has the session: with `false`
    /// it keeps the place until its deadline.
    pub async fn leave(&self, farewell: &Farewell, within: Duration) -> bool {
        let until = Instant::now() + within;
        let mut roads: Vec<(usize, BoxFuture<'_, ()>)> = (0..self.roads.len())
            .filter(|at| self.takes(*at))
            .map(|at| {
                let said: BoxFuture<'_, ()> = Box::pin(async move {
                    while !self.said(at, farewell).await {
                        sleep(AGAIN).await;
                    }
                });
                (at, said)
            })
            .collect();
        let first = poll_fn(|cx| {
            let said = roads.iter_mut().find_map(|(at, said)| said.as_mut().poll(cx).is_ready().then_some(*at));
            said.map_or(Poll::Pending, Poll::Ready)
        });
        let Ok(at) = timeout_at(until, first).await else { return false };
        let _ = timeout_at(until, self.roads[at].road.settle()).await;
        true
    }

    /// Only the close handshake can use these bytes. A partial data record on
    /// the last link cannot carry a close.
    pub(crate) async fn close_at_limit(&self, farewell: &Farewell, delivered: u64) -> Option<u64> {
        let until = Instant::now() + Duration::from_secs(1);
        let mut attempts = Vec::new();
        for entry in &self.roads {
            if entry.road.facts().sealed_only && !self.sealed {
                continue;
            }
            let attempt: BoxFuture<'_, Option<u64>> = Box::pin(async {
                let link = crate::limit::closing(entry).await?;
                let greeting = pod_session::client::greeted(link).await.ok()?;
                pod_session::byte_limit::close(greeting, farewell.id, &farewell.secret, delivered).await
            });
            attempts.push(attempt);
        }
        let answer = poll_fn(|cx| {
            let mut at = 0;
            while at < attempts.len() {
                match attempts[at].as_mut().poll(cx) {
                    Poll::Ready(Some(reason)) => return Poll::Ready(Some(reason)),
                    Poll::Ready(None) => drop(attempts.swap_remove(at)),
                    Poll::Pending => at += 1,
                }
            }
            if attempts.is_empty() { Poll::Ready(None) } else { Poll::Pending }
        });
        timeout_at(until, answer).await.ok().flatten()
    }

    /// Say `farewell` on a new link of road `at`.
    async fn said(&self, at: usize, farewell: &Farewell) -> bool {
        let Ok(greeting) = greet(&self.roads[at]).await else { return false };
        // No node has this offset: a resume from it stops the older link and
        // ends the session (`Keeper::run_resumed`).
        let secret = Secret::from_bytes(*farewell.secret.bytes());
        let ask = Ask::Resume { id: farewell.id, secret, received: u64::MAX };
        match greeting.start(ask, Settings::default(), &mut OsEntropy).await {
            Ok(client) => {
                let nothing = tokio::io::join(tokio::io::empty(), tokio::io::sink());
                matches!(Box::pin(client.run(nothing)).await, Outcome::Layer(ended) if !ended.end.resumable())
            }
            Err(ClientError::Handshake(HandshakeError::Refused { code: RefuseCode::UNKNOWN_SESSION, .. })) => true,
            Err(_) => false,
        }
    }
}
