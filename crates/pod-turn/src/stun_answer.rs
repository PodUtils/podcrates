//! A STUN server's answer to a Binding request (RFC 8489, 6.3.1), and a rate
//! bound for each source. Sans-IO: the caller reads the datagram, gives the
//! time, and sends the answer. A DERP host answers on 3478/udp with it, so
//! that a client learns its own address as the server sees it.
//!
//! The port must not amplify traffic for a forged source: each datagram that
//! is not a well-formed Binding request gets no answer, an answer is never
//! larger than its request plus the address attribute, and [`Limit`] bounds
//! the answers for each source and in total.

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use super::{BINDING_REQUEST, FINGERPRINT, HEADER, binding_success, decode, fingerprint_ok};

/// The bytes of an XOR-MAPPED-ADDRESS attribute of `ip`'s family: the
/// attribute header, then the family, the port and the address.
pub fn address_attribute_len(ip: IpAddr) -> usize {
    match ip {
        IpAddr::V4(_) => 4 + 8,
        IpAddr::V6(_) => 4 + 20,
    }
}

/// The answer to the datagram `request` from `from`: a Binding success that
/// names `from` in XOR-MAPPED-ADDRESS, in the transaction of the request.
/// An IPv4 client of a dual-stack socket is named by its IPv4 address.
///
/// `None` for each other datagram: no STUN message, a message that is not a
/// Binding request (a response, an indication, another method), and a
/// FINGERPRINT that is not the last attribute or does not match. Unknown
/// attributes are ignored, and no error response is sent: an error answer
/// would give a stranger bytes for bytes.
pub fn answer(request: &[u8], from: SocketAddr) -> Option<Vec<u8>> {
    let message = decode(request).ok()?;
    if message.kind != BINDING_REQUEST {
        return None;
    }
    if message.attribute(FINGERPRINT).is_some() && !fingerprint_ok(request) {
        return None;
    }
    let from = SocketAddr::new(from.ip().to_canonical(), from.port());
    let reply = binding_success(&message.id, from);
    // The reply is a header and one address attribute; the request is a
    // header at least. The check holds the bound if the reply grows.
    (reply.len() <= request.len().max(HEADER) + address_attribute_len(from.ip())).then_some(reply)
}

/// The rates of a [`Limit`]: answers each second and the burst, for each
/// source and in total, and the most sources that it keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rates {
    /// Answers each second to one source.
    pub per_source: u32,
    /// Answers in a burst to one source.
    pub source_burst: u32,
    /// Answers each second to all sources.
    pub total: u32,
    /// Answers in a burst to all sources.
    pub total_burst: u32,
    /// The most sources that the limit keeps. A new source past it gets no
    /// answer until an idle source is dropped.
    pub sources: usize,
}

impl Default for Rates {
    /// A net check asks a few times for each server and family: 10 each
    /// second with a burst of 20 lets it through. The total of 2000 answers
    /// each second is less than 1 Mbit/s of answers.
    fn default() -> Self {
        Rates { per_source: 10, source_burst: 20, total: 2000, total_burst: 4000, sources: 65_536 }
    }
}

/// Micro-tokens for each token: the refill is exact in whole microseconds.
const SCALE: u64 = 1_000_000;

/// A token bucket: micro-tokens and the time of the last refill.
#[derive(Debug, Clone, Copy)]
struct Bucket {
    tokens: u64,
    at: Duration,
}

impl Bucket {
    fn full(burst: u32, now: Duration) -> Self {
        Bucket { tokens: u64::from(burst.max(1)) * SCALE, at: now }
    }

    fn refill(&mut self, now: Duration, rate: u32, burst: u32) {
        let elapsed = now.saturating_sub(self.at);
        self.at = self.at.max(now);
        let micros = u64::try_from(elapsed.as_micros()).unwrap_or(u64::MAX);
        let cap = u64::from(burst.max(1)) * SCALE;
        self.tokens = self.tokens.saturating_add(micros.saturating_mul(u64::from(rate))).min(cap);
    }
}

/// The rate bound of a STUN or QAD port: a token bucket for each source and
/// one for all sources. Sans-IO: the caller gives `now`, a monotonic time
/// from an origin of its choice. A source is an IPv4 address, or the /64
/// prefix of an IPv6 address, as one host holds a whole /64.
#[derive(Debug, Clone)]
pub struct Limit {
    rates: Rates,
    total: Bucket,
    sources: HashMap<IpAddr, Bucket>,
    swept: Option<Duration>,
}

impl Limit {
    /// A limit with full buckets at `now`.
    pub fn new(rates: Rates, now: Duration) -> Self {
        Limit { rates, total: Bucket::full(rates.total_burst, now), sources: HashMap::new(), swept: None }
    }

    /// The rates of the limit.
    pub fn rates(&self) -> Rates {
        self.rates
    }

    /// The sources that the limit keeps now.
    pub fn sources(&self) -> usize {
        self.sources.len()
    }

    /// Whether `from` may get one answer at `now`; true takes a token of
    /// its source and one of the total.
    pub fn allow(&mut self, from: IpAddr, now: Duration) -> bool {
        let key = source_key(from);
        let rates = self.rates;
        if !self.sources.contains_key(&key) && self.sources.len() >= rates.sources {
            self.sweep(now);
            if self.sources.len() >= rates.sources {
                return false;
            }
        }
        let bucket = self.sources.entry(key).or_insert_with(|| Bucket::full(rates.source_burst, now));
        bucket.refill(now, rates.per_source, rates.source_burst);
        self.total.refill(now, rates.total, rates.total_burst);
        if bucket.tokens < SCALE || self.total.tokens < SCALE {
            return false;
        }
        bucket.tokens -= SCALE;
        self.total.tokens -= SCALE;
        true
    }

    /// Drop each source whose bucket is full again: it is the same as a new
    /// one. A sweep runs at most once each second, so that a flood of new
    /// sources on a full table costs no scan for each datagram.
    fn sweep(&mut self, now: Duration) {
        if self.swept.is_some_and(|at| now < at + Duration::from_secs(1)) {
            return;
        }
        self.swept = Some(now);
        let (rate, burst) = (self.rates.per_source, self.rates.source_burst);
        let cap = u64::from(burst.max(1)) * SCALE;
        self.sources.retain(|_, bucket| {
            bucket.refill(now, rate, burst);
            bucket.tokens < cap
        });
    }
}

/// The key of a source: an IPv4 address (also one mapped in IPv6), or the
/// /64 prefix of an IPv6 address.
fn source_key(ip: IpAddr) -> IpAddr {
    match ip.to_canonical() {
        IpAddr::V6(v6) => {
            let mut octets = v6.octets();
            octets[8..].fill(0);
            IpAddr::from(octets)
        }
        v4 => v4,
    }
}

#[cfg(test)]
#[path = "stun_answer_tests.rs"]
mod tests;
