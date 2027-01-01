//! The labelled pairs at the road (`pod_relay_core::ssh::pairs::Label`), and
//! the requests of their owner:
//!
//! * `POST /v1/owner` with `{}` or `{"life_s": N}`: a token of the owner. Where
//!   the road mints for keys, the key proves itself and names the owner. Else
//!   a token that is sent names it, and with none it is a new one.
//! * The same with `"end_others": true`: each token of before ends, and the
//!   answer has the next one. Where the road mints for keys the key alone asks
//!   it, so that nobody who found a token locks its owner out.
//! * `GET /v1/labels`, `GET /v1/labels/LABEL`: the labels, or the pairs of one.
//! * `POST /v1/labels/LABEL/revoke`: the end of each pair of the label.
//!
//! The owner's token comes in `X-Relay-Token` and never in a URL. No token of
//! a pair opens a request of here, and no answer has a token of a pair.

use std::collections::BTreeMap;
use std::net::IpAddr;

use pod_proxy::http::request::Request;
use pod_relay_core::ssh::owner::{self, LIFE_LEAST_MS, LIFE_MOST_MS, LIFE_MS, Owned, Owner};
use pod_relay_core::ssh::pairs::{self, LABEL_MOST, LIFETIME_MS, Label, Made, PER_LABEL, PER_OWNER, Wish};
use pod_relay_core::ssh::routes::path::{LABELS, OWNER, PAIR};
use pod_relay_core::ssh::said::Of;
use pod_relay_core::ssh::target::TOKEN_HEADER;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

use super::keys::proven;
use super::mint::{BODY_MOST, json_answer, once_asked};
use super::request::{answer, body, refusal};
use super::reverse::link::{Pair, system};
use super::{Mint, Ssh, now_ms};

/// The version of these requests, as `/relays.json` names it.
pub const VERSION: u64 = 1;

/// What `/relays.json` says of the labels; none for a road that makes no pair
/// or that has no secret for a token.
pub fn offer(ssh: &Ssh) -> Option<Value> {
    (ssh.reverse_on() && !ssh.forward.is_empty()).then(|| {
        json!({
            "version": VERSION, "per_label": PER_LABEL, "per_owner": PER_OWNER, "label_bytes": LABEL_MOST,
            "owner_life_s": LIFE_MS / 1000, "owner_life_most_s": LIFE_MOST_MS / 1000,
        })
    })
}

/// Serve one request of an owner on `stream`, of a client at `from`; `sni` is
/// the name that its TLS asked for, which the proof of a key names.
pub async fn request<S>(
    stream: &mut S,
    head: &Request,
    pending: Vec<u8>,
    ssh: &Ssh,
    sni: Option<&str>,
    from: Option<IpAddr>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    let reply = match body(stream, head, pending, BODY_MOST, &path).await {
        Err(reply) => reply,
        Ok(sent) if path == OWNER => owner_token(ssh, head, &sent, sni, from).unwrap_or_else(|refused| refused),
        Ok(_) => of_labels(ssh, head, &path, from).unwrap_or_else(|refused| refused),
    };
    answer(stream, reply).await
}

/// `POST /v1/owner`; `Err` is a refusal.
fn owner_token(
    ssh: &Ssh,
    head: &Request,
    sent: &[u8],
    sni: Option<&str>,
    from: Option<IpAddr>,
) -> Result<Vec<u8>, Vec<u8>> {
    only(head, OWNER, "POST")?;
    if matches!(ssh.mint, Mint::Nobody) {
        return Err(refusal(503, &format!("{OWNER}: this relay makes no pair, so nobody owns one"), &[]));
    }
    let Some(secret) = ssh.forward.first() else {
        return Err(refusal(503, &format!("{OWNER}: this relay has no secret for a token"), &[]));
    };
    let asked = object(sent, OWNER)?;
    let life_ms = span(&asked, "life_s", LIFE_LEAST_MS, LIFE_MOST_MS, OWNER)?.unwrap_or(LIFE_MS);
    let end_others = match asked.get("end_others") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(end)) => *end,
        Some(_) => return Err(refusal(400, &format!("{OWNER}: \"end_others\" is true or false"), &[])),
    };
    let now = now_ms();
    let owner = match (proven(ssh, head, sni, OWNER, sent)?, sent_token(head)) {
        // A key names its owner alone: a token beside it says nothing.
        (Some(key), _) => Owner::of_key(&key.fingerprint()),
        (None, Some(token)) => taken(ssh, token, now, from)?.owner,
        (None, None) if end_others => {
            let why = format!("{OWNER}: \"end_others\" needs the owner's token in {TOKEN_HEADER}");
            return Err(refusal(400, &why, &[]));
        }
        (None, None) => Owner::draw(&system()).map_err(|why| refusal(503, &format!("{OWNER}: {why}"), &[]))?,
    };
    let issued = if end_others {
        match ssh.pairs.end_tokens(&owner, now) {
            Ok(Some(issued)) => issued,
            Ok(None) => {
                let why = format!("{OWNER}: this relay keeps no more owners whose tokens ended; ask again later");
                return Err(refusal(429, &why, &[("Retry-After", "3600")]));
            }
            Err(why) => return Err(refusal(503, &format!("{OWNER}: no token ended: {why}"), &[])),
        }
    } else {
        ssh.pairs.issue_at(&owner, now)
    };
    let (token, expires) = owner::mint_at(secret, &owner, issued, now, life_ms)
        .map_err(|why| refusal(503, &format!("{OWNER}: {why}"), &[]))?;
    ssh.event_of(&Of::client(from), if end_others { "owner token, each one of before ended" } else { "owner token" });
    let mut said = json!({ "owner_token": token, "owner": owner.hex(), "expires": expires });
    if end_others {
        said["ended_others"] = json!(true);
    }
    Ok(json_answer(&said))
}

/// The list of the labels, or of the pairs of one, or the end of one.
fn of_labels(ssh: &Ssh, head: &Request, path: &str, from: Option<IpAddr>) -> Result<Vec<u8>, Vec<u8>> {
    let now = now_ms();
    let owned = taken(ssh, sent_token(head).unwrap_or_default(), now, from)?;
    let rest = path.strip_prefix(LABELS).unwrap_or_default().trim_start_matches('/');
    if rest.is_empty() {
        only(head, path, "GET")?;
        return Ok(json_answer(&labels(ssh, &owned, now)));
    }
    let (label, revoke) = match rest.split_once('/') {
        None => (rest, false),
        Some((label, "revoke")) => (label, true),
        Some(_) => return Err(refusal(404, &format!("{LABELS}: use {LABELS}/LABEL or {LABELS}/LABEL/revoke"), &[])),
    };
    if !pairs::is_label(label) {
        return Err(refusal(400, &format!("{LABELS}: {}", label_rule()), &[]));
    }
    if !revoke {
        only(head, path, "GET")?;
        let pairs = ssh.pairs.labelled(&owned.owner, Some(label), now);
        let rows: Vec<Value> = pairs.iter().map(|pair| row(pair)).collect();
        return Ok(json_answer(&json!({ "label": label, "pairs": rows })));
    }
    only(head, path, "POST")?;
    match ssh.pairs.revoke(&owned.owner, label, now) {
        Ok(done) => {
            ssh.event_of(&Of::client(from), &format!("label revoked: {} pairs", done.pairs));
            let (pairs, nodes, sessions) = (done.pairs, done.nodes, done.sessions);
            Ok(json_answer(&json!({ "label": label, "revoked": pairs, "nodes": nodes, "sessions": sessions })))
        }
        Err(why) => {
            ssh.event_of(&Of::client(from), &format!("label revoked, and not written: {why}"));
            let why = format!("{LABELS}: the pairs ended, and a restart can bring them back: {why}; ask again");
            Err(refusal(503, &why, &[("Retry-After", "5")]))
        }
    }
}

/// `GET /v1/labels`: each label of the owner with its counts.
fn labels(ssh: &Ssh, owned: &Owned, now: u64) -> Value {
    let mut counts: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    for pair in ssh.pairs.labelled(&owned.owner, None, now) {
        let Some(label) = pair.label() else { continue };
        let (online, sessions) = joined(&pair);
        let [pairs, nodes, all] = counts.entry(label.name().to_string()).or_default();
        (*pairs, *nodes, *all) = (*pairs + 1, *nodes + usize::from(online), *all + sessions);
    }
    let rows: Vec<Value> = counts
        .into_iter()
        .map(|(label, [pairs, online, sessions])| {
            json!({ "label": label, "pairs": pairs, "online": online, "sessions": sessions })
        })
        .collect();
    json!({ "owner": owned.owner.hex(), "expires": owned.expires_ms, "labels": rows })
}

fn joined(pair: &Pair) -> (bool, usize) {
    let state = pair.lock();
    (state.sockets.node_outbox().is_some(), state.sockets.sessions.len())
}

/// One pair of a list.
fn row(pair: &Pair) -> Value {
    let (online, sessions) = joined(pair);
    let halted = pair.lock().sockets.halted.is_some();
    json!({
        "name": pair.name, "online": online, "sessions": sessions, "expires": pair.expires_ms(),
        "fixed": pair.fixed(), "halted": halted,
    })
}

/// What a request of `/v1/pair` with the body `sent` asks for. A label or an
/// end that cannot be given is refused, never left out: its maker would keep a
/// pair that it cannot find, or that outlives its lease.
pub(super) fn wish(ssh: &Ssh, head: &Request, sent: &[u8], from: Option<IpAddr>) -> Result<Wish, Vec<u8>> {
    let asked = object(sent, PAIR)?;
    let life_ms = span(&asked, "ttl_s", pairs::LIFE_LEAST_MS, LIFETIME_MS, PAIR)?;
    let label = match asked.get("label") {
        None | Some(Value::Null) => None,
        Some(name) => {
            let name = name.as_str().filter(|name| pairs::is_label(name));
            let name = name.ok_or_else(|| refusal(400, &format!("{PAIR}: {}", label_rule()), &[]))?;
            let owned = taken(ssh, sent_token(head).unwrap_or_default(), now_ms(), from)?;
            Label::new(owned.owner, name)
        }
    };
    // The query holds no credential, and the proof of a key signs the path.
    Ok(Wish { once: once_asked(&head.target), life_ms, label })
}

/// What the answer for a new pair says beside the contract's fields: only what
/// its maker asked for, so that the answer of another pair stays the
/// contract's.
pub(super) fn told(said: &mut Value, made: &Made, wish: &Wish) {
    for (name, given) in [("once", made.once), ("fixed", made.fixed)] {
        if given {
            said[name] = json!(true);
        }
    }
    if let Some(label) = &wish.label {
        said["label"] = json!(label.name());
    }
}

/// The refusal of a pair past the bound of its label or of its owner.
pub(super) fn past(of: &str, most: usize) -> Vec<u8> {
    let why = format!("{PAIR}: the {of} holds {most} pairs, its most; stop one, or revoke a label");
    refusal(429, &why, &[("Retry-After", "60")])
}

/// Whose `token` is, or the `403`.
fn taken(ssh: &Ssh, token: &str, now: u64, from: Option<IpAddr>) -> Result<Owned, Vec<u8>> {
    ssh.pairs.owned(&ssh.forward, token, now).map_err(|why| {
        let line = format!("refused 403 {} (an owner's token)", why.words());
        ssh.refused(&Of::client(from), 403, why.words(), Some(line))
    })
}

/// The token of the header alone: a URL is kept in logs.
fn sent_token(head: &Request) -> Option<&str> {
    head.header(TOKEN_HEADER).map(str::trim).filter(|token| !token.is_empty())
}

fn label_rule() -> String {
    format!("a label is 1 to {LABEL_MOST} bytes of a-z, 0-9, '.', '-' and '_', not first '.' or '-'")
}

/// The refusal of another method than `method`.
fn only(head: &Request, path: &str, method: &str) -> Result<(), Vec<u8>> {
    match head.method == method {
        true => Ok(()),
        false => Err(refusal(405, &format!("{path}: not {}, but {method}", head.method), &[("Allow", method)])),
    }
}

/// The body of a request: a JSON object, or nothing.
fn object(sent: &[u8], path: &str) -> Result<Value, Vec<u8>> {
    if sent.iter().all(u8::is_ascii_whitespace) {
        return Ok(json!({}));
    }
    let read = serde_json::from_slice::<Value>(sent).ok().filter(Value::is_object);
    read.ok_or_else(|| refusal(400, &format!("{path}: the body is a JSON object or nothing"), &[]))
}

/// The whole seconds of the member `name`, in ms, from `least` to `most`.
fn span(asked: &Value, name: &str, least: u64, most: u64, path: &str) -> Result<Option<u64>, Vec<u8>> {
    let Some(given) = asked.get(name).filter(|given| !given.is_null()) else { return Ok(None) };
    let ms = given.as_u64().and_then(|seconds| seconds.checked_mul(1000)).filter(|ms| (least..=most).contains(ms));
    let why = || format!("{path}: \"{name}\" is a whole number of seconds from {} to {}", least / 1000, most / 1000);
    ms.map(Some).ok_or_else(|| refusal(400, &why(), &[]))
}
