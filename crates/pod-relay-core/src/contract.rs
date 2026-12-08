//! The constants of the contract of each relay (the ruling "Relays", call
//! C1683): the paths, the limits, the close codes with their words, the
//! versions and the token form. A protocol fact is code here; a fact of a
//! deployment (hosts, middlewares, colos) is data of `pod-services`.
//!
//! * [`ssh`]: the WebSocket to TCP relay (`tcp.ssh.relay.ajam.dev`).
//! * [`ts`]: the Tailscale DERP relay over WebSocket (`tcp.ts.relay.ajam.dev`).
//! * [`iroh`]: the iroh relay (`iroh.relay.ajam.dev`).
//! * [`facts`]: the JSON of the facts of the three relays,
//!   `vectors/relay-facts.json`, from these constants and the facts of
//!   each deployment that the caller gives.
//!
//! Each other copy of these values (podssh's `relay-facts.toml` and
//! `relay-limits.toml`, the limits and the `MIDDLEWARES` of a Worker) is made
//! from `vectors/relay-facts.json`.

pub mod facts;
pub mod iroh;
pub mod ssh;
pub mod ts;

use serde_json::{Value, json};

use crate::token;

/// One close that a relay sends: the code, the words of the reason as the
/// relay sends them, and the socket that gets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Close {
    pub code: u16,
    /// The reason, as the table of the contract gives it. `<n>` and
    /// `<error>` mark a part that the relay fills in.
    pub reason: &'static str,
    /// `client` on the forward road; `node`, `operator` or `either` on the
    /// reverse road.
    pub side: &'static str,
}

impl Close {
    /// The close as JSON: `{code, reason, side}`.
    pub fn json(&self) -> Value {
        json!({"code": self.code, "reason": self.reason, "side": self.side})
    }
}

/// The JSON of a list of closes.
pub fn closes_json(closes: &[Close]) -> Value {
    Value::Array(closes.iter().map(Close::json).collect())
}

/// The scope of a token that a relay takes, with the forms in which a client
/// sends it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TokenUse {
    pub scope: token::Scope,
    /// The path of `POST` that mints a token of the scope.
    pub mint: &'static str,
    /// Each form of a request that carries the token, as words.
    pub forms: &'static [&'static str],
}

impl TokenUse {
    pub fn json(&self) -> Value {
        json!({"scope": self.scope.name(), "mint": self.mint, "forms": self.forms})
    }
}

/// The form of the `ephm1` token of each relay, as JSON.
pub fn token_json() -> Value {
    json!({
        "form": format!("{}.<expMs>.<scope>.<mac>", token::PREFIX),
        "prefix": token::PREFIX,
        "mac": "lowercase hex of HMAC-SHA256",
        "domain": token::DOMAIN,
        "life_max_ms": token::LIFE_MAX_MS,
        "skew_ms": token::SKEW_MS,
        "ahead_max_ms": token::AHEAD_MAX_MS,
        "expiry_max": token::EXPIRY_MAX,
        "secret_min_bytes": token::SECRET_MIN,
        "mac_hex_digits": token::MAC_HEX,
        "text_max_bytes": token::TEXT_MAX,
        "scopes": token::Scope::ALL.map(token::Scope::name),
    })
}
