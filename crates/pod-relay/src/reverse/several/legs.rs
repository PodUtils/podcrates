//! The relays of a [`super::Several`], and the legs of one session over
//! them: what relay is asked next, the leg that carries the session, and what
//! the end of a leg says of its relay.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pod_session::client::{self, Rewound};
use pod_session::resume::{Next, Note};
use pod_ws::Trust;
use tokio::io::DuplexStream;
use tokio::task::JoinHandle;
use tokio::time::Instant;

use super::super::closes::{self, RelayClose, SessionAction};
use super::super::operator::{self, OperatorConfig, OperatorLimits, Outcome};
use super::super::wire::Wire;
use super::{Config, Miss, Missed};
use crate::context::Context;
use crate::failover::{Attempt, Mode, race};
use crate::pair::OperatorPart;
use crate::relay::Relay;

/// A leg's end of the layer, with the node's greeting still to read.
pub type Link = Rewound<DuplexStream>;

/// Each direction of the pipe between a leg and the layer.
const PIPE: usize = 256 * 1024;
/// How long a lost leg may take to say how it ended; past it, the leg is
/// dropped, and its relay is asked again.
const SAYS_WITHIN: Duration = Duration::from_secs(1);
/// How long the end of a session waits for its last leg to end.
const LAST_LEG: Duration = Duration::from_secs(2);
/// A leg that a loss brought and that carried the session for less than this
/// is a failed attempt: the next leg waits a backoff, which grows with each
/// such leg in a row. A leg that lived longer sets it back.
pub const LIVED: Duration = Duration::from_secs(10);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The relays to ask, in order: from the relay `at` of the last leg when
/// `moving`, else from the one after it, without each that is over.
pub(super) fn order(at: usize, moving: bool, over: &[Option<String>]) -> Vec<usize> {
    let n = over.len();
    let first = if moving { at } else { at + 1 };
    (0..n).map(|i| (first + i) % n).filter(|i| over[*i].is_none()).collect()
}

/// Why `part` cannot carry a session, when its connect token takes one
/// upgrade alone.
pub(super) fn asked_once(part: &OperatorPart) -> Option<String> {
    part.once.then(|| {
        format!(
            "the pair at {} has a connect token of one use, and a session over several relays opens more legs than \
             one: make the pair with no \"once\"",
            part.relay.name()
        )
    })
}

/// How a leg ended: the words of it, when it gave any, and whether the pair
/// of its relay is over.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Said {
    pub words: Option<String>,
    pub over: bool,
}

/// What `outcome` says. Only a pair that its relay stopped or that expired is
/// over: each other Close, also one that names a fault of the bytes or that no
/// row knows, says nothing of the next leg.
pub(super) fn said_of(outcome: Outcome) -> Said {
    let (code, reason) = match outcome {
        Outcome::Ended { code, reason } | Outcome::Interrupted { code, reason } => (Some(code), reason),
        Outcome::NeverReady { code, reason } => (code, reason),
        Outcome::LocalEnd => return Said::default(),
    };
    let line = pod_core::text::one_line(&reason);
    let Some(code) = code else { return Said { words: Some(line), over: false } };
    let action = closes::classify(&RelayClose { code, reason, clean: true }).session;
    let over = matches!(action, SessionAction::Stop | SessionAction::MintNewPair | SessionAction::LeftNet);
    Said { words: Some(format!("relay close {code}: {line}")), over }
}

/// The node's pair at one relay.
struct Held {
    part: Arc<OperatorPart>,
    /// Why the relay is not asked again: its pair is over.
    over: Option<String>,
    /// What the relay said of its limits on its last leg that got ready.
    limits: super::Said,
}

/// The relays, shared by each session over them.
pub(super) struct Relays {
    held: Mutex<Vec<Held>>,
    trust: Trust,
    ctx: Context,
    timeout: Duration,
    limits: OperatorLimits,
    wire: Wire,
}

/// One leg that opened.
struct Leg {
    /// Its relay's place.
    at: usize,
    /// The pair that it opened with.
    part: Arc<OperatorPart>,
    task: JoinHandle<Outcome>,
}

impl Relays {
    pub(super) fn new(config: Config) -> Relays {
        let Config { places, trust, ctx, timeout, limits, wire } = config;
        let held = places.into_iter().map(|place| Held {
            part: Arc::new(place.part),
            over: None,
            limits: super::Said::default(),
        });
        let held = held.collect();
        Relays { held: Mutex::new(held), trust, ctx, timeout, limits, wire }
    }

    pub(super) fn count(&self) -> usize {
        lock(&self.held).len()
    }

    /// The relays to ask, as [`order`] gives them, with their pairs of now.
    fn ask(&self, at: usize, moving: bool) -> Vec<(usize, Arc<OperatorPart>)> {
        let held = lock(&self.held);
        let over: Vec<Option<String>> = held.iter().map(|h| h.over.clone()).collect();
        order(at, moving, &over).into_iter().map(|i| (i, held[i].part.clone())).collect()
    }

    /// Why no relay is asked: the words of each.
    pub(super) fn over(&self) -> String {
        let held = lock(&self.held);
        let words = held.iter().filter_map(|h| Some(format!("{}: {}", h.part.relay.name(), h.over.as_ref()?)));
        words.collect::<Vec<_>>().join("; ")
    }

    pub(super) fn replace(&self, at: usize, part: OperatorPart) -> Result<(), String> {
        if let Some(why) = asked_once(&part) {
            return Err(why);
        }
        let mut held = lock(&self.held);
        let count = held.len();
        let Some(place) = held.get_mut(at) else {
            return Err(format!("there is no relay at place {at} of {count}"));
        };
        let (old, new): (&Relay, &Relay) = (&place.part.relay, &part.relay);
        if old != new {
            return Err(format!("the pair at place {at} is of {}, and the new one is of {}", old.name(), new.name()));
        }
        // The relay is the same one, and so are its limits.
        *place = Held { part: Arc::new(part), over: None, limits: place.limits };
        Ok(())
    }

    /// What each relay said of its limits, in the order of the places.
    pub(super) fn limits(&self) -> Vec<super::Said> {
        lock(&self.held).iter().map(|held| held.limits).collect()
    }

    /// The relay `at` said `limits` in the `ready` of a leg.
    pub(super) fn hear(&self, at: usize, limits: super::Said) {
        if let Some(held) = lock(&self.held).get_mut(at) {
            held.limits = limits;
        }
    }

    /// The pair `part` of the relay `at` is over. A pair that took its place
    /// since is not.
    fn ended(&self, at: usize, part: &Arc<OperatorPart>, words: &str) {
        let mut held = lock(&self.held);
        if let Some(place) = held.get_mut(at).filter(|place| Arc::ptr_eq(&place.part, part)) {
            place.over = Some(words.to_string());
        }
    }

    /// How `leg` ended, within `within`; `None` when it goes on.
    async fn said(&self, leg: &mut Leg, within: Duration) -> Option<Said> {
        let ended = tokio::time::timeout(within, &mut leg.task).await.ok()?;
        let said = ended.map(said_of).unwrap_or_default();
        if said.over {
            self.ended(leg.at, &leg.part, said.words.as_deref().unwrap_or_default());
        }
        Some(said)
    }

    /// One leg to the relay `at`, once the node behind it greets. A drop of
    /// this future ends a leg that opened as the layer ends one: its link
    /// ends, and the leg goes on until the node closed it, as an operator
    /// that leaves under the node's data can end the node's whole socket.
    async fn leg(self: Arc<Relays>, at: usize, part: Arc<OperatorPart>) -> Result<(Link, Leg), Miss> {
        let config = OperatorConfig {
            relay: &part.relay,
            name: &part.name,
            connect_token: part.connect_token(),
            trust: &self.trust,
            ctx: &self.ctx,
            timeout: self.timeout,
            limits: self.limits,
            wire: self.wire,
        };
        let (link, end) = tokio::io::duplex(PIPE);
        let (task, mut heard) = operator::start_hearing(&config, end).await.map_err(Miss::Connect)?;
        let mut leg = Leg { at, part: part.clone(), task };
        let why = match client::greeted(link).await {
            Ok(greeted) => match greeted.unheard() {
                None => {
                    // Said before the greeting came through the pipe. A relay that
                    // says nothing now has no word of before either.
                    if let Ok(said) = heard.try_recv() {
                        self.hear(at, said);
                    }
                    return Ok((greeted.rewound(), leg));
                }
                Some(why) => why.to_string(),
            },
            Err(e) => e.to_string(),
        };
        let said = self.said(&mut leg, SAYS_WITHIN).await.unwrap_or_default();
        Err(Miss::Unheard { why: said.words.unwrap_or(why), over: said.over })
    }
}

/// The backoff of legs that end soon after they took the session.
#[derive(Debug, Default)]
pub(super) struct Soon {
    /// When a leg took the session after a loss; `None` for the first leg
    /// and the leg of a move.
    since: Option<Instant>,
    /// How many such legs in a row ended within [`LIVED`].
    times: u32,
}

impl Soon {
    /// A leg took the session at `now`.
    pub(super) fn took(&mut self, after_loss: bool, now: Instant) {
        self.since = after_loss.then_some(now);
        if !after_loss {
            self.times = 0;
        }
    }

    /// The leg that carries the session is lost at `now`: how many legs in a
    /// row ended soon, for the backoff; 0 for no wait.
    pub(super) fn lost(&mut self, now: Instant) -> u32 {
        let Some(since) = self.since.take() else { return 0 };
        self.times = if now.duration_since(since) < LIVED { self.times.saturating_add(1) } else { 0 };
        self.times
    }
}

/// The legs of one session.
pub struct Legs {
    relays: Arc<Relays>,
    state: Mutex<State>,
}

struct State {
    /// The relay that the next order goes from.
    at: usize,
    /// The leg that carries the session, until it is lost.
    leg: Option<Leg>,
    /// The newest leg, while it did not take the session.
    beside: Option<Leg>,
    soon: Soon,
}

impl Legs {
    pub(super) fn new(relays: Arc<Relays>) -> Legs {
        // The first leg asks the relay after the last one: the first.
        let at = relays.count().saturating_sub(1);
        Legs { relays, state: Mutex::new(State { at, leg: None, beside: None, soon: Soon::default() }) }
    }

    /// The place in [`Config::places`] of the relay that carries the session,
    /// or of the last one that did.
    pub fn at(&self) -> usize {
        lock(&self.state).at
    }

    /// A leg to the first relay whose node greets, in the order of a move
    /// when `moving`, else of a loss; `None` when each relay's pair is over.
    pub(super) async fn open(&self, moving: bool) -> Result<Option<Link>, Missed> {
        let asked = self.relays.ask(self.at(), moving);
        if asked.is_empty() {
            return Ok(None);
        }
        let start = |i: usize| {
            let (relays, (at, part)) = (self.relays.clone(), asked[i].clone());
            async move { Attempt { result: relays.leg(at, part).await, notes: Vec::new() } }
        };
        // An error of one relay says nothing of the next one.
        let stops = |_: &Miss| false;
        // The links that are not kept end as this drops them.
        let raced = race(asked.len(), Mode::Staggered, start, stops, &mut |_: &str| {}).await;
        let Some((_, (link, leg))) = raced.kept else {
            let named = |(i, miss): (usize, Miss)| (asked[i].1.relay.name(), miss);
            return Err(Missed(raced.failed.into_iter().map(named).collect()));
        };
        lock(&self.state).beside = Some(leg);
        Ok(Some(link))
    }

    /// The next leg of the session, as `resume::run` asks for it: after a
    /// loss, or `moving`, beside a leg that goes on.
    pub(super) async fn next(&self, moving: bool) -> Next<Link> {
        if moving {
            // One leg beside the old one at a time: the one before failed.
            lock(&self.state).beside = None;
        } else {
            let soon = lock(&self.state).soon.lost(Instant::now());
            let pause = async {
                if soon > 0 {
                    tokio::time::sleep(pod_core::backoff::backoff(soon)).await;
                }
            };
            tokio::join!(self.learn(), pause);
        }
        match self.open(moving).await {
            Ok(Some(link)) if moving && self.stays() => Next::SameRelay(link),
            Ok(Some(link)) => Next::Link(link),
            Ok(None) => Next::Stop(self.relays.over()),
            Err(missed) if missed.is_final() => Next::Stop(missed.to_string()),
            Err(missed) => Next::Retry(missed.to_string()),
        }
    }

    /// Whether the newest leg goes over the relay that carries the session.
    fn stays(&self) -> bool {
        let state = lock(&self.state);
        state.beside.as_ref().is_some_and(|leg| leg.at == state.at)
    }

    /// The newest leg took the session: after a loss, or as its first leg or
    /// that of a move. A leg that it replaces ends by itself, as the old leg
    /// of a move still carries its last records.
    pub(super) fn took(&self, after_loss: bool) {
        let mut state = lock(&self.state);
        if let Some(leg) = state.beside.take() {
            state.at = leg.at;
            state.leg = Some(leg);
        }
        state.soon.took(after_loss, Instant::now());
    }

    /// What a step of the session says of its legs.
    pub(super) fn heard(&self, step: &Note) {
        match step {
            Note::Resumed { .. } => self.took(true),
            Note::Moved { .. } => self.took(false),
            // The old leg goes on.
            Note::SpareClosed { .. } | Note::MoveFailed { .. } => lock(&self.state).beside = None,
            _ => {}
        }
    }

    /// The leg that carried the session, and one that did not take it; the
    /// next order goes from the later one's relay.
    fn take(&self) -> (Option<Leg>, Option<Leg>) {
        let mut state = lock(&self.state);
        let (leg, beside) = (state.leg.take(), state.beside.take());
        if let Some(last) = beside.as_ref().or(leg.as_ref()) {
            state.at = last.at;
        }
        (leg, beside)
    }

    /// `leg`, when it does not end within `within`.
    async fn goes_on(&self, leg: Option<Leg>, within: Duration) -> Option<Leg> {
        let mut leg = leg?;
        let said = self.relays.said(&mut leg, within).await;
        said.is_none().then_some(leg)
    }

    /// How the lost leg ended: a Close that ends its pair takes its relay out
    /// of the order. A lost leg that does not end, as the layer found its
    /// relay silent, is dropped, so that the relay frees its place.
    pub(super) async fn learn(&self) {
        let (lost, failed) = self.take();
        let (lost, _) = tokio::join!(self.goes_on(lost, SAYS_WITHIN), self.goes_on(failed, SAYS_WITHIN));
        if let Some(lost) = lost {
            lost.task.abort();
        }
    }

    /// The session ended: wait for its last leg, [`LAST_LEG`] at most, which
    /// still carries this side's last records. A leg that takes longer goes on.
    pub(super) async fn last(&self) {
        let (leg, beside) = self.take();
        tokio::join!(self.goes_on(leg, LAST_LEG), self.goes_on(beside, LAST_LEG));
    }
}
