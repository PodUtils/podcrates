//! What each road did so far, and the link that carries the session.

use std::io;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_core::{BoxedIo, Event, Events};
use pod_session::client::Rewound;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

use crate::{Cause, Miss, Road};

/// A link that carried the session for less than this did not work: a road
/// can greet and then lose each larger packet.
pub(crate) const LIVED: Duration = Duration::from_secs(60);
/// How long a road stays behind the others after such a link.
const BEHIND: Duration = Duration::from_secs(300);
/// The wait before a refused road is asked again, doubled up to the most.
const REST: Duration = Duration::from_secs(60);
const REST_MOST: Duration = Duration::from_secs(15 * 60);

/// The rest after `refusals` in a row before this one.
pub(crate) fn rest(refusals: u32) -> Duration {
    REST.saturating_mul(1 << refusals.min(8)).min(REST_MOST)
}
/// The wait when each road refused: the only hope is a new try.
const REST_LAST: Duration = Duration::from_secs(30);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Unknown,
    Up,
    Down,
}

#[derive(Clone, Debug)]
pub struct Health {
    pub state: State,
    pub since: Instant,
    /// Time from a call to link through its first greeting.
    pub round_trip: Option<Duration>,
    pub last_good: Option<Instant>,
    /// The latest failure, cleared when the road greets again.
    pub failure: Option<Miss>,
    /// When a road that refused, or that is busy, is asked again.
    pub asks_again: Option<Instant>,
    pub(crate) bound: Duration,
    /// The caller saw the road away lately ([`crate::Ways::doubt`]).
    pub(crate) doubt: bool,
    /// The refusals in a row.
    refusals: u32,
    refused_at: Option<Instant>,
    /// The links in a row that did not live, and when the last one ended.
    short: u32,
    short_at: Option<Instant>,
}

impl Health {
    /// Whether the road may be asked at `now`; `last` when none other may.
    pub(crate) fn asks(&self, now: Instant, last: bool) -> bool {
        match self.refused_at {
            Some(at) if last => now >= at + REST_LAST,
            _ => self.asks_again.is_none_or(|at| now >= at),
        }
    }
    /// The links in a row that did not live, while they count.
    pub(crate) fn short(&self, now: Instant) -> u32 {
        self.short_at.filter(|at| now < *at + BEHIND).map_or(0, |_| self.short)
    }
}

pub(crate) struct Entry {
    pub road: Arc<dyn Road>,
    pub events: Arc<dyn Events>,
    health: Mutex<Health>,
    pub budget: Option<crate::limit::Budget>,
    origin: Instant,
}

impl Entry {
    pub fn new(road: Arc<dyn Road>, events: Arc<dyn Events>, origin: Instant) -> Self {
        let health = Health {
            state: State::Unknown,
            since: origin,
            round_trip: None,
            last_good: None,
            failure: None,
            asks_again: None,
            bound: Duration::from_secs(6),
            doubt: false,
            refusals: 0,
            refused_at: None,
            short: 0,
            short_at: None,
        };
        let budget = road.facts().session_bytes.map(crate::limit::Budget::new);
        let entry = Self { road, events, health: Mutex::new(health), origin, budget };
        if entry.spent() {
            entry.retire();
        }
        entry
    }
    pub fn spent(&self) -> bool {
        self.budget.as_ref().is_some_and(|b| b.data.spent())
    }
    pub fn health(&self) -> Health {
        lock(&self.health).clone()
    }
    /// Checks and final links also count as requests to a busy server.
    pub fn busy(&self) -> Option<Miss> {
        let h = lock(&self.health);
        if h.asks(Instant::now(), false) {
            return None;
        }
        h.failure.as_ref().filter(|why| matches!(why, Miss::Busy(..))).cloned()
    }
    /// The session used each byte of the road: the reason stays in the health.
    pub fn retire(&self) {
        let mut h = lock(&self.health);
        h.failure = Some(Miss::Over(Cause::Config, crate::limit::REACHED.into()));
        if h.state != State::Down {
            (h.state, h.since) = (State::Down, Instant::now());
        }
        let snapshot = h.clone();
        drop(h);
        self.emit("way.limit", &snapshot);
    }
    pub fn observe(&self, result: Result<Duration, &Miss>, expired_bound: Option<Duration>) {
        // The end of its last link is of the limit, not of the road.
        if self.spent() {
            return;
        }
        let mut h = lock(&self.health);
        let now = Instant::now();
        let state = match result {
            // A greeting is a fact: it undoes each refusal.
            Ok(rtt) => {
                h.failure = None;
                h.doubt = false;
                (h.refusals, h.refused_at, h.asks_again) = (0, None, None);
                h.round_trip = Some(rtt);
                h.last_good = Some(now);
                h.bound = Duration::from_secs(6);
                State::Up
            }
            Err(miss) => {
                h.failure = Some(miss.clone());
                if let Miss::Over(..) = miss {
                    let rest = rest(h.refusals);
                    h.refusals += 1;
                    (h.refused_at, h.asks_again) = (Some(now), Some(now + rest));
                } else if let Some(wait) = miss.retry_after().map(|_| miss.wait()) {
                    (h.refused_at, h.asks_again) = (None, Some(now + wait));
                }
                if let Some(bound) = expired_bound {
                    h.bound = (bound * 2).min(Duration::from_secs(24));
                }
                State::Down
            }
        };
        if h.state != state {
            h.state = state;
            h.since = now;
            let snapshot = h.clone();
            drop(h);
            self.emit(if state == State::Up { "way.up" } else { "way.down" }, &snapshot);
        }
    }
    /// A new credential can end a refusal. A server wait still applies.
    pub fn renew(&self) {
        let mut h = lock(&self.health);
        if h.refused_at.is_some() {
            (h.refusals, h.refused_at, h.asks_again) = (0, None, None);
        }
    }
    pub fn doubt(&self) {
        lock(&self.health).doubt = true;
    }
    /// A link of this road that carried the session since `since` is lost.
    pub fn lost(&self, since: Instant) {
        let mut h = lock(&self.health);
        let now = Instant::now();
        let before = h.short(now);
        (h.short, h.short_at) = if now - since < LIVED { (before + 1, Some(now)) } else { (0, None) };
    }
    pub fn emit(&self, kind: &'static str, h: &Health) {
        let facts = self.road.facts();
        let rtt = h.round_trip.map_or_else(|| "unknown".into(), |v| format!("{} ms", v.as_millis()));
        let why = h.failure.as_ref().map_or_else(String::new, |miss| format!(" Reason: {miss}"));
        let line = format!(
            "Road {}. Provider {}. Round trip {rtt}. State since {} ms from start.{why}",
            facts.id,
            facts.provider,
            (h.since - self.origin).as_millis()
        );
        self.events.event(if kind == "way.down" { Event::warn(kind, line) } else { Event::info(kind, line) });
    }
}

/// The link that the client uses, as its writes and the steps of the session
/// tell it.
#[derive(Default)]
pub(crate) struct Current {
    on: Mutex<Option<On>>,
    /// The bytes of each link, both ways.
    pub bytes: AtomicU64,
}

#[derive(Clone, Copy)]
pub(crate) struct On {
    pub at: usize,
    pub since: Instant,
    /// Whether the session runs on it, past the handshake.
    pub carries: bool,
}

impl Current {
    pub fn on(&self) -> Option<On> {
        *lock(&self.on)
    }
    /// The client speaks on a new link of road `at`.
    pub fn took(&self, at: usize) {
        *lock(&self.on) = Some(On { at, since: Instant::now(), carries: false });
    }
    pub fn carries(&self, carries: bool) {
        if let Some(on) = lock(&self.on).as_mut() {
            on.carries = carries;
        }
    }
}

/// A link that tells when the client first speaks on it: a race, a spare and
/// a probe drop links that the client never used.
pub(crate) struct Selected {
    pub link: Rewound<BoxedIo>,
    pub current: Arc<Current>,
    /// The road, until the first write. `None` for a probe, whose move the
    /// session tells.
    pub at: Option<usize>,
}

impl AsyncRead for Selected {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let room = buf.remaining();
        let result = Pin::new(&mut self.link).poll_read(cx, buf);
        self.current.bytes.fetch_add((room - buf.remaining()) as u64, Ordering::Relaxed);
        result
    }
}
impl AsyncWrite for Selected {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        if let Some(at) = self.at.take() {
            self.current.took(at);
        }
        let result = Pin::new(&mut self.link).poll_write(cx, buf);
        if let Poll::Ready(Ok(n)) = result {
            self.current.bytes.fetch_add(n as u64, Ordering::Relaxed);
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.link).poll_flush(cx)
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.link).poll_shutdown(cx)
    }
}
