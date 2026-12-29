use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll};
use std::time::Duration;

use pod_core::{BoxedIo, Event, Events};
use pod_session::client::Rewound;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::time::Instant;

use crate::{Miss, Road};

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
    pub(crate) bound: Duration,
}

pub(crate) struct Entry {
    pub road: Arc<dyn Road>,
    pub events: Arc<dyn Events>,
    health: Mutex<Health>,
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
            bound: Duration::from_secs(6),
        };
        Self { road, events, health: Mutex::new(health), origin }
    }
    pub fn health(&self) -> Health {
        self.health.lock().unwrap().clone()
    }
    pub fn observe(&self, result: Result<Duration, &Miss>, expired_bound: Option<Duration>) -> Result<(), Miss> {
        let mut h = self.health.lock().unwrap();
        // A late answer cannot reopen a permanently refused road.
        if let Some(miss @ Miss::Over(_)) = &h.failure {
            return Err(miss.clone());
        }
        let now = Instant::now();
        let state = match result {
            Ok(rtt) => {
                h.failure = None;
                h.round_trip = Some(rtt);
                h.last_good = Some(now);
                h.bound = Duration::from_secs(6);
                State::Up
            }
            Err(miss) => {
                h.failure = Some(miss.clone());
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
        Ok(())
    }
    pub fn emit(&self, kind: &'static str, h: &Health) {
        let facts = self.road.facts();
        let rtt = h.round_trip.map_or_else(|| "unknown".into(), |v| format!("{} ms", v.as_millis()));
        let line = format!(
            "Road {}. Provider {}. Round trip {rtt}. State since {} ms from start.",
            facts.id,
            facts.provider,
            (h.since - self.origin).as_millis()
        );
        self.events.event(if kind == "way.down" { Event::warn(kind, line) } else { Event::info(kind, line) });
    }
}

/// Only an I/O loss changes health. A probe and a losing race also drop links.
pub(crate) struct Selected {
    pub link: Rewound<BoxedIo>,
    pub entry: Arc<Entry>,
    pub lost: bool,
}

impl Selected {
    fn loss(&mut self) {
        if !self.lost {
            self.lost = true;
            let _ = self.entry.observe(Err(&Miss::Again("The link ended.".into())), None);
        }
    }
}
impl AsyncRead for Selected {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let room = buf.remaining();
        let result = Pin::new(&mut self.link).poll_read(cx, buf);
        if result.is_ready() && (matches!(result, Poll::Ready(Err(_))) || room > 0 && buf.remaining() == room) {
            self.loss();
        }
        result
    }
}
impl AsyncWrite for Selected {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let result = Pin::new(&mut self.link).poll_write(cx, buf);
        if matches!(result, Poll::Ready(Err(_))) || !buf.is_empty() && matches!(result, Poll::Ready(Ok(0))) {
            self.loss();
        }
        result
    }
    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.link).poll_flush(cx);
        if matches!(result, Poll::Ready(Err(_))) {
            self.loss();
        }
        result
    }
    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        let result = Pin::new(&mut self.link).poll_shutdown(cx);
        if matches!(result, Poll::Ready(Err(_))) {
            self.loss();
        }
        result
    }
}
