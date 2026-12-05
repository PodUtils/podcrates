//! A sliding renewal of a pair (`docs/wire.md`, "Renewal of a pair";
//! GitHub #277, PodUtils/podnet#358): the node sends `POST
//! /v1/pair/<name>/renew` with its node token, and the relay moves the
//! pair's end to 72 h from then, gives a new node token, and gives leases of
//! one leg of the pair (`legTokens`) where the node asks for them.
//!
//! The connect token cannot renew a pair, and does not change, so an
//! operator's file keeps working. The node token rotates at each renewal: the
//! relay takes the old one until the first use of the new one, so a lost
//! answer does not strand the node ([`term::Term`]).
//!
//! The module does no IO and reads no clock: the caller gives the time and
//! the entropy, so a relay role on `wasm32` takes it too. The client's call
//! is `pair::slide` (feature `pair`).

use std::fmt;

use serde::Deserialize;
use serde_json::Value;
use zeroize::Zeroizing;

use crate::cache::valid_token;
use crate::lease::Lease;
use crate::relay::check_node_name;

pub mod term;

/// The longest life of a pair, and the length of each slide: 72 h.
pub const LIFE_MS: u64 = 259_200_000;
/// A node renews when this much or less is left of its pair: 24 h, so a
/// node that fails a renewal has two days of retries.
pub const RENEW_LEFT_MS: u64 = 86_400_000;
/// The most leg leases of one renewal.
pub const MAX_LEGS: u8 = 8;
/// The member of the answer that holds the leg leases.
pub const LEGS: &str = "legTokens";

/// The path of a renewal of the pair `name`; `None` for a name that could
/// change the path.
pub fn path(name: &str) -> Option<String> {
    check_node_name(name).ok()?;
    Some(format!("/v1/pair/{name}/renew"))
}

/// The pair's name in the path of a renewal, for a relay role.
pub fn name_in(path: &str) -> Option<&str> {
    let name = path.strip_prefix("/v1/pair/")?.strip_suffix("/renew")?;
    check_node_name(name).ok()?;
    Some(name)
}

/// The target of a leg lease of the pair `name`: its operator's upgrade.
pub fn leg_target(name: &str) -> String {
    format!("/v1/connect/{name}")
}

/// Whether a node renews a pair that ends at `expires_ms`, at `now_ms`.
pub fn due(expires_ms: u64, now_ms: u64) -> bool {
    expires_ms.saturating_sub(now_ms) <= RENEW_LEFT_MS
}

/// The body of a renewal: the count of leg leases that the node asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ask {
    pub legs: u8,
}

impl Ask {
    /// The body as the node sends it: `{}`, or `{"legs":N}`.
    pub fn body(&self) -> String {
        match self.legs {
            0 => "{}".to_string(),
            n => format!(r#"{{"legs":{n}}}"#),
        }
    }

    /// The body as the relay reads it: empty, `{}`, or an object whose
    /// `legs` is a whole number from 0 to [`MAX_LEGS`]. Other members are
    /// kept out. `None`: a `400`.
    pub fn read(body: &[u8]) -> Option<Ask> {
        if body.iter().all(u8::is_ascii_whitespace) {
            return Some(Ask::default());
        }
        let value: Value = serde_json::from_slice(body).ok()?;
        let legs = match value.as_object()?.get("legs") {
            None => 0,
            Some(n) => n.as_u64().filter(|n| *n <= u64::from(MAX_LEGS))? as u8,
        };
        Some(Ask { legs })
    }
}

/// The answer to a renewal. Its `Debug` shows no token and no lease.
pub struct Answer {
    pub name: String,
    node_token: Zeroizing<String>,
    /// The pair's new end, in milliseconds since the epoch.
    pub expires_ms: u64,
    legs: Vec<Zeroizing<String>>,
}

impl fmt::Debug for Answer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Answer")
            .field("name", &self.name)
            .field("expires_ms", &self.expires_ms)
            .field("legs", &self.legs.len())
            .finish_non_exhaustive()
    }
}

/// What the node expects of an answer: the facts of its own pair.
#[derive(Debug, Clone, Copy)]
pub struct Expect<'a> {
    /// The pair's name.
    pub name: &'a str,
    /// The relay host, the audience of each leg lease.
    pub host: &'a str,
    /// The pair's end before the renewal.
    pub expires_ms: u64,
    /// The count of leg leases asked for.
    pub legs: u8,
}

/// Why a node refused an answer: one class for each check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not the JSON of an answer.
    Form,
    /// Another pair's name.
    Name,
    /// The node token is not of a token's shape.
    Token,
    /// The new end is before the pair's own.
    Expires,
    /// More leg leases than the node asked for.
    Legs,
    /// A leg lease that is not a lease for the relay host and the pair.
    Leg,
}

impl Refused {
    /// The class's stable name, for a log, a vector and a test.
    pub fn name(self) -> &'static str {
        match self {
            Refused::Form => "form",
            Refused::Name => "name",
            Refused::Token => "token",
            Refused::Expires => "expires",
            Refused::Legs => "legs",
            Refused::Leg => "leg",
        }
    }
}

/// The text names the class, never a byte of the answer.
impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the answer to a renewal is refused ({})", self.name())
    }
}

impl std::error::Error for Refused {}

#[derive(Deserialize)]
struct Wire {
    name: String,
    node_token: String,
    expires: u64,
    #[serde(rename = "legTokens", default)]
    legs: Vec<String>,
}

impl Answer {
    /// An answer of a relay role: the pair `name`, the new node token, the
    /// new end and the leg leases.
    pub fn new(name: &str, node_token: Zeroizing<String>, expires_ms: u64, legs: Vec<Zeroizing<String>>) -> Answer {
        Answer { name: name.to_string(), node_token, expires_ms, legs }
    }

    /// The new node token, for `/v1/node/<name>` and the next renewal.
    pub fn node_token(&self) -> &str {
        &self.node_token
    }

    /// The leg leases: each lets one operator's upgrade in, in
    /// `X-Relay-Lease`.
    pub fn leg_leases(&self) -> impl Iterator<Item = &str> {
        self.legs.iter().map(|l| l.as_str())
    }

    /// The JSON of the answer, as a relay role writes it: the members in
    /// this order, with no space.
    pub fn text(&self) -> Zeroizing<String> {
        let quoted = |s: &str| serde_json::to_string(s).expect("a string");
        let legs: Vec<String> = self.legs.iter().map(|l| quoted(l)).collect();
        Zeroizing::new(format!(
            r#"{{"name":{},"node_token":{},"expires":{},"{LEGS}":[{}]}}"#,
            quoted(&self.name),
            quoted(&self.node_token),
            self.expires_ms,
            legs.join(",")
        ))
    }

    /// The answer `body` as the node reads it, checked against `expect`. No
    /// refusal quotes the body, which holds tokens.
    pub fn read(body: &[u8], expect: &Expect<'_>) -> Result<Answer, Refused> {
        let wire: Wire = serde_json::from_slice(body).map_err(|_| Refused::Form)?;
        // Each token moves into a wiped string at once, with no copy.
        let node_token = Zeroizing::new(wire.node_token);
        let legs: Vec<Zeroizing<String>> = wire.legs.into_iter().map(Zeroizing::new).collect();
        if wire.name != expect.name {
            return Err(Refused::Name);
        }
        if !valid_token(&node_token) {
            return Err(Refused::Token);
        }
        if wire.expires < expect.expires_ms {
            return Err(Refused::Expires);
        }
        if legs.len() > usize::from(expect.legs) {
            return Err(Refused::Legs);
        }
        let target = leg_target(expect.name);
        for leg in &legs {
            let lease = Lease::read(leg).map_err(|_| Refused::Leg)?;
            if !lease.is_for(expect.host) || lease.target != target {
                return Err(Refused::Leg);
            }
        }
        Ok(Answer { name: wire.name, node_token, expires_ms: wire.expires, legs })
    }
}

#[cfg(test)]
#[path = "sliding_tests.rs"]
mod tests;
