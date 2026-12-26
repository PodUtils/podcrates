//! The nets of a public relay, as an owner and a member use them
//! (`docs/relay-nets.md`, T-4529). The owner signs an [`Index`] beside a body
//! that the relay does not read, and [`put`] sends both. A member asks with
//! its key ([`Member`]): it reads the newest list, makes the pair of its
//! node, and draws a leg to the node of another member by its key.
//!
//! The relay is not trusted: each list that it gives is checked here, by the
//! owner that the caller knows, and one older than the caller's is never a
//! new one ([`Got::Older`]).
//!
//! A refusal says whether the same request can work later
//! ([`Refused::retry`]), and when.

use pod_identity::{Identity, PublicKey};
use pod_proxy::http::Response;
use pod_relay_core::ssh::nets::{self, Ask, REQUEST_MOST, Refusal};
use serde::Deserialize;
use serde_json::{Value, json};
use zeroize::Zeroizing;

use super::leg::{self, Drawn};
use super::{LocationHint, Pair, PairContext, Placement, place};
use crate::cache::valid_token;
use crate::keyed;
use crate::relay::check_node_name;

pub use pod_relay_core::ssh::nets::OwnerId;
pub use pod_relay_core::ssh::nets::index::{Fault, Index, Listed};
pub use pod_relay_core::ssh::nets::record::{Checked, Put};
/// The signature of an index: the bytes that a key or an agent signs, the
/// blob of that signature, and the form of a put from OpenSSH's armour.
pub use pod_relay_core::ssh::nets::sshsig;

/// The most bytes of an answer: the list of a put, and the words beside it.
const ANSWER_MOST: usize = REQUEST_MOST + 4096;
/// The most characters of the relay's words in an error.
const WORDS_MOST: usize = 200;

/// A refusal of the relay, or of the same check before a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    pub status: u16,
    /// The code of the page's table; empty for an answer with none, such as
    /// one of a proxy.
    pub code: String,
    /// Whether the same request can work later with no change by a person.
    pub retry: bool,
    /// The seconds to wait before it.
    pub retry_after: Option<u64>,
    /// The serial that the relay knows, for a put that is behind it.
    pub serial: Option<u64>,
    /// The words for a person, on one line.
    pub words: String,
}

/// Why a request of a net failed. No variant holds a token.
#[derive(Debug)]
pub enum NetError {
    Connect(pod_ws::ConnectError),
    /// The relay keeps no nets.
    NotServed,
    Refused(Refused),
    /// An answer that is not the contract's, or a list that does not verify.
    BadAnswer(&'static str),
}

impl std::fmt::Display for NetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NetError::Connect(e) => write!(f, "{e}"),
            NetError::NotServed => f.write_str("the relay keeps no nets (404)"),
            NetError::Refused(Refused { status, code, words, .. }) => {
                write!(f, "the relay refused the request ({status} {code}): {words}")
            }
            NetError::BadAnswer(what) => write!(f, "the relay's answer is not usable: {what}"),
        }
    }
}

impl std::error::Error for NetError {}

impl NetError {
    /// Whether the same request can work later: a lost connection too.
    pub fn retry(&self) -> bool {
        match self {
            NetError::Connect(_) => true,
            NetError::Refused(refused) => refused.retry,
            NetError::NotServed | NetError::BadAnswer(_) => false,
        }
    }
}

impl From<Refusal> for NetError {
    fn from(why: Refusal) -> NetError {
        let (status, code, retry) = why.code.row();
        let serial = why.known.map(|(serial, _)| serial);
        let code = code.to_string();
        NetError::Refused(Refused { status, code, retry, retry_after: why.wait_s, serial, words: why.words })
    }
}

/// The id of the owner whose key is `key`.
pub fn owner_id(key: &PublicKey) -> OwnerId {
    OwnerId::of(&key.0)
}

/// Whether the `/relays.json` of a relay offers nets to an owner with an
/// Ed25519 key.
pub fn offered(relays: &Value) -> bool {
    let nets = &relays["nets"];
    let keys = nets["owner_keys"].as_array();
    nets["version"] == nets::VERSION && keys.is_some_and(|keys| keys.iter().any(|key| key == "ssh-ed25519"))
}

/// The serial at the relay, when the relay took it, and the relay's clock,
/// both in ms: words of the relay, which prove nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    pub serial: u64,
    pub taken_ms: u64,
    pub now_ms: u64,
}

/// What a put did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    pub times: Times,
    /// False when the relay had this list already.
    pub changed: bool,
}

/// The newest list at the relay, against the caller's serial.
#[derive(Debug, Clone)]
pub enum Got {
    /// The relay holds the caller's serial.
    Same(Times),
    /// A list with a higher serial, whose signature and body are checked.
    Newer(Times, Box<Checked>),
    /// The relay's serial is lower than the caller's: the relay lost or holds
    /// back a list. The caller keeps its own, and can [`put`] it.
    Older(Times),
    /// For the owner's own key alone: the relay holds no list, and knows the
    /// serial.
    Gone { times: Times, deleted: bool },
    /// For the owner's own key alone: the relay lost the record, and does not
    /// know the serial. The owner's next index takes `next`, or one more than
    /// its own last serial when that is higher: the time in seconds is higher
    /// than each serial that it signed before now.
    Unknown { next: u64 },
    /// The relay says that it has no list, to a member: its word alone, which
    /// no signature proves. The caller keeps its own, and can [`put`] it.
    None,
}

/// How far a serial may be ahead of this host's clock, in seconds: a serial is
/// never higher than the time of its issue, which may be so far ahead of the
/// relay's clock.
const AHEAD_S: u64 = nets::AHEAD_S;

/// Refuse a serial that no owner can have signed yet, and that is the word of
/// the relay alone: an owner that signs the next one would sign itself out of
/// its own net. A serial that a verified index has needs no such check, and
/// must have none, as this host's clock can be slow.
fn plausible(serial: u64, now_s: u64) -> Result<(), NetError> {
    let late = serial > now_s.saturating_add(AHEAD_S);
    if late {
        Err(NetError::BadAnswer("a serial higher than the time, which no owner can have signed"))
    } else {
        Ok(())
    }
}

/// This host's clock, in seconds since 1970.
fn now_s() -> u64 {
    u64::try_from(super::now_ms() / 1000).unwrap_or(0)
}

#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    serial: u64,
    #[serde(default)]
    taken: u64,
    now: u64,
    changed: bool,
    held: Option<bool>,
    #[serde(default)]
    unknown: bool,
    #[serde(default)]
    deleted: bool,
}

impl Answer {
    fn read(body: &[u8]) -> Result<Answer, NetError> {
        let answer: Answer = serde_json::from_slice(body).map_err(|_| NetError::BadAnswer("not the expected JSON"))?;
        // The first serial is 1: 0 is an answer with none.
        if answer.serial == 0 && !answer.unknown {
            return Err(NetError::BadAnswer("an answer with no serial"));
        }
        Ok(answer)
    }

    fn times(&self) -> Times {
        Times { serial: self.serial, taken_ms: self.taken, now_ms: self.now }
    }
}

/// Give `list`, which its owner signed, to the relay of `ctx`: the owner, or
/// each member that holds it. It is checked here first, so that a fault
/// costs no request.
pub async fn put(ctx: &PairContext<'_>, list: &Put) -> Result<Taken, NetError> {
    let index = Index::parse(&list.index).map_err(|fault| match fault {
        Fault::Form(why) => Refusal::new(nets::Code::BadIndex, why),
        Fault::KeyType(kind) => Refusal::new(nets::Code::KeyType, format!("the owner's key is of the type {kind}")),
    })?;
    let owner = index.owner_id();
    let checked = Checked::of(list.clone(), &owner)?;
    let body = checked.put().json().to_string().into_bytes();
    let (host, port) = (&ctx.relay.host, ctx.relay.port);
    let path = nets::path(&owner, &Ask::Put);
    let answer = pod_ws::client::https_post_json(&ctx.ctx.way, host, port, &path, &body, ctx.trust, ctx.timeout).await;
    let response = accepted(answer.map_err(NetError::Connect)?, now_s())?;
    let answer = Answer::read(&response.body)?;
    if answer.serial != index.serial {
        return Err(NetError::BadAnswer("the serial of another list"));
    }
    Ok(Taken { times: answer.times(), changed: answer.changed })
}

/// A key at one relay, for one net. It keeps the challenge that each answer
/// gives for the next request, which then needs one round trip.
pub struct Member<'a> {
    ctx: &'a PairContext<'a>,
    owner: OwnerId,
    identity: &'a Identity,
    next: Option<String>,
}

impl<'a> Member<'a> {
    /// The key `identity` in the net of `owner`: a member's, or for
    /// [`Member::get`] the owner's own.
    pub fn new(ctx: &'a PairContext<'a>, owner: OwnerId, identity: &'a Identity) -> Member<'a> {
        Member { ctx, owner, identity, next: None }
    }

    async fn ask(&mut self, ask: &Ask, extra: &Value) -> Result<Response, NetError> {
        let path = nets::path(&self.owner, ask);
        let (ctx, relay) = (self.ctx, self.ctx.relay);
        let (next, most) = (self.next.take(), ANSWER_MOST);
        let asked = keyed::post_proven(
            ctx.ctx,
            self.identity,
            &relay.host,
            relay.port,
            &path,
            extra,
            next,
            most,
            ctx.trust,
            ctx.timeout,
        );
        let response = accepted(asked.await.map_err(NetError::Connect)?, now_s())?;
        self.next = serde_json::from_slice::<Value>(&response.body)
            .ok()
            .and_then(|body| body.pointer("/next/challenge")?.as_str().and_then(keyed::usable));
        Ok(response)
    }

    /// The newest list, for a caller that holds the serial `have` (0: none).
    /// It costs one small answer when nothing is new.
    pub async fn get(&mut self, have: u64) -> Result<Got, NetError> {
        let response = self.ask(&Ask::Get, &json!({ "have": have })).await?;
        let own = owner_id(&self.identity.public()) == self.owner;
        read(&response.body, &self.owner, own, have, now_s())
    }

    /// A pair for this member's node, which the other members reach by
    /// [`Member::leg`] alone: its connect token is empty.
    /// The relay puts it near the node that asks.
    pub async fn pair(&mut self) -> Result<Pair, NetError> {
        self.pair_near(None).await
    }

    /// [`Member::pair`], with a wish for its place: `near` goes before the
    /// region of the node.
    pub async fn pair_near(&mut self, near: Option<&LocationHint>) -> Result<Pair, NetError> {
        let response = self.ask(&Ask::Pair, &place::asked(near)).await?;
        let mut pair = pair_of(&response.body)?;
        pair.relay = self.ctx.relay.clone();
        Ok(pair)
    }

    /// A leg to the node of `node`, for one upgrade of `/v1/connect/<name>`.
    pub async fn leg(&mut self, node: &PublicKey) -> Result<Drawn, NetError> {
        let response = self.ask(&Ask::Leg(node.0), &json!({})).await?;
        leg::parse(&response.body).map_err(|_| NetError::BadAnswer("not the expected JSON of a leg"))
    }
}

/// The answer of a `get` by the owner itself (`own`) or a member, checked by
/// the owner's key, at `now_s` of this host.
fn read(body: &[u8], owner: &OwnerId, own: bool, have: u64, now_s: u64) -> Result<Got, NetError> {
    let answer = Answer::read(body)?;
    let times = answer.times();
    if answer.held == Some(false) {
        if !own {
            return Ok(Got::None);
        }
        if answer.unknown {
            return Ok(Got::Unknown { next: now_s });
        }
        // No index proves this serial.
        plausible(answer.serial, now_s)?;
        return Ok(Got::Gone { times, deleted: answer.deleted });
    }
    if !answer.changed {
        let same = answer.serial == have;
        return if same { Ok(Got::Same(times)) } else { Err(NetError::BadAnswer("another serial, with no list")) };
    }
    let bad = |_| NetError::BadAnswer("a list that does not verify by the key of its owner");
    let checked = Put::read(body).and_then(|list| Checked::of(list, owner)).map_err(bad)?;
    if checked.index().serial != answer.serial || checked.index().list.is_none() {
        return Err(NetError::BadAnswer("a list that is not the one of its serial"));
    }
    Ok(match answer.serial.cmp(&have) {
        std::cmp::Ordering::Less => Got::Older(times),
        std::cmp::Ordering::Equal => Got::Same(times),
        std::cmp::Ordering::Greater => Got::Newer(times, Box::new(checked)),
    })
}

#[derive(Deserialize)]
struct PairAnswer {
    name: String,
    node_token: String,
    stop_token: String,
    expires: i64,
}

/// The pair of an answer, with each part checked; its relay is the caller's
/// to name.
fn pair_of(body: &[u8]) -> Result<Pair, NetError> {
    let PairAnswer { name, node_token, stop_token, expires } =
        serde_json::from_slice(body).map_err(|_| NetError::BadAnswer("not the expected JSON of a pair"))?;
    let (node_token, stop_token) = (Zeroizing::new(node_token), Zeroizing::new(stop_token));
    check_node_name(&name).map_err(|_| NetError::BadAnswer("the name could change the relay path"))?;
    if !valid_token(&node_token) || !valid_token(&stop_token) {
        return Err(NetError::BadAnswer("a token does not have the shape of a token"));
    }
    Ok(Pair {
        relay: crate::relay::Relay { host: String::new(), port: 0 },
        name,
        node_token,
        connect_token: Zeroizing::new(String::new()),
        stop_token,
        expires_ms: expires,
        once: false,
        layered: None,
        placement: Placement::read(body),
    })
}

/// `response` when it is a `2xx`, else the refusal that it gives; `now_s` is
/// this host's clock.
fn accepted(response: Response, now_s: u64) -> Result<Response, NetError> {
    let status = response.status;
    if (200..300).contains(&status) {
        return Ok(response);
    }
    let body: Value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    let Some(code) = body["code"].as_str() else {
        if matches!(status, 404 | 405) {
            return Err(NetError::NotServed);
        }
        let retry = status == 429 || status >= 500;
        let (code, retry_after) = (String::new(), seconds(&response));
        let words = response.body_text(WORDS_MOST);
        return Err(NetError::Refused(Refused { status, code, retry, retry_after, serial: None, words }));
    };
    let serial = body["serial"].as_u64();
    plausible(serial.unwrap_or(0), now_s)?;
    let words = pod_core::text::one_line(body["words"].as_str().unwrap_or_default());
    Err(NetError::Refused(Refused {
        status,
        code: code.chars().filter(|c| c.is_ascii_lowercase() || *c == '_').take(32).collect(),
        retry: body["retry"].as_bool().unwrap_or(false),
        retry_after: seconds(&response),
        serial,
        words: words.chars().take(WORDS_MOST).collect(),
    }))
}

fn seconds(response: &Response) -> Option<u64> {
    response.header_text("retry-after", 64)?.trim().parse().ok()
}

#[cfg(test)]
#[path = "nets_tests.rs"]
mod tests;
