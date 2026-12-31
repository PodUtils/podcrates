//! The reverse road of the ssh contract (T-036, phase 4): `POST /v1/pair`,
//! the node's socket at `/v1/node/<name>`, the operator's at
//! `/v1/connect/<name>`, `GET /v1/status/<name>`, `POST /v1/stop/<name>` and
//! `POST /v1/renew/<name>` with the node token or the stop token, as the
//! contract gives them, so that a node and its operators of `pod-relay` work
//! against this daemon with no other relay. Beyond the contract, as podssh's
//! relay role:
//!
//! * a bound of 1 MiB for a node, whose senders wait for room ([`outbox`]), and
//!   a larger one for each slow operator, under one bound for all
//!   ([`queues`]);
//! * a frame in flight for a closed session is dropped, however late, not the
//!   node's socket ([`pod_relay_core::ssh::ids`]);
//! * `1012` to each socket before a planned stop, after the frames that wait
//!   for it, with no socket joining meanwhile ([`link::Pairs::restart`]);
//! * a node's socket that answers nothing is let go in 30 to 40 s
//!   ([`lost`]);
//! * `POST /v1/pair?once=1` makes a pair whose connect token takes one
//!   upgrade alone;
//! * a node registers tokens of one leg on its socket, and rotates its stop
//!   token with `POST /v1/rotate/<name>`;
//! * the owner halts a pair and resumes it with its stop token ([`halt`]);
//! * an upgrade of a dialect that the road does not read gets `426`
//!   ([`proto`]);
//! * a node that asks gets sessions readied ahead ([`spares`]);
//! * a node that shows the right node token of a pair that its owner stopped
//!   hears so, until the end that the pair had;
//! * a carrier: the node's socket on a byte stream of the user's, with the
//!   road's side in the client's process ([`carrier`]).
//!
//! The frames are read and written with the codecs of `pod-relay`'s own
//! node (`pod_relay::reverse::framing`, `pod_relay::reverse::control`), so
//! that the two sides cannot drift apart. The table of the pairs is
//! `pod_relay_core::ssh::pairs`; its sockets are [`link::Link`].

pub mod carrier;
pub mod halt;
pub mod link;
pub mod lost;
mod node;
pub(crate) mod operator;
pub mod outbox;
pub mod proto;
pub mod queues;
mod refused;
pub mod spares;

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::names::check_node_name;
use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay::reverse::control::PROTO;
use pod_relay::reverse::{Said, SessionId};
use pod_relay_core::contract::ssh::reverse::FORBIDDEN;
use pod_relay_core::ssh::pairs::{self, Leg, NotMade, Role};
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::stop;
use pod_relay_core::ssh::target::{TOKEN_HEADER, token_of};
use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite};

use link::Pair;
pub use link::Pairs;
use operator::Took;

use super::keys::{proven, whom};
use super::mint::json_answer;
use super::request::{answer, body};
use super::{Mint, Ssh, now_ms};

/// The road pings an operator's socket this often, and drops one that
/// answers nothing for so many intervals; a node's, sooner ([`lost`]), as it
/// would else hold its name against its `409`s.
pub const PING_EVERY: Duration = Duration::from_secs(20);
pub const PINGS_ALLOWED: u32 = 3;
/// How long a socket that the road closed waits for the peer's Close.
pub const CLOSE_WAIT: Duration = Duration::from_secs(5);
/// A planned stop's Close: RFC 6455's "Service Restart", which a client
/// tells apart from a lost link, and connects again after.
pub const RESTART: u16 = stop::CODE;
pub const RESTARTING: &str = stop::REASON;
/// How long a planned stop lets the frames that wait for a socket go out
/// before its `1012`; past it, the Close goes before them.
pub const STOP_GRACE: Duration = Duration::from_millis(stop::GRACE_MS);
/// The contract's wait for a `ready`: `1013 node open timeout` after it.
pub const OPEN_WAIT: Duration = Duration::from_secs(15);
/// The sessions of one node, as `hello` says them.
pub const MAX_SESSIONS: usize = 64;
/// The largest body of a request of the road that is no upgrade: the
/// contract sends `{}`, a halt its words, a rotation a digest.
const BODY_MAX: usize = 4096;
/// The largest body of `/v1/pair` where anyone mints: an object of few fields.
const PAIR_BODY_MAX: usize = 1024;

/// Serve one request of the reverse road on `stream`, of a client at `from`
/// whom its lines name, with its pair once it has one; `sni` is the name
/// that its TLS asked for, which a key's proof of a pair names.
pub async fn request<S>(
    mut stream: S,
    head: Request,
    pending: Vec<u8>,
    ssh: Arc<Ssh>,
    sni: Option<&str>,
    from: Option<IpAddr>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    // A request that is no upgrade has its body read first: a byte left
    // unread would make the end of the connection a reset, which can lose
    // the answer.
    let (pending, sent) = if head.has_token("upgrade", "websocket") {
        (pending, Vec::new())
    } else {
        match body(&mut stream, &head, pending, BODY_MAX, &path).await {
            Ok(sent) => (Vec::new(), sent),
            Err(refused) => return answer(&mut stream, refused).await,
        }
    };
    if path == pod_relay_core::contract::ssh::path::PAIR {
        return pair(&mut stream, &head, &sent, &ssh, sni, from).await;
    }
    let mut parts = path.trim_start_matches('/').splitn(3, '/');
    let (Some("v1"), Some(kind), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
        return answer(&mut stream, refusal(404, &format!("{path}: not found"), &[])).await;
    };
    let role = match kind {
        "node" => Role::Node,
        "connect" | "status" => Role::Connect,
        _ => Role::Stop,
    };
    let now = now_ms();
    let token = token_of(head.header(TOKEN_HEADER), &head.target);
    let find = |role| check_node_name(name).ok().and_then(|()| ssh.pairs.find(name, role, token.as_deref(), now));
    // A node renews its own pair; the connect token renews none.
    let found = find(role).or_else(|| if kind == "renew" { find(Role::Node) } else { None });
    // A token of one leg that the pair's node registered, or that a member of
    // its net drew, for the upgrade of an operator alone.
    let (found, leg) = match (found, kind) {
        (None, "connect") => match leg_of(&ssh, name, token.as_deref(), now) {
            Some((pair, leg)) => (Some(pair), Some(leg)),
            None => (None, None),
        },
        (found, _) => (found, None),
    };
    // Each failed authentication looks the same, as on the default relay.
    let Some(pair) = found else {
        if matches!(kind, "node" | "renew") && refused::stopped(&mut stream, &ssh, name, token.as_deref(), from).await {
            return;
        }
        // Its line names the client alone: the pair's name was not proven.
        // The cause follows the client's words, for the owner.
        let line = owner_line(&ssh, kind, name, token.as_deref());
        let message = if kind == "renew" && head.method == "POST" && token.as_deref().is_none_or(str::is_empty) {
            "reverse: no token received. Send the node or stop token in X-Relay-Token or ?token=."
        } else {
            FORBIDDEN
        };
        return answer(&mut stream, ssh.refused(&Of::client(from), 403, message, Some(line))).await;
    };
    // Each line from here on is this pair's.
    let of = Of::client(from).with_pair(&pair.name);
    // A dialect that the road does not read, said once the token passed and
    // before a token of `once` or of one leg is spent.
    if matches!(kind, "node" | "connect") && proto::refused(&mut stream, &head, kind).await {
        return;
    }
    // A halted pair refuses each operator with its owner's words before a
    // token of `once` or of one leg is spent; a planned stop's first.
    if kind == "connect" && !ssh.pairs.stopping() && halt::refused(&mut stream, &pair, &ssh, &of).await {
        return;
    }
    // It takes this upgrade and no other; a planned stop refuses it below, as
    // it refuses each socket.
    if let (Some(leg), false) = (leg, ssh.pairs.stopping()) {
        return leg_upgrade(stream, head, pending, pair, leg, ssh, of).await;
    }
    let method = head.method.clone();
    match (kind, method.as_str()) {
        ("status", "GET") => {
            let (online, sessions, halted) = {
                let state = pair.lock();
                (state.sockets.node_outbox().is_some(), state.sockets.sessions.len(), state.sockets.halted.clone())
            };
            // The expiry beside the contract's fields, which a renewal moves,
            // so that an operator's file need not name it; a halt.
            let mut body = json!({ "online": online, "sessions": sessions, "expires": pair.expires_ms() });
            halt::status(&mut body, halted.as_ref());
            answer(&mut stream, json_answer(&body)).await
        }
        ("stop", "POST") => {
            let (stopped, sessions) = ssh.pairs.stop(name, now).unwrap_or((false, 0));
            ssh.event_of(&of, "reverse stop");
            answer(&mut stream, json_answer(&json!({ "stopped": stopped, "sessions": sessions }))).await
        }
        ("renew", "POST") => renew(&mut stream, name, token.as_deref(), &ssh, from, &of).await,
        ("rotate", "POST") => rotate(&mut stream, name, &sent, &ssh, &of).await,
        ("halt", "POST") => halt::serve_halt(&mut stream, name, &sent, &ssh, &of).await,
        ("resume", "POST") => halt::serve_resume(&mut stream, name, &ssh, &of).await,
        // A planned stop closes each socket: one that would join now would
        // be cut with no Close, so it waits for the road that comes back.
        ("node" | "connect", _) if ssh.pairs.stopping() => {
            let why = format!("reverse: {RESTARTING}");
            answer(&mut stream, refusal(503, &why, &[("Retry-After", "1")])).await
        }
        ("node", _) => node::join(stream, head, pending, pair, ssh, of).await,
        // A connect token of `once` takes this upgrade, and no other.
        ("connect", _) if !ssh.pairs.spend_connect(&pair) => {
            ssh.event_of(&of, "reverse connect token spent");
            answer(&mut stream, refusal(403, "reverse: forbidden", &[])).await
        }
        ("connect", _) => operator::join(stream, head, pending, pair, ssh, Took::Pair, of).await,
        (_, method) => {
            let allow = if matches!(kind, "stop" | "renew" | "rotate" | "halt" | "resume") { "POST" } else { "GET" };
            let why = format!("{path}: not {method}, but {allow}");
            answer(&mut stream, refusal(405, &why, &[("Allow", allow)])).await
        }
    }
}

/// `POST /v1/pair`: `{name, node_token, connect_token, stop_token, expires}`,
/// for whom the road mints tokens; its line names the pair made.
async fn pair<S>(stream: &mut S, head: &Request, body: &[u8], ssh: &Ssh, sni: Option<&str>, from: Option<IpAddr>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    if head.method != "POST" {
        let why = format!("/v1/pair: not {}, but POST", head.method);
        return answer(stream, refusal(405, &why, &[("Allow", "POST")])).await;
    }
    if matches!(ssh.mint, Mint::Nobody) {
        let why = "/v1/pair: this relay makes no pair, as it mints no token; its owner gives them";
        return answer(stream, refusal(503, why, &[])).await;
    }
    // The size first, as the default relay caps a body: 1 KiB where anyone
    // mints, the mint's 4 KiB where a key's proof comes in it.
    let most = if matches!(ssh.mint, Mint::Anyone) { PAIR_BODY_MAX } else { BODY_MAX };
    if body.len() > most {
        let why = format!("/v1/pair: a body of {most} bytes at most");
        return answer(stream, refusal(413, &why, &[])).await;
    }
    // An object or nothing, as the contract; a key's signed proof comes in it
    // where the road mints for keys. Another field is ignored, `location_hint`
    // too: this relay is one place, and a wish fails no pair.
    let empty = body.iter().all(u8::is_ascii_whitespace);
    if !empty && !serde_json::from_slice::<serde_json::Value>(body).is_ok_and(|v| v.is_object()) {
        return answer(stream, refusal(400, "/v1/pair: the body is a JSON object or nothing", &[])).await;
    }
    // For the keys of a list, as the mint.
    let maker = match proven(ssh, head, sni, pod_relay_core::contract::ssh::path::PAIR, body) {
        Ok(maker) => maker,
        Err(reply) => return answer(stream, reply).await,
    };
    // `?once=1`: a connect token that takes one upgrade alone; the query
    // holds no credential, and the proof of a key signs the path.
    let query = head.target.split_once('?').map(|(_, q)| q).unwrap_or("");
    let once = query.split('&').any(|p| p == "once=1" || p == "once=true");
    // Within its share of the table, among the keys that the road mints for
    // now.
    let keys = whom(&ssh.mint).map_or(0, |whom| whom.count());
    let asker = maker.map(|key| pairs::Asker { key: key.fingerprint(), keys });
    let made = match ssh.pairs.make_for(now_ms(), once, asker.as_ref()) {
        Ok(made) => made,
        Err(NotMade::NameInUse) => {
            return answer(stream, refusal(409, "/v1/pair: the name drawn is in use; pair again", &[])).await;
        }
        Err(NotMade::Full) => {
            let why = format!("/v1/pair: this relay keeps {} pairs already", ssh.pairs.room());
            return answer(stream, refusal(429, &why, &[("Retry-After", "60")])).await;
        }
        // The key's own count and share, and no word of another key's.
        Err(NotMade::Share { holds, share }) => {
            ssh.event_of(&Of::client(from), &format!("/v1/pair: a key past its share of {share} pairs"));
            let why = format!("/v1/pair: this key holds {holds} pairs, past its share of {share} while others wait");
            return answer(stream, refusal(429, &why, &[("Retry-After", "60")])).await;
        }
        Err(NotMade::Failed(why)) => return answer(stream, refusal(503, &format!("/v1/pair: {why}"), &[])).await,
    };
    ssh.event_of(&Of::client(from).with_pair(&made.name), "reverse pair");
    let mut body = json!({
        "name": made.name, "node_token": made.node, "connect_token": made.connect,
        "stop_token": made.stop, "expires": made.expires_ms,
    });
    // Said only when asked, so that the answer of another pair stays the
    // contract's.
    if made.once {
        body["once"] = json!(true);
    }
    answer(stream, json_answer(&body)).await;
}

/// `POST /v1/renew/<name>`, whose token of the node or of the stop was
/// checked: the pair ends 72 h from now, never earlier than it did, with its
/// three tokens, so that each operator's file keeps working; `{"name": ...,
/// "expires": ...}`. A pair that ended meanwhile gets the `403` of each failed
/// authentication, or of a stop. No socket hears of it.
async fn renew<S>(stream: &mut S, name: &str, token: Option<&str>, ssh: &Ssh, from: Option<IpAddr>, of: &Of)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    match ssh.pairs.renew(name, now_ms()) {
        Ok(Some(expires)) => {
            ssh.event_of(of, "reverse renew");
            answer(stream, json_answer(&json!({ "name": name, "expires": expires }))).await
        }
        Ok(None) if refused::stopped(stream, ssh, name, token, from).await => {}
        Ok(None) => answer(stream, refusal(403, FORBIDDEN, &[])).await,
        Err(why) => answer(stream, refusal(503, &format!("/v1/renew: {why}"), &[])).await,
    }
}

/// A token of one leg: its digest, and the member that drew it.
struct LegToken {
    digest: [u8; 32],
    by: Option<[u8; 32]>,
}

/// The pair `name` that takes `token` as a token of one leg at `now`: one
/// that its node registered, or one that a member of its net drew, while the
/// newest list still lets that member begin a leg.
fn leg_of(ssh: &Ssh, name: &str, token: Option<&str>, now: u64) -> Option<(Arc<Pair>, LegToken)> {
    if let Some((pair, digest)) = ssh.pairs.find_leg(name, token, now) {
        return Some((pair, LegToken { digest, by: None }));
    }
    let (pair, digest, key) = ssh.pairs.find_drawn(name, token, now)?;
    super::nets::may_begin(ssh, &pair, &key).then_some((pair, LegToken { digest, by: Some(key) }))
}

/// An operator's upgrade by the token of one leg `leg`: taken only while
/// the pair's node is there to hear of it, as it then registers the next
/// one; else `503`, and the token waits for the node. A token that another
/// upgrade took meanwhile gets the `403` of each failed authentication.
async fn leg_upgrade<S>(
    mut stream: S,
    head: Request,
    pending: Vec<u8>,
    pair: Arc<Pair>,
    leg: LegToken,
    ssh: Arc<Ssh>,
    of: Of,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    // A request that is no upgrade spends nothing.
    if let Err(refused) = pod_ws::server::check_upgrade(&head) {
        return answer(&mut stream, refused.answer()).await;
    }
    let (spent, took) = match leg.by {
        None => (ssh.pairs.spend_leg(&pair, &leg.digest, now_ms()), Took::Leg(leg.digest)),
        Some(key) => (ssh.pairs.spend_drawn(&pair, &leg.digest, now_ms()), Took::Member(key)),
    };
    match spent {
        Leg::Taken => {
            ssh.event_of(&of, "reverse leg token");
            operator::join(stream, head, pending, pair, ssh, took, of).await
        }
        Leg::NoNode => answer(&mut stream, refusal(503, "reverse: node unavailable", &[("Retry-After", "1")])).await,
        Leg::Refused => {
            ssh.event_of(&of, "reverse leg token refused");
            answer(&mut stream, refusal(403, "reverse: forbidden", &[])).await
        }
    }
}

/// `POST /v1/rotate/<name>` with `{"digest": HEX}`, whose stop token was
/// checked: HEX, the SHA-256 of a stop token that the node drew, is the one
/// to come, whose first use makes it the pair's and ends each before it;
/// `{"rotated": true}`. The new token crosses no wire before its use.
async fn rotate<S>(stream: &mut S, name: &str, body: &[u8], ssh: &Ssh, of: &Of)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let asked: Option<serde_json::Value> = serde_json::from_slice(body).ok();
    let digest = asked.as_ref().and_then(|a| a.get("digest")).and_then(serde_json::Value::as_str);
    let Some(next) = digest.and_then(pairs::parse_digest) else {
        let why = "/v1/rotate: the body is {\"digest\": the SHA-256 of the next stop token, in 64 hex digits}";
        return answer(stream, refusal(400, why, &[])).await;
    };
    match ssh.pairs.rotate(name, next, now_ms()) {
        Ok(Some(())) => {
            ssh.event_of(of, "reverse rotate");
            answer(stream, json_answer(&json!({ "rotated": true }))).await
        }
        Ok(None) => answer(stream, refusal(403, "reverse: forbidden", &[])).await,
        Err(why) => answer(stream, refusal(503, &format!("/v1/rotate: {why}"), &[])).await,
    }
}

/// Why a reverse request of `kind` found no pair, for the owner's line
/// alone: the kind from a fixed list and no text of the client's, so that a
/// request that a node or a client makes by mistake is told from a guess at
/// a name. The client gets [`FORBIDDEN`] in each case.
fn forbidden(ssh: &Ssh, kind: &str, name: &str, token: Option<&str>) -> String {
    let kind = match kind {
        "node" => "a node's socket",
        "connect" => "an operator's socket",
        "status" => "a status",
        "stop" => "a stop",
        "renew" => "a renewal",
        "rotate" => "a rotation",
        "halt" => "a halt",
        "resume" => "a resume",
        _ => "a request",
    };
    let why = if check_node_name(name).is_err() {
        "its name is no pair's name"
    } else if token.is_none() {
        "it carried no token"
    } else if !ssh.pairs.holds(name) {
        "no pair of its name is held"
    } else {
        "its token does not open that pair for it: a wrong token, or a token of once that was spent"
    };
    format!("{kind}: {why}")
}

/// The owner's line of a reverse request that no pair took: `refused 403
/// reverse: forbidden (CAUSE)`. A node's socket of a pair's name with no
/// token is the probe of a node's start, which asks whether its way takes
/// the upgrade and wants this refusal: it is said as a probe, so that a
/// healthy start shows no refusal.
fn owner_line(ssh: &Ssh, kind: &str, name: &str, token: Option<&str>) -> String {
    if kind == "node" && token.is_none() && check_node_name(name).is_ok() {
        return "probe 403 reverse: forbidden (a node's socket with no token: a node's start asks so whether its way \
                takes the upgrade)"
            .to_string();
    }
    format!("refused 403 reverse: forbidden ({})", forbidden(ssh, kind, name, token))
}

/// The node's first frame, as the default relay sends it, its version the
/// road's dialect; with `offers`, the tokens of one leg, the stop token's
/// rotation, the halt and the spares beside it, which a node of before keeps
/// as fields that it does not know. `legs` says whether the node may register
/// tokens of one leg, and `limits` are those of its sessions.
fn hello(offers: bool, legs: bool, limits: Said) -> String {
    let hello = json!({ "type": "hello", "version": PROTO, "maxFrameBytes": 65536, "maxSessions": MAX_SESSIONS });
    let mut hello = limits.told(hello);
    if offers {
        if legs {
            hello[pod_e2e::legs::OFFER] = json!(true);
        }
        hello[pod_relay::reverse::legs::ROTATION] = json!(true);
        hello[halt::OFFER] = json!(true);
        hello[spares::OFFER] = json!(true);
    }
    hello.to_string()
}

/// The limits of a session of `pair` that are in force now, for the `hello` to
/// its node and the `ready` to its operator: the bound of the queue of one
/// receiver, and the cap of the pair.
fn limits_of(ssh: &Ssh, pair: &Pair) -> Said {
    Said { queue_bytes: Some(ssh.pairs.queues.one() as u64), session_bytes: Some(pair.session_bytes) }
}

/// `ready {id}` to the operator, with the `limits` of its session.
fn ready(id: &SessionId, limits: Said) -> String {
    limits.told(json!({ "type": "ready", "id": id.as_str() })).to_string()
}

/// `spent {digest}` to the node, before the `open` of the session whose
/// upgrade took the token of one leg of `digest`.
fn spent(digest: &[u8; 32]) -> String {
    json!({ "type": "spent", "digest": pairs::hex(digest) }).to_string()
}

/// `open {id}` to the node.
fn open(id: &SessionId) -> String {
    json!({ "type": "open", "id": id.as_str() }).to_string()
}

/// `close {id}` to the node, with the relay's reason when it ended the
/// session itself; with none when the operator left, as the default relay.
pub(super) fn close(id: &SessionId, why: Option<&str>) -> String {
    match why {
        Some(why) => json!({ "type": "close", "id": id.as_str(), "reason": why }).to_string(),
        None => json!({ "type": "close", "id": id.as_str() }).to_string(),
    }
}

#[cfg(test)]
#[path = "reverse/mod_tests.rs"]
mod tests;
