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
/// The least time that a faster road saves: a user feels no less, and the
/// noise of two short roads passes a fifth.
pub const LEAST_GAIN: Duration = Duration::from_millis(20);

/// What runs when an offered link takes the session.
type Taken = Box<dyn FnOnce() + Send>;

/// Whether a probe of `candidate` is enough faster than one of `current`: by
/// a fifth, and by [`LEAST_GAIN`].
pub fn faster(candidate: Duration, current: Duration) -> bool {
    candidate.as_nanos() * 5 <= current.as_nanos() * 4 && current.saturating_sub(candidate) >= LEAST_GAIN
}

/// One probe of a road that the caller ranks above the current road.
/// Give each probe in order, including failed and slower probes.
pub struct Offer<L> {
    road: u64,
    link: Option<L>,
    at: Instant,
    taken: Option<Taken>,
}

impl<L> Offer<L> {
    /// Use the same road number for each probe of that road.
    /// Both times are those of a fresh dial up to its greeting, made at the
    /// same time. Never give the round trip of the link that carries the
    /// session ([`crate::Hearing::round_trip`]): its own bytes wait in front
    /// of that question, so each idle road looks faster than a loaded one.
    /// The gain must be that of [`faster`] on both probes.
    pub fn answered(road: u64, link: L, candidate: Duration, current: Duration) -> Self {
        Self { road, link: faster(candidate, current).then_some(link), at: Instant::now(), taken: None }
    }

    /// A road that the caller ranks above the current one, whatever the
    /// speed of each: it takes the session after two answers in a row.
    pub fn preferred(road: u64, link: L) -> Self {
        Self { road, link: Some(link), at: Instant::now(), taken: None }
    }

    /// Run `taken` when this link takes the session.
    pub fn on_move(mut self, taken: impl FnOnce() + Send + 'static) -> Self {
        self.taken = Some(Box::new(taken));
        self
    }

    /// A failed dial breaks the sequence of answers.
    pub fn missed(road: u64) -> Self {
        Self { road, link: None, at: Instant::now(), taken: None }
    }
}

/// Discard old offers, including those queued during the cooldown.
pub(crate) async fn candidate<L: AsyncRead + Unpin>(
    offers: &mut Option<Receiver<Offer<L>>>,
    since: Option<Instant>,
) -> (Greeted<L>, Option<Taken>) {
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
                    return (link, offer.taken);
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
    let mut buf = vec![0; 4096];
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
