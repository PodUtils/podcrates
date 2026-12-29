//! The node of a pair: one WebSocket to `/v1/node/<name>`, kept up, and the
//! actions for each way it can end (`docs/reverse.md`, "Node").

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use pod_ws::client::{ConnectError, Endpoint, WsClientConfig};
use pod_ws::{DialError, Trust};

use crate::context::Context;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::time::Instant;

use super::closes::RelayClose;
use super::framing::SessionId;
pub use super::node_words::{held_line, is_no_road, no_road_line, refused_upgrade, stopping_words};
use super::node_words::{refused_token, unreached};
use super::older::{Older, STANDS_BACK};
use super::said::Said;
use super::serve::{End, Settings, serve_on};
use super::step::{By, Step};
use super::watch::Answers;
use super::wire::{self, Socket, Wire};
use crate::pair::Pair;
use crate::pair::renew::own::{Own, Renewer};

/// The local side of a session, as a handler opens it.
pub type Opening<S> = Pin<Box<dyn Future<Output = Result<S, String>> + Send>>;

/// Lets a session's client in, and says whether the node has room for it:
/// the resumable layer's admission (podssh T-300).
pub type Admit = Box<dyn FnOnce() -> bool + Send>;

/// Why a client that the node would let in is not: the budget is full.
pub const NO_ROOM: &str = "this node keeps as many sessions as its budget allows";

/// What a node does with each session that the relay opens: a byte stream to
/// carry, or a reason to refuse it. The node carries bytes only; what they
/// mean is the handler's (`docs/architecture.md`).
pub trait Handler: Send + Sync + 'static {
    type Stream: AsyncRead + AsyncWrite + Send + Unpin + 'static;
    fn open(&self, id: SessionId) -> Opening<Self::Stream>;

    /// [`Handler::open`] under the resumable layer, which keeps the session
    /// for a resume once `admit` let its client in. A handler that checks
    /// no client lets it in at once; one that checks a key, once the key is
    /// let in.
    fn open_admitted(&self, id: SessionId, admit: Admit) -> Opening<Self::Stream> {
        if admit() { self.open(id) } else { Box::pin(async { Err(NO_ROOM.to_string()) }) }
    }

    /// The bytes that may wait for a session's local side before the node
    /// takes it for stalled and ends the session. A handler with its own
    /// flow control holds its window, so that a slow local side is not
    /// taken for a stopped one.
    fn queue_bytes(&self) -> usize {
        QUEUE_BYTES
    }

    /// The node's socket, whose role registers tokens of one leg (podssh T-615), or
    /// `None` once it ended; each socket says so at its `hello`. Only the
    /// resumable layer passes it on ([`Handler::registers`]), as a session
    /// with no layer has no later leg.
    fn attach(&self, _frames: Option<pod_e2e::legs::Frames>) {}

    /// Where the tokens of one leg of the sessions that this handler lets
    /// in go: a handler of the end-to-end channel above the layer registers
    /// them there.
    fn registers(&self, _frames: Option<pod_e2e::legs::Frames>) {}

    /// The role took the token of one leg of `digest` (hex) for an
    /// operator's upgrade: the handler that registered it registers the next.
    fn spent(&self, _digest: &str) {}

    /// The pace of the relay's liveness offer at each `hello` of the node's
    /// socket, or `None` for no offer. Only the resumable layer reads it: it
    /// sends no `PING` of its own while an offer holds.
    fn liveness(&self, _pace: Option<std::time::Duration>) {}

    /// The window of a link of the layer at the relay of the node's socket
    /// ([`crate::relay::reverse_window`]), before each socket serves; `None`
    /// where the relay published nothing. Only the resumable layer reads it.
    fn window(&self, _published: Option<usize>) {}

    /// What the relay said of its limits in the `hello` of the socket that
    /// serves, after [`Handler::window`], and goes before it. Only the resumable
    /// layer reads it; a handler around another one passes it on.
    fn limits_said(&self, _said: Said) {}

    /// The relay ended a session of the node's socket with [`BACKPRESSURE`]:
    /// more bytes waited for its operator than the relay holds. Only the
    /// resumable layer reads it.
    fn backpressure(&self) {}
}

/// The reason of a relay's close of a session whose operator reads too slowly
/// for what the relay holds.
pub const BACKPRESSURE: &str = "relay backpressure";

/// The bytes that may wait for a local side with no flow control of its own:
/// the relay has none for one session, so a stalled one ends.
pub const QUEUE_BYTES: usize = 1 << 20;

/// Asked when the pair expires; a new pair to go on with, or `None` to stop.
pub type RepairHook = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Option<Pair>> + Send>> + Send + Sync>;

/// What a node runs with.
pub struct NodeConfig<'a> {
    pub pair: Pair,
    /// The label that the pair is stored under, deleted when the relay says
    /// that the pair was stopped, while it holds that pair.
    pub label: Option<String>,
    pub trust: &'a Trust,
    /// The way out, the cache and the settings.
    pub ctx: &'a Context,
    /// Bound on connecting.
    pub timeout: Duration,
    pub settings: Settings,
    /// Asked at the expiry for the next pair; none, and an expired pair
    /// ends the node.
    pub repair: Option<RepairHook>,
    /// TLS, except in the tests of an embedder.
    pub wire: Wire,
    /// Lines for the user: `online` at each socket that the relay took,
    /// each `409` with the time left, and each socket that ended or did not
    /// open, with the next try. Each line but `online` comes after a try
    /// that gave no socket, or after the end of one.
    pub say: Option<&'a (dyn Fn(String) + Send + Sync)>,
}

/// Why a node ended. Each is final: a failure that a reconnection repairs is
/// handled inside [`run`].
#[derive(Debug)]
pub enum Exit {
    /// The caller stopped it: each session got `reject`, the socket a Close 1000.
    Stopped,
    /// `409`: another node holds the name, at the first registration; or
    /// the relay held the old socket longer than `Settings::rejoin` after a
    /// loss (podssh T-261), or answered `409` for it longer than
    /// `Settings::lost_hold` (PodUtils/podnet#604; the line of
    /// [`held_line`] said so): the operators' connections reach that socket.
    /// A new pair, or another relay of the pool, serves at once.
    NameInUse,
    /// `1001 operator stopped reverse relay`: the pair is over, and its stored
    /// copy is deleted.
    PairStopped,
    /// `1001 pair expired`, or a `403` after the expiry, with no new pair.
    PairExpired,
    /// A `403` (or a `401`) before the expiry: a stopped pair, a machine that
    /// its net removed, or a wrong token. The words give the refusal and how
    /// the socket before it ended, as the relay said the cause there
    /// (`refused_token`).
    Forbidden(String),
    /// The node cannot connect as it is set up: an unusable proxy setting or
    /// trust store, or a host that plain `ws://` refuses. A reconnection would
    /// repeat it. So would a relay of another dialect of the reverse road, by
    /// its `hello` or its `426` (podssh T-643): the sentence says whom to update.
    /// So would a stream that ended for good (`ConnectError::Ended`).
    Unusable(String),
    /// `503` with `reverse: unavailable`: the relay has its reverse road off
    /// (`/health` says `reverse.enabled: false`). A new socket to this host
    /// gets the same; the caller names another relay. The string is the line
    /// of [`no_road_line`]. A `503` with other words is an overload and gets
    /// the reconnection.
    NoReverseRoad(String),
}

/// What to do after a socket ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    Reconnect,
    Repair,
    Exit(&'static str),
}

/// The action for a Close of the relay (`docs/reverse.md`, "Exit codes", 3):
/// by the code and the reason, never the code alone.
pub fn after_close(close: &RelayClose) -> Next {
    let reason = close.reason.trim().to_ascii_lowercase();
    match close.code {
        1001 if reason == "operator stopped reverse relay" => Next::Exit("stopped"),
        1001 if reason == "pair expired" => Next::Repair,
        1003 | 1009 => Next::Exit("fault"),
        _ => Next::Reconnect,
    }
}

/// A relay's Close of a planned restart (RFC 6455's "Service Restart"), which
/// podssh's relay role sends before it stops (podssh T-255).
pub const RESTART: u16 = 1012;

/// A node connects again at once this often at most: a relay that takes each
/// socket and drops it at once meets the backoff from the second time.
pub const AT_ONCE_EVERY: Duration = Duration::from_secs(10);

/// Whether a node whose socket ended connects again at once (podssh T-255, podssh T-421):
/// after a socket that served, as a restart (`1012`), a drop with no Close
/// and a fault of one frame are no overload; and once each [`AT_ONCE_EVERY`]
/// at most, `last` being when it last went at once.
pub fn again_at_once(served: bool, last: Option<Instant>, now: Instant) -> bool {
    served && last.is_none_or(|at| now.saturating_duration_since(at) >= AT_ONCE_EVERY)
}

/// How a socket that served ended, in the words of the node's line: the
/// relay's restart, a fault of this node's bytes, another Close, or a link
/// that ended with no Close. `None` for a stop of the caller's.
pub fn ended_words(end: &End) -> Option<String> {
    let reason = |text: &str| match pod_core::text::one_line(text) {
        shown if shown.is_empty() => "no reason".to_string(),
        shown => shown,
    };
    Some(match end {
        // The node ends on these: no line of a next try.
        End::Stopped | End::Unread(_) => return None,
        End::Closed(close) if close.code == RESTART => {
            format!("the relay is restarting (relay close {RESTART}: {})", reason(&close.reason))
        }
        End::Closed(close) if matches!(after_close(close), Next::Exit("fault")) => {
            format!("the relay closed the node for a fault of this node: {} {}", close.code, reason(&close.reason))
        }
        End::Closed(close) => {
            format!("the relay closed the node's socket (relay close {}: {})", close.code, reason(&close.reason))
        }
        End::Failed(e) => {
            format!("the link to the relay ended with no Close ({})", pod_core::text::plain(&reason(&e.to_string())))
        }
    })
}

/// Run the node until it ends; reconnect after a broken socket, at once the
/// first time after a socket that served ([`again_at_once`]), else with the
/// jittered backoff of the forward opener, with a line that says how the
/// socket ended. `config.pair` is then the pair that the node ended with: a
/// new one after a re-pair.
///
/// A `409` at the first registration means that another node has the name,
/// or that the relay still holds the socket of the node that ran just before
/// this one: the node connects again for `Settings::first_conflict`, then
/// exits (podssh T-416). After a loss it means that the relay still holds the old
/// socket: the node connects again until `Settings::rejoin` after the loss,
/// as the sessions that the resumable layer keeps wait that long (podssh T-261;
/// rule 6 of `docs/reverse.md`), but for `Settings::lost_hold` of `409` at
/// most (PodUtils/podnet#604).
///
/// A socket that this node lost with no Close is its own: the node asks the
/// relay to replace it (`?replace=1`), so a relay that holds it answers
/// no `409`. While it runs, the node renews its pair ([`Settings::renew`]).
pub async fn run<H, F>(config: &mut NodeConfig<'_>, handler: Arc<H>, stop: F) -> Exit
where
    H: Handler,
    F: Future<Output = ()>,
{
    let own = Own::default();
    let renewal = Box::pin(own.keep(Renewer::of(config)));
    let exit = tokio::select! {
        biased;
        exit = joined(config, handler, stop, &own) => exit,
        never = renewal => match never {},
    };
    own.sync(&mut config.pair);
    exit
}

/// [`run`], with its pair's end in `own`.
async fn joined<H, F>(config: &mut NodeConfig<'_>, handler: Arc<H>, stop: F, own: &Own) -> Exit
where
    H: Handler,
    F: Future<Output = ()>,
{
    let mut stop = Box::pin(stop);
    let mut retry: u32 = 0;
    // How the last socket that served ended.
    let mut last: Option<String> = None;
    // When the node last lost a socket that it held.
    let mut lost: Option<Instant> = None;
    // When the relay first answered `409` to a node that had held no socket.
    let mut first_conflict: Option<Instant> = None;
    // When the relay first answered `409` after the last loss.
    let mut held: Option<Instant> = None;
    // When the node last connected again at once (podssh T-255).
    let mut at_once: Option<Instant> = None;
    let mut older = Older::of(&config.settings);
    let mut answers = Answers::default();
    loop {
        own.sync(&mut config.pair);
        // How the socket ended, when one served this time: the words of the
        // next try's line.
        let mut ended: Option<String> = None;
        // Why no socket opened this time, for the line of the next try: a
        // node that cannot reach its relay says so (call C132).
        let mut failed: Option<String> = None;
        // The time that the window of a `409` still has: the wait before the
        // next try ends with it, so that the next `409` ends the node on time.
        let mut window: Option<Duration> = None;
        // The wait that the relay asked for with a `429`.
        let mut asked: Option<Duration> = None;
        let path = match older.path(&config.pair.name) {
            Ok(path) => path,
            Err(why) => return Exit::Forbidden(why),
        };
        let ws = WsClientConfig {
            endpoint: Endpoint { host: config.pair.relay.host.clone(), port: config.pair.relay.port, path },
            trust: config.trust.clone(),
            server_name: config.pair.relay.host.clone(),
            timeout: config.timeout,
            // A node socket can be quiet for long; pings find a dead one.
            idle_timeout: None,
            way: config.ctx.way.clone(),
            limits: pod_ws::Limits::RELAY,
        };
        let connected = tokio::select! {
            connected = wire::open(config.wire, &ws, config.pair.node_token()) => connected,
            () = &mut stop => return Exit::Stopped,
        };
        let next = match connected {
            Ok(socket) => {
                retry = 0;
                held = None;
                own.joined(&config.pair);
                config.settings.steps.tell(Step::Up);
                // Only now can an operator reach the node: a user, and a
                // test, wait for this line, not for the start.
                if let Some(say) = config.say {
                    let again = if lost.is_some() { " again" } else { "" };
                    say(format!("online{again}: the relay takes this pair's sessions"));
                }
                let (ctx, relay) = (config.ctx, &config.pair.relay);
                let kept = Said::kept(ctx, relay);
                handler.window(kept.queue_bytes.map(|_| kept.window()));
                let (own_side, set) = (handler.clone(), config.settings.clone());
                let end = match socket {
                    Socket::Tls(session) => serve_on(session, own_side, set, &mut stop, &answers, kept).await,
                    #[cfg(feature = "plain-ws")]
                    Socket::Plain(session) => serve_on(session, own_side, set, &mut stop, &answers, kept).await,
                    // A carrier's role takes no node's path (podssh T-595): never
                    // here, but a socket is a socket.
                    Socket::Carrier(session) => serve_on(session, own_side, set, &mut stop, &answers, kept).await,
                };
                if let (Some(say), Some(line)) = (config.say, answers.line()) {
                    say(line.to_string());
                }
                lost = Some(Instant::now());
                ended = ended_words(&end);
                last.clone_from(&ended);
                if let Some(why) = &ended {
                    config.settings.steps.tell(Step::Down { why: why.clone(), by: By::of(&end) });
                }
                if older.ended(&end) {
                    // Said once; then the wait of a `409` for another node.
                    if let Some(say) = config.say {
                        say(STANDS_BACK.to_string());
                    }
                    (lost, first_conflict, ended) = (None, None, None);
                }
                match end {
                    End::Stopped => return Exit::Stopped,
                    // Never a reconnection: the relay would say the same
                    // dialect again, for as long as the node ran (podssh T-643).
                    End::Unread(why) => return Exit::Unusable(why),
                    End::Failed(_) => Next::Reconnect,
                    End::Closed(close) => match after_close(&close) {
                        Next::Exit("stopped") => {
                            // This node's pair only: one stored under the
                            // label since is the next pair (podssh T-395).
                            if let Some(label) = &config.label {
                                let cache = &config.ctx.cache;
                                if matches!(crate::pair::load(cache, label), Ok(Some(kept)) if kept.name == config.pair.name)
                                {
                                    let _ = crate::pair::remove(cache, label);
                                }
                            }
                            return Exit::PairStopped;
                        }
                        // A fault of this node's bytes (1003, 1009) ends the
                        // sessions of this socket, not the node: a server
                        // that only this node reaches must not be locked out
                        // by one frame, and the layer resumes its sessions on
                        // the next socket (podssh T-409). The line says so.
                        Next::Exit(_) => Next::Reconnect,
                        next => next,
                    },
                }
            }
            Err(
                ConnectError::Config(why)
                | ConnectError::Dial(DialError::BadProxy(why) | DialError::InvalidTarget(why)),
            ) => return Exit::Unusable(why),
            Err(e @ ConnectError::Roots(_)) => return Exit::Unusable(e.to_string()),
            Err(ConnectError::Refused { status: 409, .. }) => {
                let (left, why) = match lost {
                    Some(at) => {
                        let rejoin = config.settings.rejoin.saturating_sub(at.elapsed());
                        let since = *held.get_or_insert_with(Instant::now);
                        let hold = config.settings.lost_hold.saturating_sub(since.elapsed());
                        if hold.is_zero() && !rejoin.is_zero() {
                            if let Some(say) = config.say {
                                say(held_line(since.elapsed()));
                            }
                            return Exit::NameInUse;
                        }
                        (rejoin.min(hold), "the node's lost socket")
                    }
                    None => {
                        let since = *first_conflict.get_or_insert_with(Instant::now);
                        (
                            config.settings.first_conflict.saturating_sub(since.elapsed()),
                            "another node's socket, or the socket of the node that ran before this one",
                        )
                    }
                };
                if left.is_zero() {
                    return Exit::NameInUse;
                }
                if let Some(say) = config.say {
                    say(format!("the relay still holds {why} (409); connecting again, for {} s more", left.as_secs()));
                }
                let why = format!("the relay still holds {why} (409)");
                config.settings.steps.tell(Step::Down { why, by: By::Held });
                window = Some(left);
                Next::Reconnect
            }
            // A refused token: `403` by the contract, `401` by another relay;
            // a new socket would hear the same (podnet).
            Err(ConnectError::Refused { status: 401 | 403, .. }) if expired(&config.pair) => Next::Repair,
            Err(ConnectError::Refused { status: status @ (401 | 403), body, .. }) => {
                return Exit::Forbidden(refused_token(status, &body, last.as_deref()));
            }
            // The relay reads another dialect of the reverse road, or takes
            // no upgrade of this node's: the same request gets the same.
            Err(ConnectError::Refused { status: 426, body, .. }) => return Exit::Unusable(refused_upgrade(&body)),
            // The relay's reverse road is off: the same request gets the same.
            Err(ConnectError::Refused { status, body, .. }) if is_no_road(status, &body) => {
                let line = no_road_line();
                if let Some(say) = config.say {
                    say(line.clone());
                }
                return Exit::NoReverseRoad(line);
            }
            // A stream that ended for good: a new socket meets the same end.
            Err(ConnectError::Ended(why)) => return Exit::Unusable(why),
            Err(e) => {
                asked = e.retry_after();
                let why = unreached(&e);
                config.settings.steps.tell(Step::Down { why: why.clone(), by: By::Connect(e) });
                failed = Some(why);
                Next::Reconnect
            }
        };
        match next {
            Next::Repair => {
                let Some(hook) = config.repair.clone() else { return Exit::PairExpired };
                let Some(pair) = hook().await else { return Exit::PairExpired };
                if pair.relay != config.pair.relay {
                    answers = Answers::default();
                }
                config.pair = pair;
                older = Older::of(&config.settings);
            }
            Next::Reconnect => {
                // The first try after a socket that served goes at once: its
                // sessions wait on the layer meanwhile (podssh T-255, podssh T-421).
                let now = Instant::now();
                if again_at_once(ended.is_some(), at_once, now) {
                    at_once = Some(now);
                    if let (Some(say), Some(ended)) = (config.say, &ended) {
                        say(format!("{ended}; connecting again at once"));
                    }
                    continue;
                }
                retry = retry.saturating_add(1);
                let asked = asked.map_or(Duration::ZERO, |a| a.min(crate::gate::RETRY_AFTER_MOST));
                let wait = crate::open::backoff(retry).max(asked).min(window.unwrap_or(Duration::MAX));
                if let (Some(say), Some(why)) = (config.say, ended.as_ref().or(failed.as_ref())) {
                    say(format!("{why}; connecting again in {:.1} s", wait.as_secs_f64()));
                }
                tokio::select! {
                    () = tokio::time::sleep(wait) => {}
                    () = &mut stop => return Exit::Stopped,
                }
            }
            Next::Exit(why) => return Exit::Forbidden(why.to_string()),
        }
    }
}

fn expired(pair: &Pair) -> bool {
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
    pair.expires_ms <= now
}

#[cfg(test)]
#[path = "node_tests.rs"]
mod tests;
