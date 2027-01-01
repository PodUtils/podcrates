//! One check per permitted road. Dropping the future drops all active links.

use std::fmt;
use std::future::poll_fn;
use std::io;
use std::sync::Arc;
use std::task::Poll;
use std::time::Duration;

use pod_core::BoxFuture;
use pod_session::probe::{ECHOES, LAST_WITHOUT_DATA, MAX_BYTES, Probe};
use tokio::time::{Instant, sleep_until};

use crate::health::Entry;
use crate::limit::{self, Allowance};
use crate::{Cause, Facts, Miss, Ways};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize), serde(rename_all = "snake_case"))]
pub enum Permission {
    Allowed,
    RescueOnly,
    Forbidden,
    Off,
}

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    pub per_road: Duration,
    pub total: Duration,
    /// Stream bytes in both directions across all checks, including greetings.
    pub bytes: u64,
    pub parallel: usize,
    /// Payload bytes per direction per road. Zero omits the rate check.
    pub rate_bytes: usize,
}

impl Default for Bounds {
    fn default() -> Self {
        Self {
            per_road: Duration::from_secs(10),
            total: Duration::from_secs(30),
            bytes: 1 << 20,
            parallel: 4,
            rate_bytes: 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Failure {
    pub cause: Cause,
    pub words: String,
}

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Measurement {
    pub id: String,
    pub kind: String,
    pub permission: Permission,
    /// Dial through the complete layer greeting.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub connected: Option<Duration>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub echo_supported: Option<bool>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub median: Option<Duration>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub worst: Option<Duration>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub upload_bytes_per_sec: Option<f64>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub download_bytes_per_sec: Option<f64>,
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub failure: Option<Failure>,
}

impl Measurement {
    fn new(facts: &Facts, permission: Permission) -> Self {
        Self {
            id: facts.id.clone(),
            kind: facts.kind.clone(),
            permission,
            connected: None,
            echo_supported: None,
            median: None,
            worst: None,
            upload_bytes_per_sec: None,
            download_bytes_per_sec: None,
            failure: None,
        }
    }

    fn fail(&mut self, cause: Cause, words: impl Into<String>) {
        self.failure = Some(Failure { cause, words: words.into() });
    }
}

impl fmt::Display for Measurement {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use pod_core::text::one_line;
        let permission = match self.permission {
            Permission::Allowed => "allowed",
            Permission::RescueOnly => "rescue only",
            Permission::Forbidden => "forbidden",
            Permission::Off => "off",
        };
        write!(f, "{} ({}) {permission}", one_line(&self.id), one_line(&self.kind))?;
        for (label, value) in [("connected", self.connected), ("median", self.median), ("worst", self.worst)] {
            if let Some(time) = value {
                write!(f, "  {label} {:.3} ms", time.as_secs_f64() * 1000.0)?;
            }
        }
        if self.echo_supported == Some(false) {
            write!(f, "  peer supports greeting only")?;
        }
        for (label, value) in [("upload", self.upload_bytes_per_sec), ("download", self.download_bytes_per_sec)] {
            if let Some(rate) = value {
                write!(f, "  {label} {rate:.0} B/s")?;
            }
        }
        if let Some(failure) = &self.failure {
            write!(f, "  {:?}: {}", failure.cause, one_line(&failure.words))?;
        }
        Ok(())
    }
}

fn failed(error: io::Error) -> Miss {
    let cause = match error.kind() {
        _ if limit::is_reached(&error) => Cause::Config,
        io::ErrorKind::PermissionDenied => Cause::Refused,
        _ => Cause::Offline,
    };
    Miss::Again(cause, error.to_string())
}

fn rate(bytes: usize, elapsed: Duration) -> Option<f64> {
    (!elapsed.is_zero()).then(|| bytes as f64 / elapsed.as_secs_f64())
}

// On a late poll the reply and the timer can both be ready.
async fn before<T>(end: Instant, work: impl Future<Output = T>) -> Result<T, ()> {
    tokio::select! {
        biased;
        () = sleep_until(end) => Err(()),
        result = work => (Instant::now() < end).then_some(result).ok_or(()),
    }
}

async fn attempt(entry: &Arc<Entry>, row: &mut Measurement, bounds: Bounds, end: Instant, budget: Arc<Allowance>) {
    let start = Instant::now();
    if budget.spent() || entry.spent() {
        row.fail(Cause::Config, limit::REACHED);
        return;
    }
    if let Some(miss) = entry.busy() {
        row.fail(miss.cause(), miss.to_string());
        return;
    }
    if start >= end || bounds.per_road.is_zero() {
        row.fail(Cause::Away, "The check reached its time limit.");
        return;
    }
    let end = end.min(start + bounds.per_road);
    let greeting_end = entry.road.facts().greeting_limit.map_or(end, |d| start + d.min(end - start));
    let work = async {
        let late = |cause| Miss::Again(cause, "The road timed out before the greeting.".into());
        let io = before(greeting_end, entry.road.link()).await.map_err(|_| late(Cause::Away))??;
        let io = limit::check(limit::wrap(io, entry.clone(), false), budget);
        let probe = before(greeting_end, Probe::greet(io)).await.map_err(|_| late(Cause::Offline))?.map_err(failed)?;
        row.connected = Some(start.elapsed());
        row.echo_supported = Some(probe.is_some());
        let Some(mut probe) = probe else { return Ok(()) };
        let late = |_| Miss::Again(Cause::Offline, "The check reached its time limit.".into());
        let mut times = [Duration::ZERO; ECHOES];
        for (i, sample) in times.iter_mut().enumerate() {
            let value = if i + 1 == ECHOES && bounds.rate_bytes == 0 { LAST_WITHOUT_DATA } else { 1 + i as u64 };
            let sent = Instant::now();
            before(end, probe.echo(value)).await.map_err(late)?.map_err(failed)?;
            *sample = sent.elapsed();
        }
        times.sort_unstable();
        row.median = Some(times[ECHOES / 2]);
        row.worst = times.last().copied();
        let bytes = bounds.rate_bytes.min(MAX_BYTES);
        if bytes > 0 {
            let sent = Instant::now();
            before(end, probe.upload(bytes)).await.map_err(late)?.map_err(failed)?;
            row.upload_bytes_per_sec = rate(bytes, sent.elapsed());
            let sent = Instant::now();
            before(end, probe.download(bytes)).await.map_err(late)?.map_err(failed)?;
            row.download_bytes_per_sec = rate(bytes, sent.elapsed());
        }
        Ok::<_, Miss>(())
    };
    if let Err(miss) = work.await {
        if matches!(miss, Miss::Busy(..)) {
            entry.observe(Err(&miss), None);
        }
        row.fail(miss.cause(), miss.to_string());
    }
}

impl Ways {
    /// Check each road once in selection order. Rules::ways also reports excluded roads.
    pub async fn measure(&self, mut bounds: Bounds) -> Vec<Measurement> {
        let defaults = Bounds::default();
        bounds.per_road = bounds.per_road.min(defaults.per_road);
        let end = Instant::now() + bounds.total.min(defaults.total);
        let budget = Arc::new(Allowance::new(bounds.bytes.min(defaults.bytes)));
        let parallel = bounds.parallel.min(defaults.parallel);
        let mut rows: Vec<_> = self
            .roads
            .iter()
            .enumerate()
            .map(|(at, entry)| {
                let facts = entry.road.facts();
                let permission = if entry.spent() {
                    Permission::Off
                } else if !self.takes(at) {
                    Permission::Forbidden
                } else if facts.rescue_only {
                    Permission::RescueOnly
                } else {
                    Permission::Allowed
                };
                let mut row = Measurement::new(facts, permission);
                if entry.spent() {
                    row.fail(Cause::Config, limit::REACHED);
                }
                row
            })
            .collect();
        let mut work = self
            .roads
            .iter()
            .zip(&mut rows)
            .filter(|(_, row)| matches!(row.permission, Permission::Allowed | Permission::RescueOnly));
        let mut active: Vec<BoxFuture<'_, ()>> = Vec::new();
        if parallel == 0 {
            for (_, row) in work {
                row.fail(Cause::Config, "No concurrent checks are allowed.");
            }
        } else {
            loop {
                for (entry, row) in work.by_ref().take(parallel - active.len()) {
                    active.push(Box::pin(attempt(entry, row, bounds, end, budget.clone())));
                }
                if active.is_empty() {
                    break;
                }
                let done = poll_fn(|cx| {
                    active.iter_mut().position(|f| f.as_mut().poll(cx).is_ready()).map_or(Poll::Pending, Poll::Ready)
                })
                .await;
                drop(active.swap_remove(done));
            }
        }
        drop(active);
        rows.extend(self.skipped.iter().map(|(facts, policy)| Measurement::new(facts, *policy)));
        rows
    }
}
