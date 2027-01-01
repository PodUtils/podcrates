//! The renewal that a node does by itself (T-2049): while it runs, at half of
//! the life of its pair, with a jitter, so that a pair of a node that stays
//! never ends. A failure is tried again, less and less often, and more often
//! once the end is near. A relay that renews no pair is said once, with the
//! end of the pair. A relay that says that the owner stopped the pair ends the
//! renewal, and the node with it. A pair whose end its maker asked for keeps
//! that one, and the node does not ask often. The new end goes into the file of
//! the pair. The operators hear nothing: each token stays.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use pod_core::BoxFuture;
use pod_relay_core::contract::ssh::reverse::PAIR_LIFE_MS;
use pod_session::OsEntropy;
use pod_session::held::jitter;
use pod_ws::Trust;
use tokio::sync::watch;
use tokio::time::Instant;

use super::{Renewed, path_of, read};
use crate::context::Context;
use crate::pair::given::UNKNOWN_EXPIRY;
use crate::pair::{Pair, PairContext, PairError, load, now_ms, read_file, store, stored_body, with_token};
use crate::reverse::stopped::Stopped;
use crate::reverse::{NodeConfig, NodeState, Step, Steps, Wire};

/// The life of a pair whose age the node does not know.
const LIFE: Duration = Duration::from_millis(PAIR_LIFE_MS);
/// The most random wait of a pair that is past the half of its life, or whose
/// end the node does not know: nodes that start at once ask apart.
const SPREAD: Duration = Duration::from_secs(30);
/// The least time between two renewals that the relay gave.
const LEAST: Duration = Duration::from_secs(60);
/// The first wait after a failure, which doubles up to [`FAILED_MOST`].
const FAILED_FIRST: Duration = Duration::from_secs(60);
const FAILED_MOST: Duration = Duration::from_secs(3600);
/// The least wait after a failure, near the end of the pair.
const FAILED_LEAST: Duration = Duration::from_secs(5);
/// A relay that renews no pair is asked again so often, with no line: it can
/// be a new version by then.
const REFUSED_AGAIN: Duration = Duration::from_secs(6 * 3600);
/// The longest sleep before a look at the wall clock, which goes on while the
/// host sleeps.
const LOOK: Duration = Duration::from_secs(600);

/// What the renewal needs of its host: the relay, the clock, the file of the
/// pair and the node's lines.
pub(crate) trait World: Send + Sync {
    /// Whether the node renews its pair at all.
    fn on(&self) -> bool {
        true
    }
    fn now_ms(&self) -> i64;
    /// Ask the relay to renew `pair` with `token`.
    fn renew<'a>(&'a self, pair: &'a Pair, token: &'a str) -> BoxFuture<'a, Result<Renewed, PairError>>;
    /// Write the new end of `pair` into its file, when it has one.
    fn keep(&self, pair: &Pair, ends_ms: i64) -> Result<(), PairError>;
    fn say(&self, line: String);
    /// The same as a value, at each renewal and each failure.
    fn step(&self, _step: Step) {}
}

/// The pair that a node joined with, and its end now.
struct Held {
    pair: Pair,
    ends_ms: AtomicI64,
}

impl Held {
    fn is(&self, pair: &Pair) -> bool {
        self.pair.name == pair.name && self.pair.relay == pair.relay
    }

    fn ends_ms(&self) -> i64 {
        self.ends_ms.load(Ordering::SeqCst)
    }

    /// The time left, or `None` for an end that the node does not know.
    fn left(&self, now_ms: i64) -> Option<Duration> {
        let ends_ms = self.ends_ms();
        let left = u64::try_from(ends_ms.saturating_sub(now_ms)).unwrap_or(0);
        (ends_ms != UNKNOWN_EXPIRY).then_some(Duration::from_millis(left))
    }

    /// The end of the pair, for a line.
    fn end(&self) -> String {
        match self.ends_ms() {
            UNKNOWN_EXPIRY => "this node does not know when it ends".to_string(),
            ends_ms => {
                let seconds = u64::try_from(ends_ms / 1000).unwrap_or(0);
                format!("it ends at {}", pod_core::clock::utc_minutes(seconds))
            }
        }
    }
}

/// The pair of a node that runs, which the node's loop and the renewal share.
pub(crate) struct Own {
    /// `None` until the relay took the node's first socket.
    held: watch::Sender<Option<Arc<Held>>>,
}

impl Default for Own {
    fn default() -> Own {
        Own { held: watch::Sender::new(None) }
    }
}

impl Own {
    /// The relay took a socket of the node with `pair`.
    pub(crate) fn joined(&self, pair: &Pair) {
        let known = self.held.borrow().as_ref().is_some_and(|held| held.is(pair));
        if !known {
            let ends_ms = AtomicI64::new(pair.expires_ms);
            self.held.send_replace(Some(Arc::new(Held { pair: pair.with_expiry(pair.expires_ms), ends_ms })));
        }
    }

    /// Give `pair` the end that a renewal gave it.
    pub(crate) fn sync(&self, pair: &mut Pair) {
        if let Some(held) = self.held.borrow().as_ref().filter(|held| held.is(pair)) {
            pair.expires_ms = held.ends_ms();
        }
    }

    /// Renew the pair of the node, and each pair after it, for as long as the
    /// node runs, or until the relay says that the owner stopped the pair.
    pub(crate) async fn keep(&self, world: impl World) -> Stopped {
        if !world.on() {
            return std::future::pending().await;
        }
        let mut seen = self.held.subscribe();
        loop {
            let held = seen.borrow_and_update().clone();
            if let Some(held) = held {
                tokio::select! {
                    biased;
                    _ = seen.changed() => continue,
                    over = renewing(&held, &world) => {
                        if let Some(stopped) = over {
                            return stopped;
                        }
                    }
                }
            }
            if seen.changed().await.is_err() {
                return std::future::pending().await;
            }
        }
    }
}

/// Renew the pair of `held` until it ends, and say whether its owner stopped it.
async fn renewing(held: &Held, world: &impl World) -> Option<Stopped> {
    let mut wait = due(held.left(world.now_ms()), LIFE);
    let (mut failed, mut told) = (0u32, false);
    loop {
        pause(world, wait).await;
        let left = held.left(world.now_ms());
        if left.is_some_and(|left| left.is_zero()) {
            return None;
        }
        match ask(world, &held.pair).await {
            Ok(Renewed::Until(ends_ms)) => {
                let before = held.ends_ms();
                if ends_ms <= before && before != UNKNOWN_EXPIRY {
                    // An end that the maker of the pair asked for: no renewal
                    // moves it, and none is an error.
                    (failed, told, wait) = (0, false, REFUSED_AGAIN);
                    continue;
                }
                let ends_ms = if before == UNKNOWN_EXPIRY { ends_ms } else { ends_ms.max(before) };
                held.ends_ms.store(ends_ms, Ordering::SeqCst);
                world.step(Step::Renewed(ends_ms));
                if let Err(e) = world.keep(&held.pair, ends_ms) {
                    world.say(format!(
                        "the pair is renewed, and its file does not have the new end ({e}); {}",
                        held.end()
                    ));
                } else if told || failed > 0 {
                    world.say(format!("the pair is renewed; {}", held.end()));
                }
                (failed, told) = (0, false);
                let life = held.left(world.now_ms()).unwrap_or(LIFE);
                wait = due(Some(life), life).max(LEAST);
            }
            Ok(Renewed::NotServed) => {
                let line = cannot("the relay renews no pair", held);
                world.step(Step::NotRenewed(line.clone()));
                if !std::mem::replace(&mut told, true) {
                    world.say(line);
                }
                wait = REFUSED_AGAIN;
            }
            Err(e) if e.is_stopped() => return Some(Stopped),
            Err(PairError::Forbidden { .. }) => {
                let why = "the relay refused to renew the pair (403; an older relay takes the stop token alone)";
                let line = cannot(why, held);
                world.step(Step::NotRenewed(line.clone()));
                if !std::mem::replace(&mut told, true) {
                    world.say(line);
                }
                wait = REFUSED_AGAIN;
            }
            Err(e) => {
                failed = failed.saturating_add(1);
                let why = pod_core::text::plain(&pod_core::text::one_line(&e.to_string()));
                let line = format!("the pair is not renewed ({why}); the node tries again; {}", held.end());
                world.step(Step::NotRenewed(line.clone()));
                if failed == 1 {
                    world.say(line);
                }
                wait = again(failed, left, asked(&e));
            }
        }
    }
}

/// The line of a relay that does not renew the pair.
fn cannot(why: &str, held: &Held) -> String {
    format!("{why}; give this node a new pair before this one ends; {}", held.end())
}

/// One renewal: with the stop token, which each relay that renews takes, and
/// with the node token where the pair has none, or where its owner rotated
/// the stop token since.
async fn ask(world: &impl World, pair: &Pair) -> Result<Renewed, PairError> {
    if !pair.stop_token().is_empty() {
        match world.renew(pair, pair.stop_token()).await {
            Err(PairError::Forbidden { .. }) => {}
            other => return other,
        }
    }
    world.renew(pair, pair.node_token()).await
}

/// The wait before the renewal of a pair with `left` of its `life`: until half
/// of the life is left, and up to a tenth of that wait sooner; a short random
/// wait where that time passed or is not known.
fn due(left: Option<Duration>, life: Duration) -> Duration {
    let half = left.map_or(Duration::ZERO, |left| left.saturating_sub(life / 2));
    if half.is_zero() {
        let most = left.map_or(SPREAD, |left| (left / 10).min(SPREAD));
        return jitter(most, &mut OsEntropy);
    }
    half - jitter(half / 10, &mut OsEntropy)
}

/// The wait after the failure number `failed` in a row, with `left` of the
/// pair: a doubling wait, a quarter of the time left at most, and what the
/// relay `asked` for at least.
fn again(failed: u32, left: Option<Duration>, asked: Duration) -> Duration {
    let step = FAILED_FIRST.saturating_mul(1 << failed.saturating_sub(1).min(10)).min(FAILED_MOST);
    let wait = step / 2 + jitter(step, &mut OsEntropy);
    wait.min(left.map_or(Duration::MAX, |left| left / 4)).max(asked).max(FAILED_LEAST)
}

/// The wait that the relay asked for with a `429`, [`FAILED_MOST`] at most.
fn asked(e: &PairError) -> Duration {
    let PairError::RateLimited { retry_after: Some(wait), .. } = e else { return Duration::ZERO };
    let wait = pod_core::clock::retry_after(wait, std::time::SystemTime::now());
    wait.unwrap_or(Duration::ZERO).min(FAILED_MOST)
}

/// Wait `wait` by the wall clock or by the monotonic one, which ends first: a
/// host that slept is late by the wall clock alone, and a wall clock that went
/// back does not make the wait longer.
async fn pause(world: &impl World, wait: Duration) {
    let started = Instant::now();
    let due_ms = world.now_ms().saturating_add(i64::try_from(wait.as_millis()).unwrap_or(i64::MAX));
    loop {
        let wall = Duration::from_millis(u64::try_from(due_ms.saturating_sub(world.now_ms())).unwrap_or(0));
        let left = wall.min(wait.saturating_sub(started.elapsed()));
        if left.is_zero() {
            return;
        }
        tokio::time::sleep(left.min(LOOK)).await;
    }
}

/// The renewal of a node of [`NodeConfig`].
pub(crate) struct Renewer<'a> {
    ctx: &'a Context,
    trust: &'a Trust,
    timeout: Duration,
    #[cfg(feature = "plain-ws")]
    wire: Wire,
    on: bool,
    label: Option<String>,
    file: Option<PathBuf>,
    say: Option<&'a (dyn Fn(String) + Send + Sync)>,
    steps: Steps,
    node: Arc<NodeState>,
}

impl<'a> Renewer<'a> {
    pub(crate) fn of(config: &NodeConfig<'a>) -> Renewer<'a> {
        Renewer {
            ctx: config.ctx,
            trust: config.trust,
            timeout: config.timeout,
            #[cfg(feature = "plain-ws")]
            wire: config.wire,
            // The pair of a carrier has no end.
            on: config.settings.renew && !matches!(config.wire, Wire::Carrier(_)),
            label: config.label.clone(),
            file: config.settings.pair_file.clone(),
            say: config.say,
            steps: config.settings.steps.clone(),
            node: config.settings.node.clone(),
        }
    }

    async fn post(&self, pair: &Pair, token: &str) -> Result<pod_proxy::http::Response, PairError> {
        let path = path_of(pair)?;
        #[cfg(feature = "plain-ws")]
        if self.wire == Wire::PlainLoopback {
            return self.post_on_loopback(pair, &path, token).await;
        }
        let ctx = PairContext { ctx: self.ctx, relay: &pair.relay, trust: self.trust, timeout: self.timeout };
        with_token(&ctx, "POST", &path, token).await
    }

    /// The request over plain TCP to a relay on the loopback, as the node's
    /// socket goes there.
    #[cfg(feature = "plain-ws")]
    async fn post_on_loopback(
        &self,
        pair: &Pair,
        path: &str,
        token: &str,
    ) -> Result<pod_proxy::http::Response, PairError> {
        use pod_relay_core::contract::ssh::TOKEN_HEADER;
        use pod_ws::ConnectError;
        let relay = &pair.relay;
        let tcp = pod_ws::plain::loopback_tcp(&relay.host, relay.port, self.timeout).await;
        let mut tcp = tcp.map_err(PairError::Connect)?;
        let host = pod_proxy::host::host_header(&relay.host, relay.port);
        let (agent, headers) = (&self.ctx.way.user_agent, [(TOKEN_HEADER, token)]);
        let asked = pod_proxy::http::exchange(&mut tcp, agent, "POST", &host, path, &headers, b"{}", 16 * 1024);
        match tokio::time::timeout(self.timeout, asked).await {
            Ok(answer) => answer.map_err(|e| PairError::Connect(ConnectError::Http(e.to_string()))),
            Err(_) => Err(PairError::Connect(ConnectError::Timeout { step: "the HTTP request", after: self.timeout })),
        }
    }
}

impl World for Renewer<'_> {
    fn on(&self) -> bool {
        self.on
    }

    fn now_ms(&self) -> i64 {
        now_ms()
    }

    fn renew<'a>(&'a self, pair: &'a Pair, token: &'a str) -> BoxFuture<'a, Result<Renewed, PairError>> {
        Box::pin(async move { read(pair, &self.post(pair, token).await?) })
    }

    /// The file keeps what it has of the pair, a rotated stop token too; a
    /// file that holds another pair by now is not changed.
    fn keep(&self, pair: &Pair, ends_ms: i64) -> Result<(), PairError> {
        let same = |kept: &Pair| kept.name == pair.name && kept.relay == pair.relay && kept.expires_ms < ends_ms;
        if let Some(label) = &self.label
            && let Some(kept) = load(&self.ctx.cache, label)?.filter(same)
        {
            store(&self.ctx.cache, label, &kept.with_expiry(ends_ms))?;
        }
        if let Some(path) = &self.file {
            let kept = read_file(path)?;
            if same(&kept) {
                let body = stored_body(&kept.with_expiry(ends_ms))?;
                let written = pod_core::files::replace_private(path, &body, 0o600, false);
                written
                    .map_err(|e| PairError::Store(format!("{}: {}", path.display(), pod_core::text::io_words(&e))))?;
            }
        }
        Ok(())
    }

    fn say(&self, line: String) {
        if let Some(say) = self.say {
            say(line);
        }
    }

    fn step(&self, step: Step) {
        if let Step::Renewed(ends_ms) = step {
            self.node.set_pair_ends(ends_ms);
        }
        self.steps.tell(step);
    }
}

#[cfg(test)]
#[path = "own_tests.rs"]
mod tests;
