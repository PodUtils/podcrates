//! An operator's session of the resumable layer over several relays: the
//! node holds a pair at each of them, and each leg of the session goes to one
//! ([`Several`]). A pair is of one relay alone, so a relay that is gone takes
//! its pair with it; the session is the node's, which keeps it for a resume
//! on a leg of any relay ([`super::Layered::beside`]).
//!
//! The order of the relays, for each new leg:
//!
//! * a move, or a spare beside a silent leg, asks the relay of the last leg
//!   first;
//! * after a loss, the relay after it in the list goes first: a relay can
//!   take a leg while the node is no longer joined there, and the same
//!   relay again would give the same;
//! * the next one starts when the one before it failed, or said nothing for
//!   [`crate::failover::STAGGER`], and the first that opens is kept;
//! * a relay whose Close ends the pair (`1001 pair expired`, `1001 operator
//!   stopped reverse relay`), or names a fault of this side's bytes, is not
//!   asked again. When each relay is so, the session ends with the words.
//!
//! Each leg opens with the pair's connect token, not with a token of one leg
//! ([`super::legs`]): a node registers those at one relay.

use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use pod_core::abort::AbortOnDrop;
use pod_session::client::{self, Client, ClientError, Unheard};
use pod_session::resume::{self, Next, Note};
use pod_session::{Ask, End, Ended, OsEntropy, Settings};
use pod_ws::{ConnectError, Trust};
use tokio::io::{AsyncRead, AsyncWrite, DuplexStream};
use tokio::task::JoinHandle;

use super::closes::{self, RelayClose};
use super::operator::{self, OperatorConfig, OperatorLimits, Outcome};
use super::wire::Wire;
use crate::context::Context;
use crate::failover::{Attempt, Mode, race};
use crate::pair::OperatorPart;

/// Each direction of the pipe between a leg and the layer.
const PIPE: usize = 256 * 1024;
/// How long a lost leg may take to say how it ended; past it, the leg is
/// dropped, and its relay is asked again.
const SAYS_WITHIN: Duration = Duration::from_secs(1);
/// How long a leg waits for the node to end it, where the caller's limits
/// name no time: more than the 30 s of the far end's handshake.
pub const NODE_ENDS: Duration = Duration::from_secs(35);

/// What the legs open with.
pub struct Config {
    /// The operator's part of the node's pair at each relay, in the order in
    /// which the relays are asked.
    pub parts: Vec<OperatorPart>,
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

/// The legs of one session over the relays of [`Config::parts`].
pub struct Several {
    config: Arc<Config>,
    state: Mutex<State>,
}

struct State {
    /// The relay of the last leg that opened.
    at: usize,
    /// That leg, until it is lost.
    leg: Option<(usize, JoinHandle<Outcome>)>,
    /// Why a relay is not asked again.
    over: Vec<Option<String>>,
}

/// No relay opened a leg: each one asked, with its error.
#[derive(Debug)]
pub struct Missed(pub Vec<(String, ConnectError)>);

impl Missed {
    /// Whether each relay gave an answer that it would give again.
    pub fn is_final(&self) -> bool {
        let again = |e: &ConnectError| crate::forward_layer::client::refused_for_good(e);
        self.0.iter().all(|(_, e)| again(e) || matches!(e, ConnectError::Config(_)))
    }
}

impl std::fmt::Display for Missed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, (relay, e)) in self.0.iter().enumerate() {
            let apart = if i == 0 { "" } else { "; " };
            write!(f, "{apart}{relay}: {e}")?;
        }
        Ok(())
    }
}

/// Why no session started.
#[derive(Debug)]
pub enum NotStarted {
    /// No relay opened a leg.
    Missed(Missed),
    /// Legs opened, and the node was behind none of them.
    NoNode(Unheard),
    /// The layer's handshake failed on the last leg that opened.
    Layer(ClientError),
    /// Each relay's pair is over, with the words of each.
    Over(String),
}

impl std::fmt::Display for NotStarted {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotStarted::Missed(missed) => write!(f, "no relay opened a leg: {missed}"),
            NotStarted::NoNode(why) => write!(f, "no relay reached the node: {why}"),
            NotStarted::Layer(e) => write!(f, "{e}"),
            NotStarted::Over(why) => write!(f, "no relay holds the node's pair: {why}"),
        }
    }
}

impl std::error::Error for NotStarted {}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The relays to ask, in order: from the relay `at` of the last leg when
/// `moving`, else from the one after it, without each that is over.
fn order(at: usize, moving: bool, over: &[Option<String>]) -> Vec<usize> {
    let n = over.len();
    let first = if moving { at } else { at + 1 };
    (0..n).map(|i| (first + i) % n).filter(|i| over[*i].is_none()).collect()
}

/// The Close of a leg that ended so, when no new leg of its relay can carry
/// the session on.
fn ends_the_pair(outcome: Outcome) -> Option<String> {
    let (Outcome::Ended { code, reason } | Outcome::NeverReady { code: Some(code), reason }) = outcome else {
        return None;
    };
    let words = format!("relay close {code}: {}", pod_core::text::one_line(&reason));
    (!closes::resumes(&RelayClose { code, reason, clean: true })).then_some(words)
}

impl Config {
    /// One leg to the relay `at`: the layer's end of its pipe, and its task.
    async fn leg(&self, at: usize) -> Result<(DuplexStream, AbortOnDrop<Outcome>), ConnectError> {
        let part = &self.parts[at];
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
        let (link, leg) = tokio::io::duplex(PIPE);
        let task = operator::start(&config, leg).await?;
        Ok((link, AbortOnDrop::new(task)))
    }
}

impl Several {
    /// The legs over the relays of `config`; `Err` when it names none.
    pub fn new(mut config: Config) -> Result<Several, String> {
        let n = config.parts.len();
        if n == 0 {
            return Err("a session needs the node's pair at one relay at least".into());
        }
        config.limits.node_ends.get_or_insert(NODE_ENDS);
        // The first leg asks the relay after the last one: the first.
        let state = State { at: n - 1, leg: None, over: vec![None; n] };
        Ok(Several { config: Arc::new(config), state: Mutex::new(state) })
    }

    /// The place in [`Config::parts`] of the relay of the last leg that
    /// opened; the last place before the first leg.
    pub fn at(&self) -> usize {
        lock(&self.state).at
    }

    /// Start a new session of the layer with `settings`: on the first relay
    /// that reaches the node, each asked once at least. A relay that takes
    /// the leg and has no node gives way to the next one, as one that is
    /// down does.
    pub async fn start(&self, settings: Settings) -> Result<Client<DuplexStream>, NotStarted> {
        let mut last = None;
        for _ in 0..self.config.parts.len() {
            let order = self.order(false);
            if order.is_empty() {
                return Err(NotStarted::Over(self.over()));
            }
            let link = match self.open(order).await {
                Ok(link) => link,
                Err(missed) => return Err(last.unwrap_or(NotStarted::Missed(missed))),
            };
            last = Some(match client::greeted(link).await {
                Ok(greeted) => match greeted.unheard() {
                    Some(why) => NotStarted::NoNode(why),
                    None => match greeted.start(Ask::New, settings, &mut OsEntropy).await {
                        Ok(client) => return Ok(client),
                        Err(e @ (ClientError::Io(_) | ClientError::Timeout)) => NotStarted::Layer(e),
                        // The node's own answer: another relay brings the same.
                        Err(e) => return Err(NotStarted::Layer(e)),
                    },
                },
                Err(e) => NotStarted::Layer(e),
            });
            self.learn().await;
        }
        // The list is not empty, so a leg failed.
        Err(last.unwrap_or(NotStarted::NoNode(Unheard::Closed)))
    }

    /// The next leg of the session, as [`resume::run`] asks for it: after a
    /// loss, or `moving`, beside a leg that goes on.
    pub async fn next(&self, moving: bool) -> Next<DuplexStream> {
        if !moving {
            self.learn().await;
        }
        let order = self.order(moving);
        if order.is_empty() {
            return Next::Stop(self.over());
        }
        match self.open(order).await {
            Ok(link) => Next::Link(link),
            Err(missed) if missed.is_final() => Next::Stop(missed.to_string()),
            Err(missed) => Next::Retry(missed.to_string()),
        }
    }

    fn order(&self, moving: bool) -> Vec<usize> {
        let state = lock(&self.state);
        order(state.at, moving, &state.over)
    }

    /// Why no relay is asked: the words of each.
    fn over(&self) -> String {
        let state = lock(&self.state);
        let each = self.config.parts.iter().zip(&state.over);
        let words = each.filter_map(|(part, why)| Some(format!("{}: {}", part.relay.name(), why.as_ref()?)));
        words.collect::<Vec<_>>().join("; ")
    }

    /// A leg to the first relay of `order` that opens one.
    async fn open(&self, order: Vec<usize>) -> Result<DuplexStream, Missed> {
        let start = |i: usize| {
            let (config, at) = (self.config.clone(), order[i]);
            async move { Attempt { result: config.leg(at).await, notes: Vec::new() } }
        };
        // An error of one relay says nothing of the next one.
        let stops = |_: &ConnectError| false;
        // The legs that are not kept end as this drops them.
        let raced = race(order.len(), Mode::Staggered, start, stops, &mut |_: &str| {}).await;
        let Some((i, (link, task))) = raced.kept else {
            let named = |(i, e): (usize, ConnectError)| (self.config.parts[order[i]].relay.name(), e);
            return Err(Missed(raced.failed.into_iter().map(named).collect()));
        };
        let mut state = lock(&self.state);
        state.at = order[i];
        // A leg that this one replaces ends by itself: the old leg of a move
        // still carries its last records.
        state.leg = Some((order[i], task.into_inner()));
        Ok(link)
    }

    /// How the lost leg ended: a Close that ends its pair takes its relay out
    /// of the order. A leg that does not end, as the layer found its relay
    /// silent, is dropped, so that the relay frees its place.
    async fn learn(&self) {
        let lost = lock(&self.state).leg.take();
        let Some((at, mut task)) = lost else { return };
        match tokio::time::timeout(SAYS_WITHIN, &mut task).await {
            Ok(Ok(outcome)) => {
                if let Some(why) = ends_the_pair(outcome) {
                    lock(&self.state).over[at] = Some(why);
                }
            }
            Ok(Err(_)) => {}
            Err(_) => task.abort(),
        }
    }
}

/// Carry `app` in `client`'s session, which [`Several::start`] gave, on legs
/// of `several` until it ends. `note` hears each loss, attempt, move and
/// resume.
pub async fn carry<A, N>(several: &Several, client: Client<DuplexStream>, app: A, note: N) -> client::Outcome
where
    A: AsyncRead + AsyncWrite + Unpin + Send,
    N: FnMut(Note),
{
    let connect = |ended: &Ended| {
        let moving = matches!(ended.end, End::Moving);
        async move { several.next(moving).await }
    };
    // On the heap: the layer's future is larger than a small thread's stack
    // in a debug build.
    Box::pin(resume::run(client, app, connect, note, &mut OsEntropy)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loss_asks_the_next_relay_first_and_a_move_the_same_one() {
        let none = [None, None, None];
        assert_eq!(order(2, false, &none), [0, 1, 2], "the first leg asks the list in its order");
        assert_eq!(order(0, false, &none), [1, 2, 0]);
        assert_eq!(order(0, true, &none), [0, 1, 2]);
        let one_over = [None, Some("over".to_string()), None];
        assert_eq!(order(0, false, &one_over), [2, 0], "a relay whose pair is over is not asked");
        assert_eq!(order(1, true, &one_over), [2, 0]);
        assert_eq!(order(0, false, &[None]), [0], "one relay is asked again");
        assert!(order(0, false, &[Some("over".to_string())]).is_empty());
    }

    #[test]
    fn a_close_of_the_pair_ends_its_relay_and_a_lost_leg_does_not() {
        let ended = |code: u16, reason: &str| ends_the_pair(Outcome::Ended { code, reason: reason.into() });
        assert_eq!(ended(1001, "pair expired").as_deref(), Some("relay close 1001: pair expired"));
        assert!(ended(1001, "operator stopped reverse relay").is_some());
        let lost = [
            (1006, "the relay connection broke"),
            (1009, "session byte cap"),
            (1011, "node disconnected"),
            (1012, "relay restarting"),
            (1013, "node open timeout"),
        ];
        for (code, reason) in lost {
            assert_eq!(ended(code, reason), None, "{code} {reason}");
        }
        let never = Outcome::NeverReady { code: Some(1011), reason: "node unavailable".into() };
        assert_eq!(ends_the_pair(never), None);
        assert_eq!(ends_the_pair(Outcome::LocalEnd), None);
    }

    #[test]
    fn a_miss_is_final_when_each_relay_would_say_the_same_again() {
        let refused = || ConnectError::Refused { status: 403, body: "reverse: forbidden".into(), relay: true };
        let late = ConnectError::Timeout { step: "connect", after: Duration::from_secs(20) };
        assert!(Missed(vec![("a".into(), refused()), ("b".into(), refused())]).is_final());
        let one = Missed(vec![("a".into(), refused()), ("b".into(), late)]);
        assert!(!one.is_final(), "the relay that said nothing can come back");
        let words = one.to_string();
        assert!(words.starts_with("a: ") && words.contains("; b: "), "{words}");
    }
}
