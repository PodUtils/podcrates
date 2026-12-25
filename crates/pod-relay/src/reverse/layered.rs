//! The node's far end of the resumable layer (podssh T-153). Each session that the
//! relay opens is one link: the node answers `ready` at once, greets, and
//! the layer's handshake tells a new session from a resume. Only a new
//! session dials the target, after its handshake, so a link that never
//! completes one costs no connection to sshd (podssh T-164); a resume goes on with
//! the target that the session kept.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::DuplexStream;

use super::framing::SessionId as RelayId;
use super::node::{Admit, Handler, Opening};
use pod_session::budget::Tell;
use pod_session::keep::Keeper;
use pod_session::record::Role;
use pod_session::{Settings, far};

/// Each direction of the pipe between the node's session and the layer.
const PIPE: usize = 256 * 1024;
/// The replay memory of the whole node: the relay lets a node carry 64
/// sessions, and 4 MiB of each would be 256 MiB in a cage (podssh T-153).
pub const NODE_BUDGET: usize = 64 << 20;

/// A handler whose sessions run the resumable layer over the sessions of
/// `inner`, which opens each target.
pub struct Layered<H: Handler> {
    inner: Arc<H>,
    keeper: Arc<Keeper<H::Stream>>,
    settings: Settings,
    budget: usize,
    sweeping: AtomicBool,
    /// A relay's liveness offer holds: each new session names no heartbeat.
    quiet: AtomicBool,
}

impl<H: Handler> Layered<H> {
    /// The budget's lines of its far end go nowhere: [`Layered::telling`]
    /// sends them to the caller's sink. Give `settings` the window of the
    /// pair's road ([`Settings::on_the_pair`]) at a relay that bounds what it
    /// holds for a slow operator: with no window, the replay buffer (4 MiB)
    /// can pass the 1 MiB of the relay, which then ends the leg with `1011
    /// relay backpressure`.
    pub fn new(inner: H, settings: Settings, budget: usize) -> Layered<H> {
        Layered::telling(inner, settings, budget, Tell::default())
    }

    /// [`Layered::new`], the budget's lines of its far end sent to `tell`.
    pub fn telling(inner: H, settings: Settings, budget: usize, tell: Tell) -> Layered<H> {
        Layered::with_keeper(inner, settings, budget, Arc::new(Keeper::new(settings.resume_deadline).with_tell(tell)))
    }

    /// With `keeper`, which another road's far end may share: a session
    /// then resumes on either road (podssh T-164).
    pub fn with_keeper(inner: H, settings: Settings, budget: usize, keeper: Arc<Keeper<H::Stream>>) -> Layered<H> {
        Layered {
            inner: Arc::new(inner),
            keeper,
            settings,
            budget,
            sweeping: AtomicBool::new(false),
            quiet: AtomicBool::new(false),
        }
    }

    /// The far end of the same node at one relay more, for a node socket of
    /// its own: the targets, the sessions and their budget are the same, so a
    /// session whose relay is gone resumes on a link of another relay
    /// ([`super::several`]). Each relay's liveness offer is its own, so each
    /// node socket takes its own handler. Settings with no window take the
    /// window of the pair's road here; the first handler keeps the settings
    /// that [`Layered::new`] got.
    pub fn beside(&self) -> Layered<H> {
        let settings = if self.settings.window.is_none() { self.settings.on_the_pair() } else { self.settings };
        Layered {
            inner: self.inner.clone(),
            keeper: self.keeper.clone(),
            settings,
            budget: self.budget,
            sweeping: AtomicBool::new(false),
            quiet: AtomicBool::new(false),
        }
    }

    /// The sessions kept, with a link or waiting for one.
    pub fn kept(&self) -> usize {
        self.keeper.kept()
    }

    /// The sessions that ended and keep their id alone, charged nothing,
    /// for a resume that lost their `CLOSE` (podssh T-586).
    pub fn closed(&self) -> usize {
        self.keeper.closed()
    }

    /// One task forgets the sessions whose deadline passed; started with the
    /// first session, inside the node's runtime.
    fn sweep(&self) {
        pod_session::keep::sweep(&self.keeper, &self.sweeping);
    }
}

impl<H: Handler> Handler for Layered<H> {
    type Stream = DuplexStream;

    fn open(&self, id: RelayId) -> Opening<DuplexStream> {
        self.sweep();
        let (ours, theirs) = tokio::io::duplex(PIPE);
        let settings = if self.quiet.load(Ordering::Relaxed) { self.settings.quiet() } else { self.settings };
        let (inner, keeper, budget) = (self.inner.clone(), self.keeper.clone(), self.budget);
        tokio::spawn(async move {
            // The handler lets the client in: the channel, once its key is,
            // and the keeper counts it against the budget from then (podssh T-300).
            let admitted = Arc::new(AtomicBool::new(false));
            let admit: Admit = {
                let (keeper, admitted) = (keeper.clone(), admitted.clone());
                Box::new(move || keeper.admit(&admitted, settings.replay_capacity, budget))
            };
            let open = || inner.open_admitted(id, admit);
            // The far end's line of a resume names the relay's session that
            // carries it (PodUtils/podssh#283).
            let by = format!("relay session {}", id.as_str());
            far::serve_admitted_by(ours, by, Role::NODE, settings, &keeper, budget, open, admitted).await;
        });
        Box::pin(async move { Ok(theirs) })
    }

    /// The layer's window, and as much again: the client sends that much
    /// with no acknowledgement, and a far end that reads it slowly is not a
    /// stopped one (podssh T-271).
    fn queue_bytes(&self) -> usize {
        2 * self.settings.replay_capacity
    }

    /// A session of the layer has later legs: the channel above it registers
    /// a token for each (podssh T-615).
    fn attach(&self, frames: Option<pod_e2e::legs::Frames>) {
        self.inner.registers(frames);
    }

    fn spent(&self, digest: &str) {
        self.inner.spent(digest);
    }

    /// While the relay's pings find a dead link, a `PING` of the layer on
    /// an idle link only keeps a relay that sleeps between frames awake
    /// (podssh T-712). A session that is open keeps what it agreed.
    fn liveness(&self, pace: Option<Duration>) {
        self.quiet.store(pace.is_some(), Ordering::Relaxed);
        self.inner.liveness(pace);
    }
}
