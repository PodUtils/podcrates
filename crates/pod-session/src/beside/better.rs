//! A voluntary move waits for two greetings from the same road.

use crate::client;
use crate::decode::Decoder;
use crate::record::Record;
use crate::resume::{Greeted, greeted};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::mpsc::Receiver;
use tokio::time::Instant;

/// Keep one minute between attempts so an unstable road cannot stall the session.
pub const BETTER_EVERY: Duration = Duration::from_secs(60);
/// Bound the proof of a new link. The current link goes on meanwhile.
pub(crate) const CONFIRM_WAIT: Duration = Duration::from_secs(5);
pub(crate) const FEATURE: &str = "better.v1";

/// One probe of a road that the caller ranks above the current road.
/// Give each probe in order, including failed and slower probes.
pub struct Offer<L> {
    road: u64,
    link: Option<L>,
    at: Instant,
}

impl<L> Offer<L> {
    /// Use the same road number for each probe of that road.
    /// Compare round trips measured by the caller on the same basis.
    /// Require a gain of at least 20 percent on both probes.
    pub fn answered(road: u64, link: L, candidate: Duration, current: Duration) -> Self {
        let faster = !current.is_zero() && candidate.as_nanos() * 5 <= current.as_nanos() * 4;
        Self { road, link: faster.then_some(link), at: Instant::now() }
    }

    /// A failed dial breaks the sequence of answers.
    pub fn missed(road: u64) -> Self {
        Self { road, link: None, at: Instant::now() }
    }
}

/// Discard old offers, including those queued during the cooldown.
pub(crate) async fn candidate<L: AsyncRead + Unpin>(
    offers: &mut Option<Receiver<Offer<L>>>,
    since: Option<Instant>,
) -> Greeted<L> {
    let mut last = None;
    if let Some(offers) = offers {
        while let Some(offer) = offers.recv().await {
            if since.is_some_and(|at| offer.at < at) {
                continue;
            }
            if let Some(link) = offer.link
                && let Ok(Some(link)) = tokio::time::timeout(client::HANDSHAKE_LIMIT, answer(link)).await
            {
                if last == Some(offer.road) {
                    return link;
                }
                last = Some(offer.road);
            } else {
                last = None;
            }
        }
    }
    std::future::pending().await
}

async fn answer<L: AsyncRead + Unpin>(link: L) -> Option<Greeted<L>> {
    let mut got = greeted(link).await.ok()?;
    let mut decoder = Decoder::new();
    decoder.push(&got.first);
    let mut buf = [0; 4096];
    loop {
        if let Some(record) = decoder.next().ok()? {
            let Record::Greeting(hello) = record else { return None };
            let supports_move = hello.features.iter().any(|feature| feature == FEATURE);
            return (hello.version > 0 && hello.role.is_far() && supports_move).then_some(got);
        }
        let n = got.link.read(&mut buf).await.ok()?;
        if n == 0 {
            return None;
        }
        got.first.extend_from_slice(&buf[..n]);
        decoder.push(&buf[..n]);
    }
}
