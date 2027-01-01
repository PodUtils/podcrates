//! The node's far end of the resumable layer (podssh T-153). Each session that the
//! relay opens is one link: the node answers `ready` at once, greets, and
//! the layer's handshake tells a new session from a resume. Only a new
//! session dials the target, after its handshake, so a link that never
//! completes one costs no connection to sshd (podssh T-164); a resume goes on with
//! the target that the session kept.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_session::pipe::Pipe;
use tokio::time::Instant;

use super::framing::SessionId as RelayId;
use super::node::{Admit, Handler, Opening};
use super::said::Said;
use pod_session::budget::Tell;
use pod_session::keep::Keeper;
use pod_session::record::Role;
use pod_session::replay::{PAIR_WINDOW, pair_window};
use pod_session::{Settings, far};

/// Each direction of the pipe between the node's session and the layer.
const PIPE: usize = 256 * 1024;
/// The replay memory of the whole node: the relay lets a node carry 64
/// sessions, and 4 MiB of each would be 256 MiB in a cage (podssh T-153). A
/// session with a window over 4 MiB borrows from what the others leave
/// (`pod_session::keep`), so the bound holds with a large window too.
pub const NODE_BUDGET: usize = 64 << 20;
/// How long after a [`Handler::backpressure`] each new link keeps the window
/// that every relay holds, 768 KiB: the operator whose session ended comes
/// back within it, and reads as slowly as before.
pub const CROWDED: Duration = Duration::from_secs(60);

/// Where the tokens of one leg of the sessions go.
enum Registration {
    /// The one relay of the node ([`Handler::registers`]).
    Alone,
    /// One of several relays, each with its own tokens ([`Handler::scope`]).
    /// `None`: the handler registers none.
    At(Option<pod_e2e::legs::Scope>),
}

/// A handler whose sessions run the resumable layer over the sessions of
/// `inner`, which opens each target.
pub struct Layered<H: Handler> {
    inner: Arc<H>,
    keeper: Arc<Keeper<H::Stream>>,
    settings: Settings,
    budget: usize,
    sweeping: AtomicBool,
    registration: Registration,
    /// A relay's liveness offer holds: each new session names no heartbeat.
    quiet: AtomicBool,
    /// The window of a link at this handler's relay, once it is known; 0
    /// before that.
    window: AtomicUsize,
    /// What this relay said on its node socket. Its queue goes before `window`.
    said: Mutex<Said>,
    /// The window that the caller gave ([`Layered::within`]), a limit for
    /// `said`; 0 for none.
    given: usize,
    /// The number of this handler's relay in the keeper: a new one for each
    /// node socket ([`Settings::road`]).
    road: AtomicU64,
    /// When the relay last ended a session with [`super::node::BACKPRESSURE`].
    crowded: Mutex<Option<Instant>>,
}

impl<H: Handler> Layered<H> {
    /// The budget's lines of its far end go nowhere: [`Layered::telling`]
    /// sends them to the caller's sink. Give `settings` the window of the
    /// pair's road ([`Settings::on_the_pair`]) at a relay that bounds what it
    /// holds for a slow operator: with no window, the replay buffer (4 MiB)
    /// can pass the 1 MiB of the relay, which then ends the leg with `1011
    /// relay backpressure`. That window follows what the relay published, as
    /// [`super::run`] reads it from the cache ([`Handler::window`]) or as the
    /// caller gives it ([`Layered::within`]); another window is the caller's
    /// own, and stays.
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
        Layered::of(Arc::new(inner), settings, budget, keeper)
    }

    fn of(inner: Arc<H>, settings: Settings, budget: usize, keeper: Arc<Keeper<H::Stream>>) -> Layered<H> {
        Layered {
            road: AtomicU64::new(keeper.next_road()),
            inner,
            keeper,
            settings,
            budget,
            sweeping: AtomicBool::new(false),
            registration: Registration::Alone,
            quiet: AtomicBool::new(false),
            window: AtomicUsize::new(0),
            said: Mutex::default(),
            given: 0,
            crowded: Mutex::new(None),
        }
    }

    /// This handler at a relay whose links take `window`
    /// ([`crate::relay::reverse_window`]), in place of the 768 KiB of
    /// [`Settings::on_the_pair`]. Each handler has the window of its own
    /// relay.
    pub fn within(mut self, window: usize) -> Layered<H> {
        self.given = window;
        self.window(Some(window));
        self
    }

    /// The far end of the same node at one relay more, for a node socket of
    /// its own: the targets, the sessions and their budget are the same, so a
    /// session whose relay is gone resumes on a link of another relay
    /// ([`super::several`]). Each relay's liveness offer is its own, so each
    /// node socket takes its own handler, and so is what it holds for a slow
    /// operator. Settings with no window take the window of the pair's road
    /// here; the first handler keeps the settings that [`Layered::new`] got.
    pub fn beside(&self) -> Layered<H> {
        let settings = if self.settings.window.is_none() { self.settings.on_the_pair() } else { self.settings };
        Layered::of(self.inner.clone(), settings, self.budget, self.keeper.clone())
    }

    /// [`Layered::beside`] for `pair`, at one of several relays: the tokens of one
    /// leg that the node registers there open a leg of this pair alone
    /// ([`super::legs::start_at`]). They go with this handler.
    pub fn beside_for(&self, pair: &crate::pair::Pair) -> Self {
        let mut handler = self.beside();
        handler.registration = Registration::At(self.inner.scope(&super::legs::scope(&pair.relay, &pair.name)));
        handler
    }

    /// The settings of a link that opens now.
    fn now(&self) -> Settings {
        let settings = if self.quiet.load(Ordering::Relaxed) { self.settings.quiet() } else { self.settings };
        let settings = Settings { road: self.road.load(Ordering::Relaxed), ..settings };
        let Some(own) = settings.window else { return settings };
        let said = *lock(&self.said);
        let held = said.queue_bytes.map(|queue| pair_window(Some(queue)));
        if settings.has_own_window() {
            let window = Some(own.min(held.unwrap_or(own)).min(said.under_cap()));
            return Settings { window, ..settings };
        }
        let given = if self.given == 0 { usize::MAX } else { self.given };
        let known = match (held, self.window.load(Ordering::Relaxed)) {
            (Some(held), _) => held.min(given),
            (None, 0) => settings.pair_window,
            (None, known) => known,
        };
        let road = known.min(said.under_cap());
        let crowded = lock(&self.crowded).is_some_and(|at| at.elapsed() < CROWDED);
        let pair_window = if crowded { road.min(PAIR_WINDOW) } else { road };
        Settings { pair_window, ..settings }.on_the_pair()
    }

    /// The sessions kept, with a link or waiting for one. One whose target is
    /// dialed now has its place in the budget, and is not counted here.
    pub fn kept(&self) -> usize {
        self.keeper.kept()
    }

    /// The bytes lent now to the replay buffers of the sessions whose window
    /// is larger than their share of the budget.
    pub fn lent(&self) -> usize {
        self.keeper.lent()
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl<H: Handler> Handler for Layered<H> {
    type Stream = Pipe;

    fn open(&self, id: RelayId) -> Opening<Pipe> {
        self.sweep();
        let (ours, theirs) = pod_session::pipe::pair(PIPE);
        let settings = self.now();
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

    /// More than the largest window of a client
    /// (`pod_session::replay::PAIR_WINDOW_MAX`): the client sends that much
    /// with no acknowledgement, and a far end that reads it slowly is not a
    /// stopped one (podssh T-271).
    fn queue_bytes(&self) -> usize {
        2 * self.settings.replay_capacity
    }

    /// A session of the layer has later legs: the channel above it registers
    /// a token for each (podssh T-615).
    fn attach(&self, frames: Option<pod_e2e::legs::Frames>) {
        match &self.registration {
            Registration::Alone => self.inner.registers(frames),
            Registration::At(Some(scope)) => scope.attach(frames),
            Registration::At(None) => {}
        }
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

    /// Each link that opens from now on takes it; a relay that published
    /// nothing changes nothing. The node asks before each socket, whose relay
    /// can be another one: its links share no pace with those of before.
    fn window(&self, published: Option<usize>) {
        self.road.store(self.keeper.next_road(), Ordering::Relaxed);
        *lock(&self.said) = Said::default();
        if let Some(window) = published {
            self.window.store(window, Ordering::Relaxed);
        }
    }

    fn limits_said(&self, said: Said) {
        *lock(&self.said) = said;
    }

    fn backpressure(&self) {
        *lock(&self.crowded) = Some(Instant::now());
    }
}

#[cfg(test)]
#[path = "layered_tests.rs"]
mod tests;
