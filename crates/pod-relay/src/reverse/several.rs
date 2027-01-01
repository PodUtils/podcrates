//! An operator's session of the resumable layer over several relays: the
//! node holds a pair at each of them, and each leg of the session goes to one
//! ([`Several`]). A pair is of one relay alone, so a relay that is gone takes
//! its pair with it; the session is the node's, which keeps it for a resume
//! on a leg of any relay ([`super::Layered::beside`]).
//!
//! A [`Several`] is the relays; a [`Session`] is one stream over them, with
//! its own legs. Start one session for each stream: one `Several` serves any
//! number of them at once.
//!
//! The order of the relays, for each new leg:
//!
//! * a move, or a spare beside a silent leg, asks the relay that carries the
//!   session first;
//! * after a loss, the relay after it in the list goes first: the relay of
//!   the lost leg can be up while its way to the node is not;
//! * a leg counts once the node behind it greets. The next relay starts when
//!   the one before it failed, or brought no greeting for
//!   [`crate::failover::STAGGER`], and the first leg whose node greets is
//!   kept. So a relay that takes legs while its way to the node is dead costs
//!   as much as a relay that says nothing;
//! * a relay whose Close says that its pair is over (`1001 pair expired`,
//!   `1001 operator stopped reverse relay`) is not asked again, until
//!   [`Several::replace`] gives it a new pair. When each relay is so, the
//!   session ends with the words.
//!
//! A leg that a loss brought and that ends soon after it took the session
//! gets a backoff before the next one ([`LIVED`]).
//!
//! Each leg opens with the pair's connect token, not with a token of one leg
//! ([`super::legs`]): a node registers those at one relay. So a pair whose
//! connect token takes one upgrade alone (`once`) is refused.

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Stage};
use pod_session::client::{self, Client, ClientError};
use pod_session::early::{Early, ssh_line};
use pod_session::resume::{self, Note};
use pod_session::{End, Ended, Hearing, OsEntropy, Settings};
use pod_ws::{ConnectError, DialError, Trust};
use tokio::io::{AsyncRead, AsyncWrite};

use super::closes::PairEnd;
use super::operator::OperatorLimits;
use super::said::Said;
use super::wire::Wire;
use crate::context::Context;
use crate::pair::OperatorPart;
use crate::relay::reverse_move_bytes;

pub mod leg;
mod legs;
pub mod node;
pub use leg::Link;
use leg::asked_once;
use legs::Relays;
pub use legs::{LIVED, Legs};

/// How long a leg waits for the node to end it, where the caller's limits
/// name no time: more than the 30 s of the far end's handshake.
pub const NODE_ENDS: Duration = Duration::from_secs(35);

/// The node's pair at one relay.
pub struct Place {
    /// The operator's part of the pair.
    pub part: OperatorPart,
    /// The most bytes of one session of the relay, both ways together, where
    /// the caller knows it: [`crate::relay::UNLIMITED`] for a relay with no
    /// cap. `None`: the relay's kept offer or cached pool says it
    /// ([`crate::relay::reverse_cap`]), else nobody.
    pub byte_cap: Option<u64>,
    /// The bytes that can wait at the relay for one receiver, where the
    /// caller knows them ([`crate::relay::reverse_queue`]): the window of a
    /// session follows them. `None`: the relay's kept offer or cached pool
    /// says it, else nobody.
    pub queue_bytes: Option<u64>,
}

impl From<OperatorPart> for Place {
    /// A pair at a relay whose cap and queue the caller does not know.
    fn from(part: OperatorPart) -> Place {
        Place { part, byte_cap: None, queue_bytes: None }
    }
}

/// What the legs open with.
pub struct Config {
    /// The node's pair at each relay, in the order in which the relays are
    /// asked.
    pub places: Vec<Place>,
    pub trust: Trust,
    /// The way out, the cache and the settings.
    pub ctx: Context,
    /// Bound on connecting to one relay.
    pub timeout: Duration,
    /// The limits of each leg. The node ends a leg of the layer, so
    /// `node_ends` is [`NODE_ENDS`] where it is `None`.
    pub limits: OperatorLimits,
    /// TLS, except in the tests of an embedder.
    pub wire: Wire,
}

/// The relays that hold a node's pairs, for the sessions of an operator
/// ([`Several::start`], one for each stream).
pub struct Several {
    relays: Arc<Relays>,
    /// What the caller gave of the limits of each relay ([`Place`]), and what the
    /// kept page of the relay has.
    known: Vec<(Said, Said)>,
    /// How many sessions share the window ([`Several::sharing`]).
    streams: usize,
    replacement_wait: Duration,
}

/// The window of a session over relays that hold `queues` for a slow
/// receiver: the smallest one, as each leg can go to each relay and a session
/// has one window for them all. A relay that published nothing counts as the
/// 768 KiB of the pair's road; `None` when none did.
fn window_of(queues: &[Option<u64>]) -> Option<usize> {
    queues.iter().flatten().next()?;
    queues.iter().map(|queue| pod_session::replay::pair_window(*queue)).min()
}

/// `given` with `window` as that of the pair's road, where a relay published
/// one; a window that the caller set for itself stays.
fn following(given: Settings, window: Option<usize>) -> Settings {
    match window {
        Some(window) if !given.has_own_window() => given.with_pair_window(window),
        _ => given,
    }
}

/// What the known caps of the relays ask of the layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Under {
    move_bytes: u64,
    window: usize,
}

/// The smallest move of `caps`, a relay with no cap aside, and the window of
/// the smallest one; `None` when no cap is known.
fn under(caps: &[Option<u64>]) -> Option<Under> {
    let least = caps.iter().flatten().filter(|cap| **cap > 0).min()?;
    let moves = caps.iter().map(|cap| reverse_move_bytes(*cap)).filter(|bytes| *bytes > 0);
    Some(Under { move_bytes: moves.min().unwrap_or(0), window: crate::forward_layer::offer::window_under(*least) })
}

/// `given` for a session on the pair's road: the window of that road where
/// `given` names none, and what the known caps ask.
fn settled(given: Settings, under: Option<Under>) -> Settings {
    let settings = if given.window.is_none() { given.on_the_pair() } else { given };
    match under {
        Some(under) => Settings {
            move_bytes: under.move_bytes,
            window: settings.window.map(|window| window.min(under.window)),
            ..settings
        },
        None => settings,
    }
}

/// `settings` of one of `streams` sessions that share a relay's queue.
fn shared(settings: Settings, streams: usize) -> Settings {
    Settings { window: settings.window.map(|window| (window / streams).max(1)), ..settings }
}

/// Why no leg of one relay reached the node.
#[derive(Debug)]
pub enum Miss {
    /// The relay gave no leg.
    Connect(ConnectError),
    /// The relay gave a leg, and no node greeted on it: why, and the end of the
    /// pair of the relay, when it said one.
    Unheard { why: String, over: Option<PairEnd> },
}

impl Miss {
    /// Whether the relay said in words of its own protocol that the pair is
    /// over, or the configuration cannot work. No HTTP status is of these: a
    /// proxy, a filter or a relay that starts gives one for a pair that is
    /// good a minute later.
    pub fn is_over(&self) -> bool {
        match self {
            Miss::Unheard { over, .. } => over.is_some(),
            Miss::Connect(e) => matches!(
                e,
                ConnectError::Config(_)
                    | ConnectError::Roots(_)
                    | ConnectError::Dial(DialError::BadProxy(_) | DialError::InvalidTarget(_))
            ),
        }
    }

    /// Whether the same leg would only get the same.
    fn is_final(&self) -> bool {
        self.is_over()
            || match self {
                Miss::Unheard { .. } => false,
                Miss::Connect(e) => match e {
                    // Another dialect of the reverse road, or no such road.
                    ConnectError::Refused { status: 426, .. } => true,
                    ConnectError::Refused { status, body, .. } if super::node::is_no_road(*status, body) => true,
                    e => crate::forward_layer::client::refused_for_good(e),
                },
            }
    }
}

impl std::fmt::Display for Miss {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Miss::Connect(e) => write!(f, "{e}"),
            Miss::Unheard { why, .. } => write!(f, "no node greeted: {why}"),
        }
    }
}

/// No relay reached the node: each one asked, with why.
#[derive(Debug)]
pub struct Missed(pub Vec<(String, Miss)>);

impl Missed {
    /// Whether each relay gave an answer that it would give again.
    pub fn is_final(&self) -> bool {
        self.0.iter().all(|(_, miss)| miss.is_final())
    }
}

impl std::fmt::Display for Missed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, (relay, miss)) in self.0.iter().enumerate() {
            let apart = if i == 0 { "" } else { "; " };
            write!(f, "{apart}{relay}: {miss}")?;
        }
        Ok(())
    }
}

/// Why no session started.
#[derive(Debug)]
pub enum NotStarted {
    /// No relay reached the node.
    Missed(Missed),
    /// The layer's handshake failed on the last leg whose node greeted.
    Layer(ClientError),
    /// Each relay's pair is over, with the words of each.
    Over(String),
}

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotStarted::Missed(missed) => write!(f, "no relay reached the node: {missed}"),
            NotStarted::Layer(e) => write!(f, "{e}"),
            NotStarted::Over(why) => write!(f, "no relay holds the node's pair: {why}"),
        }
    }
}

impl std::error::Error for NotStarted {}

impl NotStarted {
    /// What a caller can do: `Refused` for a pair that is over or a token that
    /// a relay refused, `TempFail` for a relay with no node or no room, and else
    /// the class of the connection. The last relay asked decides.
    pub fn stage_and_class(&self) -> (Stage, Class) {
        match self {
            NotStarted::Missed(Missed(each)) => match each.last() {
                Some((_, Miss::Connect(ConnectError::Refused { status: 401 | 403, .. }))) => {
                    (Stage::Relay, Class::Refused)
                }
                Some((_, Miss::Connect(e))) => e.stage_and_class(),
                Some((_, Miss::Unheard { over: Some(_), .. })) => (Stage::Relay, Class::Refused),
                Some((_, Miss::Unheard { over: None, .. })) | None => (Stage::Relay, Class::TempFail),
            },
            NotStarted::Layer(e) => (Stage::Session, e.class()),
            NotStarted::Over(_) => (Stage::Relay, Class::Refused),
        }
    }
}

impl Several {
    /// The relays of `config`. `Err` when it names none, and when a pair has
    /// a connect token of one use, as a session opens more legs than one.
    pub fn new(config: Config) -> Result<Several, String> {
        if config.places.is_empty() {
            return Err("a session needs the node's pair at one relay at least".into());
        }
        if let Some(why) = config.places.iter().find_map(|place| asked_once(&place.part)) {
            return Err(why);
        }
        let known = |place: &Place| {
            let given = Said { queue_bytes: place.queue_bytes, session_bytes: place.byte_cap };
            (given, Said::kept(&config.ctx, &place.part.relay))
        };
        let known = config.places.iter().map(known).collect();
        Ok(Several { relays: Arc::new(Relays::new(config)), known, streams: 1, replacement_wait: Duration::ZERO })
    }

    /// `given` for a session that starts now, with what each relay said on its
    /// last leg ([`Said::over`]). A window of the caller's own stays, under what a
    /// relay said.
    fn now(&self, given: Settings) -> Settings {
        let said = self.relays.limits();
        let each = said.iter().zip(&self.known).map(|(said, (given, kept))| said.over(*given, *kept));
        let (queues, caps): (Vec<_>, Vec<_>) = each.map(|now| (now.queue_bytes, now.session_bytes)).unzip();
        let mut settings = following(given, window_of(&queues));
        if settings.has_own_window() {
            let held = said.iter().filter(|said| said.queue_bytes.is_some()).map(|said| said.window()).min();
            settings.window = settings.window.map(|own| own.min(held.unwrap_or(own)));
        }
        shared(settled(settings, under(&caps)), self.streams)
    }

    /// These relays for a caller that sends on `streams` sessions at once to
    /// the node, at a relay whose queue for the node is one for all of them:
    /// each session gets its part of the window, so that all of them together
    /// stay under the queue. The default relay has such a queue, and closes the
    /// slowest operator past it; `podrelay` waits for room, and needs no such
    /// part. The window is of what the operator sends: what the node sends
    /// has the node's. Under 128 KiB for each, a session waits up to 200 ms
    /// for each acknowledgement, so take few streams there.
    pub fn sharing(mut self, streams: usize) -> Several {
        self.streams = streams.max(1);
        self
    }

    /// How long a running stream waits for a replacement after all pairs end
    /// or are refused. The resume deadline also bounds this wait.
    pub fn wait_for_replacement(mut self, wait: Duration) -> Self {
        self.replacement_wait = wait.min(resume::RESUME_DEADLINE);
        self
    }

    /// Start a new session of the layer, on the first relay that reaches the
    /// node: one for each stream. A relay that takes the leg and has no node
    /// gives way to the next one, as one that is down does. The relays are
    /// asked in one round, with no retry after it: the caller starts again.
    ///
    /// `settings` with no window take the window of the pair's road
    /// ([`Settings::on_the_pair`]), which follows what the relays hold for a
    /// slow receiver ([`Place::queue_bytes`]): three quarters of the smallest
    /// one, with a replay buffer as large. A known cap ([`Place::byte_cap`]) sets
    /// [`Settings::move_bytes`]: the smallest of the relays, 0 where none has
    /// a cap.
    ///
    /// What the relay of the leg says of its limits in `ready` counts for the
    /// session that starts on it, and what each other relay said on an earlier
    /// leg: a caller needs no kept page of a relay. A session keeps its window
    /// when it goes on at another relay, so a relay that said nothing yet counts
    /// as before.
    pub async fn start(&self, settings: Settings) -> Result<Session, NotStarted> {
        self.start_early(settings, &[]).await
    }

    /// [`Several::start`], with the `first` bytes of the session in the opening
    /// of the layer, a round trip sooner ([`pod_session::early`]). A relay that
    /// gives way to the next one can have given them to the node already, so
    /// give bytes that do no harm twice.
    pub async fn start_early(&self, settings: Settings, first: &[u8]) -> Result<Session, NotStarted> {
        self.started(settings, &mut Early::new(tokio::io::empty()), Some(first)).await
    }

    /// [`Several::start`], and `app` is read while the leg opens. Its first line
    /// of SSH goes with the opening when it is there by then, and nothing waits
    /// for it. Any other bytes stay in `app`, which goes to [`Session::carry`]
    /// after a start and has each byte after a failed one.
    pub async fn start_beside<A>(&self, settings: Settings, app: &mut Early<A>) -> Result<Session, NotStarted>
    where
        A: AsyncRead + Unpin,
    {
        let session = self.started(settings, app, None).await?;
        // Nothing reads `app` from the opening on: this is the line that went.
        app.went(ssh_line(app.held()).len());
        Ok(session)
    }

    /// `given` goes with the opening, else the first line of SSH in `app`.
    async fn started<A>(
        &self,
        settings: Settings,
        app: &mut Early<A>,
        given: Option<&[u8]>,
    ) -> Result<Session, NotStarted>
    where
        A: AsyncRead + Unpin,
    {
        let legs = Arc::new(Legs::new(self.relays.clone(), self.replacement_wait));
        let mut last = None;
        for _ in 0..self.relays.count() {
            let link = match app.beside(legs.open(false)).await {
                Ok(Some(link)) => link,
                Ok(None) => break,
                Err(missed) => return Err(last.unwrap_or(NotStarted::Missed(missed))),
            };
            let first = given.unwrap_or_else(|| ssh_line(app.held()));
            match client::start_early(link, self.now(settings), &mut OsEntropy, first).await {
                Ok(client) => {
                    legs.took(false);
                    return Ok(Session { client, legs });
                }
                Err(e @ (ClientError::Io(_) | ClientError::Timeout)) => last = Some(NotStarted::Layer(e)),
                // The node's own answer: another relay brings the same.
                Err(e) => return Err(NotStarted::Layer(e)),
            }
            legs.learn().await;
        }
        Err(last.unwrap_or_else(|| NotStarted::Over(self.relays.over())))
    }

    /// What each relay of [`Config::places`] said of its limits in the `ready` of
    /// its last leg; nothing for a relay with no leg yet, and for one of before.
    pub fn said(&self) -> Vec<Said> {
        self.relays.limits()
    }

    /// Give the relay at `at` of [`Config::places`] a new pair of the node:
    /// each session that runs, and each new one, takes `part` for its next
    /// leg there, also when the old pair was over. A node makes a new pair
    /// after its relay lost the old one. Give it before the pair of the last
    /// other relay ends: a session with no pair left ends. `Err` when there
    /// is no such place, when `part` is of another relay, and when its
    /// connect token is of one use.
    pub fn replace(&self, at: usize, part: OperatorPart) -> Result<(), String> {
        self.relays.replace(at, part)
    }
}

/// One stream over the relays of a [`Several`], from [`Several::start`].
pub struct Session {
    client: Client<Link>,
    legs: Arc<Legs>,
}

impl Session {
    /// What the layer found at the node, and the session's id.
    pub fn client(&self) -> &Client<Link> {
        &self.client
    }

    /// The session's legs, which say what relay carries it while
    /// [`Session::carry`] runs.
    pub fn legs(&self) -> Arc<Legs> {
        self.legs.clone()
    }

    /// The session's hearing is `hearing` ([`Client::with_hearing`]).
    pub fn with_hearing(self, hearing: Arc<Hearing>) -> Session {
        Session { client: self.client.with_hearing(hearing), legs: self.legs }
    }

    /// Carry `app` in the session until it ends. `note` hears each loss,
    /// attempt, move and resume. The end waits for the last leg to give the
    /// node its last records, 2 s at most, so that a program can exit after
    /// it: a node that misses them keeps the session's place for as long as
    /// it keeps a lost one.
    pub async fn carry<A, N>(self, app: A, mut note: N) -> client::Outcome
    where
        A: AsyncRead + AsyncWrite + Unpin + Send,
        N: FnMut(Note),
    {
        let Session { client, legs } = self;
        let legs: &Legs = &legs;
        let connect = |ended: &Ended| {
            let moving = matches!(ended.end, End::Moving);
            async move { legs.next(moving).await }
        };
        let heard = |step: Note| {
            legs.heard(&step);
            note(step);
        };
        // On the heap: the layer's future is larger than a small thread's
        // stack in a debug build.
        let outcome = Box::pin(resume::run(client, app, connect, heard, &mut OsEntropy)).await;
        legs.last().await;
        outcome
    }
}

#[cfg(test)]
mod tests;
