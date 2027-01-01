//! What a caller that races roads of its own gives the session, and the
//! proof of a new link while the old one still carries the bytes.
//!
//! Both ends go on over the old link between the proof and the
//! confirmation, so each may acknowledge more there than the offsets of the
//! proof say. What a side acknowledged it has, so each side sends again from
//! the larger of the two ([`Link::moved_to`]).

use super::*;

/// The roads of a caller, for [`run_with_offers`]. Its `connect` races them
/// and bounds each one, so the driver bounds an attempt by the session's
/// deadline alone: a bound of its own would cut off a road that the race
/// starts late.
pub struct Roads<L> {
    /// Resolves when no eligible road has bytes left for this session.
    pub exhausted: pod_core::BoxFuture<'static, ()>,
    /// Probes of better roads, in order.
    pub offers: mpsc::Receiver<beside::Offer<L>>,
    /// The settings of a link on the road that carries the session now, from
    /// those of the session: its window, and the bytes and the age at which
    /// it moves. Asked at the start of each link.
    pub settings: Box<dyn Fn(Settings) -> Settings + Send>,
}

impl<L> Roads<L> {
    /// Roads that all have the settings of the session.
    pub fn new(offers: mpsc::Receiver<beside::Offer<L>>) -> Roads<L> {
        Roads { exhausted: Box::pin(std::future::pending()), offers, settings: Box::new(|settings| settings) }
    }
}

impl<L> Shaken<L> {
    /// This link, for a session that its old link carried on since the proof.
    pub(super) fn moved(mut self, state: &Mutex<Link>) -> Shaken<L> {
        self.peer_received = lock(state).moved_to(self.peer_received);
        self
    }
}

/// Confirm only after the peer's proof and replay offset pass.
pub(super) async fn prepare_better<L: AsyncRead + AsyncWrite + Unpin>(
    new: Greeted<L>,
    established: &Established,
    state: &Arc<Mutex<Link>>,
    settings: Settings,
    entropy: &mut (dyn Entropy + Send),
) -> Result<Shaken<L>, Failed> {
    let mut shaken = prove(new, established, state, settings, entropy, true).await?;
    {
        let state = lock(state);
        state.resume_range(state.moved_to(shaken.peer_received)).map_err(|e| Failed::Again(e.to_string()))?;
    }
    client::send(&mut shaken.link, &crate::record::Record::Ping { value: 0 })
        .await
        .map_err(|e| Failed::Again(e.to_string()))?;
    Ok(shaken)
}
