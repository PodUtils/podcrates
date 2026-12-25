//! The order of the hosts of a relay: the `preferred` middlewares, fastest
//! first; the deployment's own hosts; the `slow` middlewares, fastest
//! first. At the DERP relay the own hosts are last ([`Relay::own_last`]). A `down` or `unknown` middleware is out of the order.

use super::{Middleware, Relay, Table, table::State};

/// One middleware with its state at the time of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probed<'a> {
    pub middleware: &'a Middleware,
    pub state: State,
    /// The minimum time of the samples.
    pub probe_ms: Option<u64>,
    pub probe_median_ms: Option<u64>,
    /// The number of samples.
    pub samples: usize,
    /// The reason of a `down` state.
    pub reason: Option<&'a str>,
    /// The end of the last probe.
    pub checked_ms: Option<u64>,
    /// True when the request did not probe it: its last probe ended before
    /// the request started.
    pub cached: bool,
}

/// The middlewares of one relay for one request.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Plan<'a> {
    /// Each middleware that serves the road, in the order of the list.
    pub all: Vec<Probed<'a>>,
    /// The `preferred` ones, fastest first: before the own hosts.
    pub preferred: Vec<Probed<'a>>,
    /// The `slow` ones, fastest first: after the own hosts, or before them
    /// where `own_last` is set.
    pub slow: Vec<Probed<'a>>,
    /// The own hosts go after the `slow` middlewares too
    /// ([`Relay::own_last`]).
    pub own_last: bool,
}

impl Plan<'_> {
    /// The middlewares out of the order (`down` and `unknown`), in the order
    /// of the list.
    pub fn left_out(&self) -> impl Iterator<Item = &Probed<'_>> {
        self.all.iter().filter(|p| matches!(p.state, State::Down | State::Unknown))
    }

    /// The same plan with no middleware in the order (the knob
    /// `?middlewares=0`). The list keeps each middleware.
    pub fn without_middlewares(mut self) -> Self {
        self.preferred.clear();
        self.slow.clear();
        self
    }
}

/// The plan of the middlewares of `list` that serve the road of `relay`, by
/// their records in `table`. `now_ms` is the start of the request: a record
/// whose last probe ended before it is `cached`.
pub fn plan<'a>(list: &'a [Middleware], table: &'a Table, relay: Relay, now_ms: u64) -> Plan<'a> {
    let all: Vec<Probed<'a>> = list
        .iter()
        .filter(|m| m.serves(relay))
        .map(|middleware| {
            let record = table.record(&middleware.name);
            Probed {
                middleware,
                state: record.map_or(State::Unknown, |r| r.state),
                probe_ms: record.and_then(|r| r.probe_ms()),
                probe_median_ms: record.and_then(|r| r.probe_median_ms()),
                samples: record.map_or(0, |r| r.samples.len()),
                reason: record.and_then(|r| r.reason.as_deref()),
                checked_ms: record.and_then(|r| r.checked_ms),
                cached: record.and_then(|r| r.checked_ms).is_some_and(|at| at < now_ms),
            }
        })
        .collect();
    let by_time = |state: State| {
        let mut out: Vec<Probed<'a>> = all.iter().filter(|p| p.state == state).cloned().collect();
        out.sort_by_key(|p| p.probe_ms.unwrap_or(u64::MAX));
        out
    };
    Plan { preferred: by_time(State::Preferred), slow: by_time(State::Slow), all, own_last: relay.own_last() }
}

/// The order of `plan` over the values of a caller: each `preferred`
/// middleware, then `own` in its order, then each `slow` middleware; `own`
/// last where the plan says so ([`Plan::own_last`]). Each shape and each
/// client takes its order from here.
pub fn in_order<'a, T>(
    plan: &Plan<'a>,
    own: impl IntoIterator<Item = T>,
    mut middleware: impl FnMut(&Probed<'a>) -> T,
) -> Vec<T> {
    let mut out: Vec<T> = plan.preferred.iter().map(&mut middleware).collect();
    if plan.own_last {
        out.extend(plan.slow.iter().map(middleware));
        out.extend(own);
    } else {
        out.extend(own);
        out.extend(plan.slow.iter().map(middleware));
    }
    out
}
