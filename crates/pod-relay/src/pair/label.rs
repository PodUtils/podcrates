//! The labelled pairs of an owner at a `podrelay` (T-4671): one label for each
//! lease, for example. The owner holds one token ([`OwnerToken`]), makes pairs
//! with a label and an end that no renewal moves ([`create`]), lists them
//! ([`labels`], [`list`]) and ends each pair of a label in one request
//! ([`revoke`]). The tokens of a pair open none of this, so a machine that
//! holds them can end its own pair at most.
//!
//! [`owner_token`] gives the first token, renews one that lives, and with
//! `end_others` ends each token of before. A relay that mints for keys takes
//! this client's key for it, and the same key names the same owner each time.

use std::path::Path;
use std::time::Duration;

use pod_relay_core::ssh::routes::path::{LABELS, OWNER};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::once::{Asked, ask};
use super::{LocationHint, Pair, PairContext, PairError, error, refused, renew, stop};
use crate::cache::{self, MIN_REMAINING_MS, valid_token};
use crate::relay::{Relay, parse_relay};
use crate::token::relay_name;

pub use pod_relay_core::ssh::pairs::is_label;

/// The most bytes of a list: 512 rows.
const LIST_MOST: usize = 256 * 1024;

/// The token of an owner at one relay. It is a credential: it goes in a header
/// to that relay alone, and into a private file.
pub struct OwnerToken {
    pub relay: Relay,
    token: Zeroizing<String>,
    /// The owner's id, 32 hex digits: no credential.
    pub owner: String,
    pub expires_ms: i64,
}

impl std::fmt::Debug for OwnerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut shown = f.debug_struct("OwnerToken");
        shown.field("relay", &self.relay).field("owner", &self.owner).field("token", &"<redacted>");
        shown.field("expires_ms", &self.expires_ms).finish()
    }
}

/// The answer of `/v1/owner`.
#[derive(Deserialize)]
struct Given {
    owner_token: String,
    owner: String,
    expires: i64,
    #[serde(default)]
    ended_others: bool,
}

/// The token in its file.
#[derive(Serialize)]
struct KeptRef<'a> {
    relay: String,
    owner_token: &'a str,
    owner: &'a str,
    expires: i64,
}

#[derive(Deserialize)]
struct Kept {
    relay: String,
    owner_token: String,
    owner: String,
    expires: i64,
}

impl OwnerToken {
    pub fn token(&self) -> &str {
        &self.token
    }

    fn new(relay: Relay, token: String, owner: String, expires_ms: i64) -> Option<OwnerToken> {
        let token = Zeroizing::new(token);
        valid_token(&token).then_some(OwnerToken { relay, token, owner, expires_ms })
    }

    /// The token of a private file that [`OwnerToken::write_file`] wrote.
    pub fn read_file(path: &Path) -> Result<OwnerToken, PairError> {
        let text = Zeroizing::new(cache::read_private(path).map_err(|line| error::file(path, line))?);
        let refused = |why: &str| PairError::File { path: path.to_path_buf(), why: why.to_string() };
        let kept: Kept = serde_json::from_str(&text).map_err(|_| refused("it holds no token of an owner"))?;
        let relay = parse_relay(&kept.relay).map_err(|_| refused("it names no relay"))?;
        OwnerToken::new(relay, kept.owner_token, kept.owner, kept.expires)
            .ok_or_else(|| refused("it holds no usable token of an owner"))
    }

    /// Write the token to `path`, of mode 0600, in the place of the token of
    /// before: the whole file in one step.
    pub fn write_file(&self, path: &Path) -> Result<(), PairError> {
        let relay = relay_name(&self.relay);
        let kept = KeptRef { relay, owner_token: &self.token, owner: &self.owner, expires: self.expires_ms };
        let body = serde_json::to_vec_pretty(&kept).map(Zeroizing::new).map_err(|e| PairError::Store(e.to_string()))?;
        let written = pod_core::files::replace_private(path, &body, 0o600, false);
        written.map(|_| ()).map_err(|e| PairError::File {
            path: path.to_path_buf(),
            why: format!("it was not written: {}", pod_core::text::io_words(&e)),
        })
    }
}

/// A token of the owner of `had`, or of a new owner, that lives `life` (the
/// relay's 7 days with none). With `end_others`, each token of before ends at
/// the relay, `had` too: it needs `had`, or a relay that mints for keys.
pub async fn owner_token(
    ctx: &PairContext<'_>,
    had: Option<&OwnerToken>,
    life: Option<Duration>,
    end_others: bool,
) -> Result<OwnerToken, PairError> {
    let mut body = json!({});
    if let Some(life) = life {
        body["life_s"] = json!(life.as_secs());
    }
    if end_others {
        body["end_others"] = json!(true);
    }
    let token = had.map(|had| own(ctx, had)).transpose()?;
    let (host, port, trust, timeout) = (&ctx.relay.host, ctx.relay.port, ctx.trust, ctx.timeout);
    let asked = crate::keyed::post_as(ctx.ctx, None, token, host, port, OWNER, "", &body, trust, timeout);
    let answer = Zeroizing::new(taken(asked.await.map_err(PairError::Connect)?)?);
    let given: Given = serde_json::from_slice(&answer).map_err(|_| PairError::BadAnswer("not a token of an owner"))?;
    if end_others && !given.ended_others {
        return Err(PairError::BadAnswer("it does not say that the other tokens ended"));
    }
    let token = OwnerToken::new(ctx.relay.clone(), given.owner_token, given.owner, given.expires);
    token.ok_or(PairError::BadAnswer("a token does not have the shape of a token"))
}

/// What a maker asks of a pair.
#[derive(Debug, Clone, Copy, Default)]
pub struct Asking<'a> {
    /// The owner, and the label ([`is_label`]).
    pub label: Option<(&'a OwnerToken, &'a str)>,
    /// The end of the pair after now, 60 s to 72 h, which no renewal moves.
    pub life: Option<Duration>,
    /// A connect token of one upgrade.
    pub once: bool,
    pub identity: Option<&'a pod_identity::Identity>,
    pub near: Option<&'a LocationHint>,
}

/// The members of an answer of `/v1/pair` that say what the relay gave.
#[derive(Deserialize, Default)]
struct Said {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    fixed: bool,
}

/// Make a pair with a label, an end, or both. A relay that ignored one of them
/// made another pair than the one that was asked for: it is stopped, and the
/// error is [`PairError::NoLabels`].
pub async fn create(ctx: &PairContext<'_>, asking: &Asking<'_>) -> Result<Pair, PairError> {
    let mut more = json!({});
    if let Some((_, label)) = asking.label {
        more["label"] = json!(label);
    }
    let mut least_ms = MIN_REMAINING_MS;
    if let Some(life) = asking.life {
        more["ttl_s"] = json!(life.as_secs());
        // Its maker chose the end: half of it is there after a slow answer.
        least_ms = least_ms.min(i64::try_from(life.as_millis() / 2).unwrap_or(i64::MAX));
    }
    let token = asking.label.map(|(owner, _)| own(ctx, owner)).transpose()?;
    let Asking { once, identity, near, .. } = *asking;
    let asked = ask(ctx, Asked { once, identity, near, token, more, least_ms }).await;
    let (pair, body) = asked.map_err(|e| match e {
        // The words name the token where the relay refused that one.
        PairError::NotMade { detail } if token.is_some() && detail.contains("owner token") => {
            PairError::OwnerRefused { detail }
        }
        other => other,
    })?;
    let said: Said = serde_json::from_slice(&body).unwrap_or_default();
    let label = asking.label.map(|(_, label)| label);
    if said.label.as_deref() != label || (asking.life.is_some() && !said.fixed) {
        let _ = stop(ctx, &pair).await;
        return Err(PairError::NoLabels);
    }
    Ok(pair)
}

/// A label of an owner, with its counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counted {
    pub label: String,
    pub pairs: u64,
    /// The pairs whose node is online.
    pub online: u64,
    pub sessions: u64,
}

/// A pair of a label. The list has no token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Listed {
    pub name: String,
    pub online: bool,
    pub sessions: u64,
    /// In milliseconds since the epoch.
    pub expires: i64,
    pub fixed: bool,
    #[serde(default)]
    pub halted: bool,
}

/// What a revoke ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Revoked {
    /// The pairs: 0 for a label with none, which is no error.
    #[serde(rename = "revoked")]
    pub pairs: u64,
    /// The pairs whose node was online, and the sessions of all.
    pub nodes: u64,
    pub sessions: u64,
}

/// The labels of `owner` that have a pair.
pub async fn labels(ctx: &PairContext<'_>, owner: &OwnerToken) -> Result<Vec<Counted>, PairError> {
    member(&request(ctx, owner, "GET", LABELS).await?, "labels")
}

/// The pairs of `label` of `owner`; none for a label with no pair.
pub async fn list(ctx: &PairContext<'_>, owner: &OwnerToken, label: &str) -> Result<Vec<Listed>, PairError> {
    member(&request(ctx, owner, "GET", &path_of(label)?).await?, "pairs")
}

/// End each pair of `label` of `owner`, with its node and its sessions. To
/// ask again is no error. After [`PairError::NotKept`] (`503`) ask again: the
/// pairs ended, and the relay did not write it.
pub async fn revoke(ctx: &PairContext<'_>, owner: &OwnerToken, label: &str) -> Result<Revoked, PairError> {
    let asked = request(ctx, owner, "POST", &format!("{}/revoke", path_of(label)?)).await;
    let body = asked.map_err(error::not_ended)?;
    serde_json::from_slice(&body).map_err(|_| PairError::BadAnswer("not the expected answer to a revoke"))
}

/// Whether the `/relays.json` of a relay offers labels and an end.
pub fn offered(relays: &Value) -> bool {
    relays["labels"]["version"] == 1
}

fn path_of(label: &str) -> Result<String, PairError> {
    match is_label(label) {
        true => Ok(format!("{LABELS}/{label}")),
        false => {
            let rule = "1 to 64 bytes of a-z, 0-9, '.', '-' and '_', not first '.' or '-'";
            Err(PairError::BadLabel(format!("{label:?} is no label: {rule}")))
        }
    }
}

/// The token of `owner` for the relay of `ctx`, and for no other one.
fn own<'a>(ctx: &PairContext<'_>, owner: &'a OwnerToken) -> Result<&'a str, PairError> {
    match owner.relay == *ctx.relay {
        true => Ok(owner.token()),
        false => Err(PairError::BadLabel("the owner's token is of another relay".into())),
    }
}

async fn request(ctx: &PairContext<'_>, owner: &OwnerToken, method: &str, path: &str) -> Result<Vec<u8>, PairError> {
    let (token, relay) = (own(ctx, owner)?, ctx.relay);
    let (way, trust, timeout) = (&ctx.ctx.way, ctx.trust, ctx.timeout);
    let asked = pod_ws::client::https_with_token(
        way,
        method,
        &relay.host,
        relay.port,
        path,
        b"{}",
        token,
        LIST_MOST,
        trust,
        timeout,
    );
    taken(asked.await.map_err(PairError::Connect)?)
}

/// The body of an answer to an owner, or why there is none.
fn taken(response: pod_proxy::http::Response) -> Result<Vec<u8>, PairError> {
    match response.status {
        200..=299 => Ok(response.body),
        status if renew::not_served(status, &response.body) => Err(PairError::NoLabels),
        status => Err(match refused(status, &response) {
            PairError::Forbidden { detail, .. } => PairError::OwnerRefused { detail },
            other => other,
        }),
    }
}

/// The member `name` of the JSON object `body`.
fn member<T: serde::de::DeserializeOwned>(body: &[u8], name: &str) -> Result<T, PairError> {
    let bad = || PairError::BadAnswer("not the expected list");
    let mut answer: Value = serde_json::from_slice(body).map_err(|_| bad())?;
    serde_json::from_value(answer[name].take()).map_err(|_| bad())
}
