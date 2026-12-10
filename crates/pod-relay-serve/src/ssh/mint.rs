//! `POST /v1/mint`: an `ephm1` token of the scope of the name asked for
//! (`pod_relay_core::token`), or with `?once=1` a token of one session
//! (`pod_relay_core::ssh::once`), which one upgrade spends. Another method
//! gets `405`. The body of a mint is `{}` and is read first: a byte left
//! unread would make the end of the connection a reset, which can lose the
//! answer. Where the road mints for keys, the body holds the proof of a key
//! ([`super::keys`]), and the sessions of the token count against that key.

use std::net::IpAddr;

use pod_core::entropy::{Entropy, OsEntropy};
use pod_proxy::http::request::Request;

use crate::ssh::request::refusal;
use pod_relay_core::ssh::once::scope_of_host;
use pod_relay_core::token::{self, Scope};
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

use super::keys::proven;
use super::request::{answer, body};
use super::{Mint, Ssh, TOKEN_LIFE_MS, now_ms};

/// The largest body of a mint, which the contract sends as `{}`.
pub const BODY_MOST: usize = 4096;
/// The path of the mint.
const PATH: &str = pod_relay_core::contract::ssh::path::MINT;

/// Serve a request of the mint's path, of a client at `from`, whose TLS
/// asked for the name `sni`.
pub async fn mint<S>(
    stream: &mut S,
    head: &Request,
    pending: Vec<u8>,
    ssh: &Ssh,
    sni: Option<&str>,
    from: Option<IpAddr>,
) where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let read = body(stream, head, pending, BODY_MOST, PATH).await;
    if head.method != "POST" {
        let reply = refusal(405, &format!("{PATH}: a POST"), &[("Allow", "POST")]);
        return answer(stream, reply).await;
    }
    let sent = match read {
        Ok(sent) => sent,
        Err(reply) => return answer(stream, reply).await,
    };
    answer(stream, minted(ssh, head, &sent, sni, from)).await
}

/// The answer of a mint of the body `sent`: its JSON, or a refusal.
fn minted(ssh: &Ssh, head: &Request, sent: &[u8], sni: Option<&str>, from: Option<IpAddr>) -> Vec<u8> {
    if matches!(ssh.mint, Mint::Nobody) {
        return refusal(503, &format!("{PATH}: this relay mints no token; its owner gives them"), &[]);
    }
    // The key that proved itself counts each session of the token.
    let maker = match proven(ssh, head, sni, PATH, sent) {
        Ok(maker) => maker.map(|key| key.fingerprint()),
        Err(reply) => return reply,
    };
    let client = Ssh::client(from);
    let now = now_ms();
    // A token of one session, which an upgrade spends.
    if once_asked(&head.target) {
        let mut nonce = [0u8; 16];
        if OsEntropy.fill(&mut nonce).is_err() {
            return refusal(503, &format!("{PATH}: this host gives no random bytes"), &[]);
        }
        ssh.event_of(&client, "mint once");
        let (token, expires) = ssh.once.mint(now, nonce);
        // Its nonce is drawn: no other key holds it.
        if let Some(key) = &maker {
            ssh.usage.minted(&token, key, expires);
        }
        return json_answer(&json!({ "token": token, "expires": expires, "scope": "forward", "once": true }));
    }
    // A name of the iroh relay mints its scope, where the owner keys it.
    let asked = head.header("host").or(sni);
    let scope = scope_of_host(asked, !ssh.iroh.is_empty());
    let secrets = match scope {
        Scope::Iroh => &ssh.iroh,
        Scope::Forward => &ssh.forward,
    };
    let Some(secret) = secrets.first() else {
        return refusal(503, &format!("{PATH}: this relay has no secret of the scope {}", scope.name()), &[]);
    };
    if scope == Scope::Iroh {
        return match token::mint(secret, scope, now, TOKEN_LIFE_MS) {
            Ok(token) => {
                ssh.event_of(&client, "mint iroh");
                json_answer(&json!({ "token": token, "expires": now + TOKEN_LIFE_MS, "scope": scope.name() }))
            }
            Err(why) => refusal(503, &format!("{PATH}: {why}"), &[]),
        };
    }
    ssh.event_of(&client, "mint");
    match forward_token(ssh, secret, now, maker.as_deref()) {
        Ok(Some((token, expires))) => json_answer(&json!({ "token": token, "expires": expires, "scope": "forward" })),
        Ok(None) => {
            let why = format!("{PATH}: mints of one millisecond made one token for several keys; ask again");
            refusal(503, &why, &[("Retry-After", "1")])
        }
        Err(why) => refusal(503, &format!("{PATH}: {why}"), &[]),
    }
}

/// A token of the `forward` scope, and its end, kept for `maker`'s count
/// when a key proved itself. Two mints in one millisecond make one token,
/// which counts for one key alone, so another key's is made a millisecond
/// shorter, 64 times at most; `None` past them.
fn forward_token(
    ssh: &Ssh,
    secret: &token::Secret,
    now: u64,
    maker: Option<&str>,
) -> Result<Option<(String, u64)>, String> {
    for shorter in 0..64 {
        let life = TOKEN_LIFE_MS - shorter;
        let token = token::mint(secret, Scope::Forward, now, life).map_err(|why| why.to_string())?;
        let kept = match maker {
            None => true,
            Some(key) => ssh.usage.minted(&token, key, now + life),
        };
        if kept {
            return Ok(Some((token, now + life)));
        }
    }
    Ok(None)
}

/// Whether the target asks for a token of one session: `?once=1` or
/// `?once=true`.
pub fn once_asked(target: &str) -> bool {
    target.split_once('?').is_some_and(|(_, query)| query.split('&').any(|p| p == "once=1" || p == "once=true"))
}

/// A `200` of `doc`, after which the connection closes.
pub fn json_answer(doc: &Value) -> Vec<u8> {
    crate::health::answer(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_is_asked_by_its_pair_of_the_query_alone() {
        assert!(once_asked("/v1/mint?once=1"));
        assert!(once_asked("/v1/mint?x=2&once=true"));
        assert!(!once_asked("/v1/mint"));
        assert!(!once_asked("/v1/mint?once=10"));
        for no in ["/v1/mint?once=0", "/v1/mint?nonce=1", "/v1/mint/once=1"] {
            assert!(!once_asked(no), "{no}");
        }
    }
}
