//! The nets of a public relay (`docs/relay-nets.md`, T-4529; `podrelay serve
//! --nets`): `POST /v1/net/OWNER/put`, `get`, `pair` and `leg/KEY`. The
//! relay keeps one signed list for each owner's key, gives it to its members,
//! makes the pairs of their nodes, and draws legs by key between them. The
//! table and each decision are `pod_relay_core::ssh::nets`'s.
//!
//! A new list ends what the keys that left opened, before the put is
//! answered ([`part`]). A leg that begins while the put runs is looked at
//! again once its session is in the pair's table ([`stays`]): either the put
//! sees the session, or the session sees the new list.
//!
//! No line names an owner or a key.

use std::net::IpAddr;
use std::sync::Arc;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_proxy::http::request::Request;
use pod_relay::reverse::SessionId;
use pod_relay_core::ssh::brake::Who;
pub use pod_relay_core::ssh::nets::table::{Admits, Keep, Limits, Nets};
use pod_relay_core::ssh::nets::{
    Ask, Code, GONE, GONE_CODE, Key, NEXT_MS, OwnerId, REQUEST_MOST, Refusal, asked, have, lower_hex, not_listed,
    record::Put,
};
use pod_relay_core::ssh::pairs::{Net, NoLeg, NoPair};
use pod_relay_core::ssh::proof::{self, Asked, Names, Read};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

use super::keys::{ask as ask_for, misnamed};
use super::mint::{BODY_MOST, json_answer};
use super::request::{PAGE_READS, answer, body, refusal};
use super::reverse::Pairs;
use super::reverse::link::{Pair, Session};
use super::reverse::outbox::Outbox;
use super::{Ssh, now_ms};

/// Serve one request of a net on `stream`, of a client at `from`; `sni` is
/// the name that its TLS asked for, which a proof names.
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
    let Some(held) = ssh.nets.clone() else {
        // The words of a path that no road has.
        let _ = body(stream, head, pending, BODY_MOST, &path).await;
        return answer(stream, refusal(404, &format!("{path}: not found"), &[])).await;
    };
    // A request past the bound is read whole up to twice of it, so that its
    // client reads the answer, and not a reset.
    let reply = match body(stream, head, pending, 2 * REQUEST_MOST, &path).await {
        Ok(sent) if sent.len() > REQUEST_MOST => too_large(),
        Ok(sent) => served(&held, ssh, head, sni, from, &path, sent).await.unwrap_or_else(|why| refused(&why)),
        // The client went away.
        Err(reply) if reply.is_empty() => return,
        Err(_) => too_large(),
    };
    answer(stream, reply).await;
}

async fn served(
    held: &Arc<Nets>,
    ssh: &Ssh,
    head: &Request,
    sni: Option<&str>,
    from: Option<IpAddr>,
    path: &str,
    sent: Vec<u8>,
) -> Result<Vec<u8>, Refusal> {
    held.count(Who::of(from))?;
    if head.method != "POST" {
        return Err(Refusal::new(Code::Method, format!("not {}, but POST", pod_core::text::one_line(&head.method))));
    }
    let (owner, ask) = asked(path)?;
    if ask == Ask::Put {
        return Ok(json_answer(&put(held, ssh, owner, Put::read(&sent)?, Who::of(from)).await?));
    }
    // The form of the request first: a wrong one is no request with no proof.
    let have = have(&sent)?;
    let now = now_ms();
    let (challenge, ends) = next(ssh, now)?;
    let host = head.header("host").unwrap_or_default();
    // With no name of its own, the road takes no proof of a net.
    let asked = Asked { host, sni, names: Names::Own(&ssh.names), path, body: &sent };
    let signed = match proof::read(&ssh.once, &asked, now, lower_hex) {
        Read::Signed(signed) => signed,
        Read::Bare | Read::Stale => return Ok(ask_for(&challenge, ends)),
        Read::Refused(why) => {
            if let Some(cause) = misnamed(ssh, host, sni) {
                ssh.event(&format!("net: refused, {cause}"));
            }
            return Err(Refusal::new(Code::BadProof, why));
        }
    };
    let key = signed.key;
    // One use for what makes something, once the key may ask for it.
    let first = || ssh.answered.take(&signed.challenge, signed.ends, now);
    let mut out = match ask {
        Ask::Pair => {
            held.member(&owner, &key, now)?;
            if !first() {
                return Ok(ask_for(&challenge, ends));
            }
            pair(held, ssh, owner, key).await?
        }
        Ask::Leg(node) => {
            held.leg(&owner, &key, &node, now)?;
            if !first() {
                return Ok(ask_for(&challenge, ends));
            }
            leg(ssh, &owner, &node, &key)?
        }
        // A put has no proof: it was answered above.
        Ask::Get | Ask::Put => held.read(&owner, &key, have, now)?,
    };
    out["next"] = json!({ "challenge": challenge, "expires": ends });
    Ok(json_answer(&out))
}

/// A challenge for the next request of a key, and its end.
fn next(ssh: &Ssh, now: u64) -> Result<(String, u64), Refusal> {
    let mut nonce = [0u8; 16];
    OsEntropy.fill(&mut nonce).map_err(|_| Refusal::new(Code::Store, "this host gives no random bytes").wait(30))?;
    Ok(ssh.once.challenge(now, NEXT_MS, nonce))
}

/// Run `work`, which writes to the disk, off the tasks of the sockets; it
/// goes on to its end when the client goes away.
async fn off_the_sockets<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
) -> Result<T, Refusal> {
    let failed = |_| Refusal::new(Code::Store, "the relay could not finish the request").wait(30);
    tokio::task::spawn_blocking(work).await.map_err(failed)?
}

/// Take a list, then end what the keys that left opened.
async fn put(held: &Arc<Nets>, ssh: &Ssh, owner: OwnerId, put: Put, who: Who) -> Result<Value, Refusal> {
    let (nets, pairs, now) = (held.clone(), ssh.pairs.clone(), now_ms());
    let (took, ended) = off_the_sockets(move || {
        let took = nets.put(&owner, put, who, now)?;
        Ok((took, part(&nets, &pairs, &owner)))
    })
    .await?;
    if took.changed {
        ssh.event(&format!("net: a list taken, {ended} pairs and legs of keys that left ended"));
    }
    Ok(json!({ "serial": took.serial, "taken": took.taken_ms, "now": now, "changed": took.changed }))
}

/// Make the pair of the node of `key`.
async fn pair(held: &Arc<Nets>, ssh: &Ssh, owner: OwnerId, key: Key) -> Result<Value, Refusal> {
    let (nets, pairs, now) = (held.clone(), ssh.pairs.clone(), now_ms());
    let made = off_the_sockets(move || {
        let made = pairs.make_in(now, Net { owner: owner.0, member: key }).map_err(|why| match why {
            NoPair::Full => {
                Refusal::new(Code::PairsFull, "the key or its net has its pairs, each with a node").wait(60)
            }
            NoPair::Failed(_) => Refusal::new(Code::Store, "the relay could not make the pair").wait(30),
        })?;
        // A list that came meanwhile, and did not see this pair.
        if !nets.names(&owner, &key) {
            pairs.end(&made.name, GONE_CODE, GONE);
            return Err(not_listed());
        }
        Ok(made)
    })
    .await?;
    ssh.event("net: a pair made");
    Ok(json!({
        "name": made.name, "node_token": made.node, "stop_token": made.stop, "expires": made.expires_ms,
    }))
}

/// Draw a leg to the node of `node` for `key`.
fn leg(ssh: &Ssh, owner: &OwnerId, node: &Key, key: &Key) -> Result<Value, Refusal> {
    let (name, token, expires) = ssh.pairs.draw_in(&owner.0, node, key, now_ms()).map_err(|why| match why {
        NoLeg::NoPair => Refusal::new(Code::NoNode, "the node of that key is not joined in this net"),
        NoLeg::Failed(_) => Refusal::new(Code::Store, "this host gives no random bytes").wait(30),
    })?;
    ssh.event("net: a leg drawn");
    Ok(json!({ "name": name, "token": token, "expires": expires }))
}

/// Whether the newest list of the net of `pair` names `key`, so that what it
/// opened stays.
pub(super) fn stays(ssh: &Ssh, pair: &Pair, key: &Key) -> bool {
    let (Some(held), Some(net)) = (&ssh.nets, pair.net()) else { return false };
    held.names(&OwnerId(net.owner), key)
}

/// Send the `open` of the session `id` to `node`, unless the session went
/// meanwhile. It goes under the lock of the pair: whoever ends the session
/// takes it out of the table first, and then tells the node, so that the node
/// never hears a `close` before its `open` and keeps a session that nobody
/// ends.
pub(super) fn open_unless_gone(pair: &Pair, node: &Outbox, id: &SessionId, open: String) -> bool {
    let state = pair.lock();
    let there = state.sockets.sessions.contains_key(id);
    if there {
        node.text(open);
    }
    there
}

/// Whether `key` may begin a leg to `pair` now: its list names it, and has
/// not ended.
pub(super) fn may_begin(ssh: &Ssh, pair: &Pair, key: &Key) -> bool {
    let (Some(held), Some(net)) = (&ssh.nets, pair.net()) else { return false };
    held.member(&OwnerId(net.owner), key, now_ms()).is_ok()
}

/// End each pair and each leg of the net of `owner` whose key its newest
/// list does not name: how many. A leg ends before what waits for it, and its
/// node hears `close`.
pub fn part(held: &Nets, pairs: &Pairs, owner: &OwnerId) -> usize {
    let stays = |key: &Key| held.names(owner, key);
    let before = pairs.in_nets();
    let stay = pairs.part(&owner.0, &stays, GONE_CODE, GONE);
    let mut ended = before.saturating_sub(pairs.in_nets());
    for pair in stay {
        let (gone, node) = {
            let mut state = pair.lock();
            let sessions = &state.sockets.sessions;
            let left = sessions.iter().filter(|(_, session)| session.by.is_some_and(|key| !stays(&key)));
            let left: Vec<SessionId> = left.map(|(id, _)| *id).collect();
            let gone: Vec<(SessionId, Session)> =
                left.into_iter().filter_map(|id| state.sockets.forget(&id).map(|session| (id, session))).collect();
            (gone, state.sockets.node_outbox())
        };
        for (id, session) in gone {
            if let Some(node) = &node {
                node.drop_session(&id);
                node.text(super::reverse::close(&id, Some(GONE)));
            }
            session.operator.abort(GONE_CODE, GONE);
            ended += 1;
        }
    }
    ended
}

/// Drop what is due, and end the pairs of the lists that went: the work of
/// each hour. A line for a write that failed.
pub fn tidy(ssh: &Ssh) {
    let Some(held) = &ssh.nets else { return };
    let done = held.tidy(now_ms());
    for owner in &done.dropped {
        part(held, &ssh.pairs, owner);
    }
    if !done.dropped.is_empty() {
        ssh.event(&format!("net: {} lists dropped, not used or ended", done.dropped.len()));
    }
    if let Some(why) = done.failed.first() {
        ssh.event(&format!("net: {} records not changed, the first: {why}", done.failed.len()));
    }
}

/// The answer of a request past the bound, also of one that HTTP/2 did not
/// take whole.
pub(crate) fn too_large() -> Vec<u8> {
    refused(&Refusal::new(Code::TooLarge, format!("a request of {REQUEST_MOST} bytes at most")))
}

/// The answer of `refusal`: its status, its JSON, and when to try again.
fn refused(refusal: &Refusal) -> Vec<u8> {
    let (status, _, _) = refusal.code.row();
    let reason = match status {
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Insufficient Storage",
    };
    let body = refusal.json().to_string();
    let wait = refusal.wait_s.map(|wait| format!("Retry-After: {wait}\r\n")).unwrap_or_default();
    let allow = if refusal.code == Code::Method { "Allow: POST\r\n" } else { "" };
    let (mark, by) = (pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER);
    let (reads, whom) = PAGE_READS;
    let length = body.len();
    format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {length}\r\n\
         Cache-Control: no-store\r\n{wait}{allow}{mark}: {by}\r\n{reads}: {whom}\r\nConnection: close\r\n\r\n{body}"
    )
    .into_bytes()
}

/// `nets` of `/health`: counts, with no name and no key.
pub fn health(held: &Nets, pairs: &Pairs) -> Value {
    let (lists, floors) = held.counts();
    json!({ "lists": lists, "floors": floors, "pairs": pairs.in_nets() })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use pod_relay_core::ssh::pairs::Role;
    use pod_ws::session::RelaySession;

    use super::*;

    /// A list that lacks the member comes after the leg looked at it, and
    /// before its `open`: the node hears no `open` of the session that went.
    #[tokio::test]
    async fn a_session_that_went_before_its_open_gets_none() {
        let pairs = Pairs::in_memory();
        let made = pairs.make(1_000).unwrap();
        let pair = pairs.find(&made.name, Role::Node, Some(&made.node), 2_000).unwrap();
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        let session = Arc::new(pod_ws::server::session(ours, Vec::new(), None));
        let node = Outbox::start(session, pairs.writers.clone());
        let end = RelaySession::new(theirs, Vec::new(), None, Duration::from_secs(10));
        let heard = async || {
            let read = tokio::time::timeout(Duration::from_secs(10), end.read_frame()).await;
            String::from_utf8(read.expect("a frame in time").expect("a frame").payload).unwrap()
        };
        let id = SessionId::parse(b"0123456789abcdef0123456789abcdef").unwrap();
        let session = Session { operator: node.clone(), ready: false, answer: None, bytes: 0, by: Some([1; 32]) };
        pair.lock().sockets.sessions.insert(id, session);
        assert!(open_unless_gone(&pair, &node, &id, "open 1".into()));
        assert_eq!(heard().await, "open 1");
        pair.lock().sockets.forget(&id);
        assert!(!open_unless_gone(&pair, &node, &id, "open 2".into()));
        node.text("after".into());
        assert_eq!(heard().await, "after");
    }

    #[test]
    fn a_refusal_has_its_status_its_code_and_its_wait() {
        let text = String::from_utf8(refused(&Refusal::new(Code::SlowDown, "slow").wait(7))).unwrap();
        assert!(text.starts_with("HTTP/1.1 429 Too Many Requests\r\n"), "{text}");
        assert!(text.contains("\r\nRetry-After: 7\r\n") && text.contains("\"code\":\"slow_down\""), "{text}");
        let text = String::from_utf8(refused(&Refusal::new(Code::Full, "full"))).unwrap();
        assert!(text.starts_with("HTTP/1.1 507 ") && !text.contains("Retry-After"), "{text}");
        assert!(text.contains("\"retry\":false"), "{text}");
        assert!(
            pod_relay_core::ssh::nets::path(&OwnerId([0; 32]), &Ask::Put)
                .starts_with(pod_relay_core::ssh::routes::path::NET)
        );
    }
}
