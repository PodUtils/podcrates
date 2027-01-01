//! A request to a relay that mints for the keys of a list (podssh T-448): podssh's
//! relay role with `--mint keys:FILE`. The request goes as the contract
//! sends it, `{}`; such a relay answers `401` with a challenge of its own,
//! and the request goes once more with this client's Ed25519 key, the
//! challenge and the key's signature of [`message`]. A relay of the
//! contract never answers `401`, so nothing changes for it.
//!
//! The key is the client's of the cache (`client.key`), the one that a
//! node's allowlist lets in, so that one line on each list lets a user in
//! everywhere. The signature binds the relay's name as this request sends
//! it, the path and the challenge, which the relay takes once.

use std::time::Duration;

use pod_proxy::http::Response;
use pod_ws::client::{https_post_json, https_post_json_up_to, https_with_token};
use pod_ws::{ConnectError, Trust};
use serde_json::{Value, json};

use pod_core::entropy::OsEntropy;
use pod_identity::file;

use crate::context::Context;

/// The first bytes of each signed message, and what the key signs: the
/// relay's own (`pod_relay_core::ssh::keys`), so that the two sides cannot
/// drift apart.
pub use pod_relay_core::ssh::keys::{LABEL, message, proof};

/// The most bytes of an answer to a request with a token, as of one with
/// none.
const ANSWER_MOST: usize = 64 * 1024;

/// The `Host` of a request to `host:port`, as pod-ws writes it.
pub fn host_header(host: &str, port: u16) -> String {
    pod_proxy::host::host_header(host, port)
}

/// The challenge of a relay's `401`, when it gives one.
pub fn challenge_of(response: &Response) -> Option<String> {
    if response.status != 401 {
        return None;
    }
    let body: Value = serde_json::from_slice(&response.body).ok()?;
    usable(body.get("challenge")?.as_str()?)
}

/// A challenge that can be sent back: it is shown in no message, so a bound
/// on its size and its characters is all that it needs.
pub(crate) fn usable(challenge: &str) -> Option<String> {
    (challenge.len() <= 512 && challenge.bytes().all(|b| b.is_ascii_graphic())).then(|| challenge.to_string())
}

/// `POST path` with `{}`; when the relay asks for a key, once more with this
/// client's.
pub async fn post(
    ctx: &Context,
    host: &str,
    port: u16,
    path: &str,
    trust: &Trust,
    timeout: Duration,
) -> Result<Response, ConnectError> {
    post_query(ctx, host, port, path, "", trust, timeout).await
}

/// [`post`] to `path` and `query` (`?once=1`, podssh T-226): the proof of a key
/// signs the path alone, as the relay checks it.
pub async fn post_query(
    ctx: &Context,
    host: &str,
    port: u16,
    path: &str,
    query: &str,
    trust: &Trust,
    timeout: Duration,
) -> Result<Response, ConnectError> {
    post_by(ctx, None, host, port, path, query, &json!({}), trust, timeout).await
}

/// [`post_query`] with the key `identity` when the relay asks for one, else
/// this client's: a node proves its own key, the one that the net's
/// document names, so that a member finds its pair by it (podssh T-434). Each
/// request has the fields of `extra`.
#[allow(clippy::too_many_arguments)]
pub async fn post_by(
    ctx: &Context,
    identity: Option<&pod_identity::Identity>,
    host: &str,
    port: u16,
    path: &str,
    query: &str,
    extra: &Value,
    trust: &Trust,
    timeout: Duration,
) -> Result<Response, ConnectError> {
    post_as(ctx, identity, None, host, port, path, query, extra, trust, timeout).await
}

/// [`post_by`] with `token` in the header of each request: the owner's of a
/// labelled pair.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn post_as(
    ctx: &Context,
    identity: Option<&pod_identity::Identity>,
    token: Option<&str>,
    host: &str,
    port: u16,
    path: &str,
    query: &str,
    extra: &Value,
    trust: &Trust,
    timeout: Duration,
) -> Result<Response, ConnectError> {
    let (way, target) = (&ctx.way, format!("{path}{query}"));
    let send = async |body: &[u8]| match token {
        Some(token) => {
            https_with_token(way, "POST", host, port, &target, body, token, ANSWER_MOST, trust, timeout).await
        }
        None => https_post_json(way, host, port, &target, body, trust, timeout).await,
    };
    let first = send(extra.to_string().as_bytes()).await?;
    let Some(challenge) = challenge_of(&first) else { return Ok(first) };
    let loaded;
    let identity = match identity {
        Some(identity) => identity,
        None => {
            loaded = file::load(&ctx.cache.places, &file::client_place(), &mut OsEntropy).map_err(|why| {
                ConnectError::Config(format!("the relay mints for the keys of its list; this client's key: {why}"))
            })?;
            &loaded.identity
        }
    };
    let body = proven(identity, host, port, path, &challenge, extra);
    send(&body).await
}

/// The body of a proven request: the proof of `identity` for `challenge`,
/// beside the fields of `extra`.
fn proven(
    identity: &pod_identity::Identity,
    host: &str,
    port: u16,
    path: &str,
    challenge: &str,
    extra: &Value,
) -> Vec<u8> {
    let mut body: Value =
        serde_json::from_slice(&proof(identity, &host_header(host, port), path, challenge)).unwrap_or_default();
    if let (Some(body), Some(extra)) = (body.as_object_mut(), extra.as_object()) {
        body.extend(extra.clone());
    }
    body.to_string().into_bytes()
}

/// `POST path` that proves `identity` and sends the fields of `extra` beside
/// the proof. `next`, the challenge that the relay gave with its last answer,
/// saves the round trip of the `401`: with none, or one that ended, the relay
/// gives a new one, which is signed once. The answer has `most` bytes at most.
#[allow(clippy::too_many_arguments)]
pub async fn post_proven(
    ctx: &Context,
    identity: &pod_identity::Identity,
    host: &str,
    port: u16,
    path: &str,
    extra: &Value,
    next: Option<String>,
    most: usize,
    trust: &Trust,
    timeout: Duration,
) -> Result<Response, ConnectError> {
    let signed = |challenge: &str| proven(identity, host, port, path, challenge, extra);
    let body = next.map_or_else(|| b"{}".to_vec(), |challenge| signed(&challenge));
    let first = https_post_json_up_to(&ctx.way, host, port, path, &body, most, trust, timeout).await?;
    let Some(challenge) = challenge_of(&first) else { return Ok(first) };
    https_post_json_up_to(&ctx.way, host, port, path, &signed(&challenge), most, trust, timeout).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_names_its_purpose_the_relay_the_path_and_the_challenge() {
        let m = message("relay-a.test:8443", "/v1/mint", "c1.x");
        assert!(m.starts_with(LABEL));
        assert!(m.ends_with(b"relay-a.test:8443\0/v1/mint\0c1.x"));
        assert_ne!(message("relay-b.test", "/v1/mint", "c1.x"), message("relay-a.test", "/v1/mint", "c1.x"));
        assert_ne!(message("h", "/v1/pair", "c"), message("h", "/v1/mint", "c"));
        assert_eq!(host_header("relay-a.test", 443), "relay-a.test");
        assert_eq!(host_header("::1", 8443), "[::1]:8443");
    }

    /// The proof signs the `Host` that goes: an IPv6 relay on port 443 has
    /// it in brackets, as pod-ws sends it (T-245).
    #[test]
    fn the_host_of_an_ipv6_relay_on_443_is_in_brackets() {
        assert_eq!(host_header("::1", 443), "[::1]");
        assert_eq!(host_header("2001:db8::1", 443), "[2001:db8::1]");
        assert_eq!(host_header("[2001:db8::1]", 443), "[2001:db8::1]", "no second brackets");
    }

    #[test]
    fn a_proof_verifies_under_its_key_alone() {
        use base64::Engine as _;
        let identity = pod_identity::Identity::from_seed(&[7; 32]);
        let body: Value = serde_json::from_slice(&proof(&identity, "h", "/v1/mint", "c1.x")).unwrap();
        let key = pod_identity::PublicKey::parse(body["key"].as_str().unwrap()).unwrap();
        let signature = base64::engine::general_purpose::STANDARD.decode(body["signature"].as_str().unwrap()).unwrap();
        let signature: [u8; 64] = signature.try_into().unwrap();
        assert!(key.verifies(&message("h", "/v1/mint", "c1.x"), &signature));
        assert!(!key.verifies(&message("h", "/v1/mint", "c1.y"), &signature), "another challenge");
        let other = pod_identity::Identity::from_seed(&[8; 32]).public();
        assert!(!other.verifies(&message("h", "/v1/mint", "c1.x"), &signature), "another key");
    }

    #[test]
    fn only_a_401_with_a_challenge_asks_for_a_key() {
        let answer = |status: u16, body: &str| Response {
            status,
            reason: String::new(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            url: String::new(),
        };
        assert_eq!(challenge_of(&answer(401, r#"{"challenge":"c1.abc"}"#)).as_deref(), Some("c1.abc"));
        assert_eq!(challenge_of(&answer(200, r#"{"challenge":"c1.abc"}"#)), None);
        assert_eq!(challenge_of(&answer(401, "no")), None);
        assert_eq!(challenge_of(&answer(401, r#"{"challenge":"a b"}"#)), None);
    }
}
