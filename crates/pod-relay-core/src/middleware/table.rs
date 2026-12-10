//! The state of each middleware in the cache of one colo.
//!
//! The time of a middleware is the minimum of its last healthy samples in
//! the window ([`Settings::samples`], [`Settings::window_ms`]): a new
//! connection only adds time, so the minimum is near one round trip. A
//! middleware becomes `preferred` when that time is under
//! [`Settings::slow_ms`], and becomes `slow` again only when it is over
//! [`Settings::leave_slow_ms`], so that one cold connection does not move
//! it. A failed probe makes it `down` at once and clears its samples.
//!
//! A [`Table`] is serde data, so that a Worker can keep it in the cache of
//! its colo.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::{Middleware, Reason, Relay, Settings};

/// The state of a middleware.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// Healthy and fast: before the deployment's own hosts.
    Preferred,
    /// Healthy and slow: after the deployment's own hosts.
    Slow,
    /// The last probe failed: out of the order.
    Down,
    /// Not probed yet: out of the order.
    #[default]
    Unknown,
}

impl State {
    /// The word of the state in each shape.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Preferred => "preferred",
            State::Slow => "slow",
            State::Down => "down",
            State::Unknown => "unknown",
        }
    }

    /// The state of a word of [`State::as_str`], if it is one.
    pub fn parse(word: &str) -> Option<State> {
        [State::Preferred, State::Slow, State::Down, State::Unknown].into_iter().find(|s| s.as_str() == word)
    }
}

/// One healthy probe: when it ended and its time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub at_ms: u64,
    pub ms: u64,
}

/// The state of one middleware.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    pub state: State,
    /// The healthy samples in the window, the oldest first.
    pub samples: Vec<Sample>,
    /// The reason of the last failed probe, while the state is `down`.
    pub reason: Option<String>,
    /// The end of the last probe.
    pub checked_ms: Option<u64>,
}

impl Record {
    /// True when the record has no probe, or its last probe is
    /// [`Settings::retry_ms`] or more before `now_ms`.
    pub fn due(&self, now_ms: u64, settings: &Settings) -> bool {
        self.checked_ms.is_none_or(|at| now_ms >= at.saturating_add(settings.retry_ms))
    }

    /// Add the result of a probe that ended at `now_ms`.
    pub fn observe(&mut self, now_ms: u64, result: Result<u64, Reason>, settings: &Settings) {
        self.checked_ms = Some(now_ms);
        let ms = match result {
            Ok(ms) => ms,
            Err(reason) => {
                self.state = State::Down;
                self.samples.clear();
                self.reason = Some(reason.to_string());
                return;
            }
        };
        self.reason = None;
        self.samples.push(Sample { at_ms: now_ms, ms });
        self.samples.retain(|s| now_ms.saturating_sub(s.at_ms) <= settings.window_ms);
        let extra = self.samples.len().saturating_sub(settings.samples.max(1));
        self.samples.drain(..extra);
        let time = self.probe_ms().unwrap_or(ms);
        self.state = match self.state {
            State::Preferred if time <= settings.leave_slow_ms.max(settings.slow_ms) => State::Preferred,
            _ if time < settings.slow_ms => State::Preferred,
            _ => State::Slow,
        };
    }

    /// The minimum time of the samples.
    pub fn probe_ms(&self) -> Option<u64> {
        self.samples.iter().map(|s| s.ms).min()
    }

    /// The median time of the samples (the mean of the two middle ones,
    /// rounded down, for an even number). For information only.
    pub fn probe_median_ms(&self) -> Option<u64> {
        let mut times: Vec<u64> = self.samples.iter().map(|s| s.ms).collect();
        times.sort_unstable();
        let n = times.len();
        match n {
            0 => None,
            _ if n % 2 == 1 => Some(times[n / 2]),
            _ => Some(((u128::from(times[n / 2 - 1]) + u128::from(times[n / 2])) / 2) as u64),
        }
    }
}

/// The records of the middlewares of one colo, by name.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Table {
    pub records: BTreeMap<String, Record>,
}

impl Table {
    /// The middlewares of `list` that serve the road of `relay` and are due
    /// for a probe at `now_ms`, in the order of the list.
    pub fn due<'a>(
        &self,
        list: &'a [Middleware],
        relay: Relay,
        now_ms: u64,
        settings: &Settings,
    ) -> Vec<&'a Middleware> {
        list.iter()
            .filter(|m| m.serves(relay) && self.record(&m.name).is_none_or(|r| r.due(now_ms, settings)))
            .collect()
    }

    /// Add the result of a probe of the middleware `name`.
    pub fn observe(&mut self, name: &str, now_ms: u64, result: Result<u64, Reason>, settings: &Settings) {
        self.records.entry(name.to_string()).or_default().observe(now_ms, result, settings);
    }

    /// The record of the middleware `name`, if it has one.
    pub fn record(&self, name: &str) -> Option<&Record> {
        self.records.get(name)
    }

    /// Drop each record whose middleware is not in `list`.
    pub fn retain(&mut self, list: &[Middleware]) {
        self.records.retain(|name, _| list.iter().any(|m| &m.name == name));
    }
}
