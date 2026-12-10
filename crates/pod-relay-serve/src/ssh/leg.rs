//! `POST /v1/leg/<KEY>` (podssh T-434): a member of the owner's net that
//! reaches a node by no other road asks the road for a leg to the pair that
//! the node's key KEY made here. The asker proves its own key as for a mint
//! (the `401` with a challenge, then the signature of it, [`super::keys`]);
//! the answer is `{"name", "token", "expires"}`, a token of one leg of that
//! pair (`pod_relay_core::ssh::pairs::Pairs::draw_leg`) for one upgrade of
//! `/v1/connect/<name>`. Only a road that mints for keys gives one: a road
//! that mints for anyone would hand a stranger a way to a member's node. The
//! node is told which token an upgrade took, as for each token of one leg;
//! the end-to-end channel above still holds the node's allowlist.

use pod_identity::PublicKey;
use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::ssh::pairs::NoLeg;
use pod_relay_core::ssh::routes::path::LEG as PREFIX;
use serde_json::json;
use tokio::io::{AsyncRead, AsyncWrite};

use super::keys::{proven, whom};
use super::mint::json_answer;
use super::request::{answer, body};
use super::{Ssh, now_ms};

/// The body is the proof: a key, a challenge, a signature.
const BODY_MAX: usize = 4096;

/// Serve one request for a leg on `stream`; `sni` is the name that its TLS
/// asked for, which the proof names.
pub async fn request<S>(stream: &mut S, head: &Request, pending: Vec<u8>, ssh: &Ssh, sni: Option<&str>)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let path = head.target.split('?').next().unwrap_or_default().to_string();
    if head.method != "POST" {
        let why = format!("{path}: not {}, but POST", head.method);
        return answer(stream, refusal(405, &why, &[("Allow", "POST")])).await;
    }
    let sent = match body(stream, head, pending, BODY_MAX, &path).await {
        Ok(sent) => sent,
        Err(reply) => return answer(stream, reply).await,
    };
    let Some(maker) = path.strip_prefix(PREFIX).and_then(PublicKey::parse) else {
        let why = format!("{path}: the node's key is 64 hex digits after {PREFIX}");
        return answer(stream, refusal(400, &why, &[])).await;
    };
    if whom(&ssh.mint).is_none() {
        let why = format!("{PREFIX}: this relay gives a leg only to the keys that it mints for");
        return answer(stream, refusal(403, &why, &[])).await;
    }
    // The asker's key, proven; `Ok(None)` comes only from a road with no
    // list, which the check above refused.
    match proven(ssh, head, sni, &path, &sent) {
        Ok(Some(_)) => {}
        Ok(None) => return answer(stream, refusal(403, &format!("{path}: no key proven"), &[])).await,
        Err(reply) => return answer(stream, reply).await,
    }
    match ssh.pairs.draw_leg(&maker.fingerprint(), now_ms()) {
        Ok((name, token, expires)) => {
            ssh.event("leg drawn");
            answer(stream, json_answer(&json!({ "name": name, "token": token, "expires": expires }))).await
        }
        // The same words for no pair and a node not joined: the asker learns
        // nothing of a key's pairs that its node does not serve now.
        Err(NoLeg::NoPair) => {
            let why = format!("{PREFIX}: no node of that key is joined here");
            answer(stream, refusal(404, &why, &[])).await
        }
        Err(NoLeg::Failed(why)) => answer(stream, refusal(503, &format!("{PREFIX}: {why}"), &[])).await,
    }
}
