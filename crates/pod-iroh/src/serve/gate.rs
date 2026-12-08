//! The gate of `/relay` (the ruling "Relays", "Admission"): a live `ephm1`
//! token of the scope `iroh`, as `Authorization: Bearer TOKEN` (a native
//! client of iroh 1.6, `ClientBuilder::auth_token`) or `?token=TOKEN` (a
//! client in Wasm, which sets no header of an upgrade). The road checks it
//! before the upgrade and answers 401; [`Gate`] is also iroh-relay's hook of
//! access, for a caller that runs iroh-relay's own server. No refusal holds
//! the token, the query or a secret.

use std::time::{SystemTime, UNIX_EPOCH};

use iroh_relay::server::{Access, AccessControl, ClientRequest};
use pod_core::http1::Request;
use pod_relay_core::token::{self, Refusal, Scope, Secret, Verified};

/// Whom `/relay` admits.
#[derive(Clone, Debug)]
pub struct Gate {
    /// The secrets of the scope `iroh`, the current one first; `None`
    /// admits each request with no token.
    secrets: Option<Vec<Secret>>,
}

/// Why the gate refused a request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shut {
    /// The request carries no token.
    NoToken,
    /// The token carried is refused, for this reason.
    Refused(Refusal),
}

impl std::fmt::Display for Shut {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Shut::NoToken => {
                f.write_str("no iroh token: send one of POST /v1/mint as Authorization: Bearer TOKEN or ?token=TOKEN")
            }
            Shut::Refused(why) => write!(f, "{why}; mint another at POST /v1/mint"),
        }
    }
}

impl std::error::Error for Shut {}

impl Gate {
    /// A gate that admits a live token of the scope `iroh` under one of
    /// `secrets`, the current one first. An empty list admits nobody.
    pub fn tokens(secrets: Vec<Secret>) -> Gate {
        Gate { secrets: Some(secrets) }
    }

    /// A gate that admits each request, with or without a token: a relay
    /// that mints for nobody.
    pub fn anyone() -> Gate {
        Gate { secrets: None }
    }

    /// Whether the gate asks for a token.
    pub fn asks_token(&self) -> bool {
        self.secrets.is_some()
    }

    /// Admit or refuse `token` (as [`token::plain::from_request`] read it)
    /// at `now_ms`. `Ok(None)`: a gate that asks no token.
    pub fn check(&self, token: Option<&str>, now_ms: u64) -> Result<Option<Verified>, Shut> {
        let Some(secrets) = &self.secrets else { return Ok(None) };
        let token = token.ok_or(Shut::NoToken)?;
        token::verify(secrets, Scope::Iroh, token, now_ms).map(Some).map_err(Shut::Refused)
    }

    /// [`Self::check`] of the head of a request, at the system's time.
    pub fn check_head(&self, head: &Request) -> Result<Option<Verified>, Shut> {
        let query = query_token(&head.target);
        let authorization = head.header("authorization");
        self.check(token::plain::from_request(authorization, query.as_deref()), now_ms())
    }
}

/// The decoded value of the query parameter `token` of a request-target,
/// the first one.
pub fn query_token(target: &str) -> Option<String> {
    let (_, query) = target.split_once('?')?;
    let query = query.split_once('#').map_or(query, |(q, _)| q);
    url::form_urlencoded::parse(query.as_bytes()).find(|(name, _)| name == "token").map(|(_, v)| v.into_owned())
}

/// The milliseconds since the epoch of the system's clock.
pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// iroh-relay's hook of access: the same check, on the request that
/// iroh-relay's own server read; a refusal is iroh's denial after the
/// handshake, not a 401.
impl AccessControl for Gate {
    async fn on_connect(&self, request: &ClientRequest) -> Access {
        let authorization = request.headers().get(http::header::AUTHORIZATION).and_then(|v| v.to_str().ok());
        let query = query_token(&request.uri().to_string());
        match self.check(token::plain::from_request(authorization, query.as_deref()), now_ms()) {
            Ok(_) => Access::Allow,
            Err(_) => Access::Deny { reason: Some("not authorized".into()) },
        }
    }
}
