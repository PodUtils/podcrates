//! A leg to a node of the net at a member's relay role (podssh T-434): `POST
//! /v1/leg/<KEY>`, KEY the node's key as the net's document names it, with
//! the client's key proven when the role asks for it (`crate::keyed`): the
//! key of its end-to-end channel, the one that the net names for it. The
//! role answers with the name of the pair that the node's key made there,
//! and a token of one leg of it, which one upgrade of `/v1/connect/<name>`
//! takes. The client needs no pair of the node's: the two ends share the net,
//! and the role lends its sockets to the keys that it mints for.

use serde::Deserialize;
use zeroize::Zeroizing;

use super::{PairContext, PairError, refused};
use crate::cache::valid_token;
use crate::relay::check_node_name;
use pod_identity::{Identity, PublicKey};
use pod_ws::ConnectError;
use serde_json::json;

/// What the role drew: the pair's name, and a token of one leg of it.
pub struct Drawn {
    pub name: String,
    token: Zeroizing<String>,
    /// When the token ends, in milliseconds since the epoch.
    pub expires_ms: u64,
}

impl Drawn {
    /// For one upgrade of `/v1/connect/<name>`. Never printed.
    pub fn token(&self) -> &str {
        &self.token
    }

    /// Why the upgrade with this token failed, for a person, when `error` is
    /// the `403` of a relay; `None` for another error, whose own words say it.
    /// The relay gives one answer for each cause. This host knows only whether
    /// the token is too old; the answer to a new draw names each other cause.
    pub fn refused(&self, error: &ConnectError) -> Option<String> {
        self.refused_at(error, u64::try_from(super::now_ms()).unwrap_or(0))
    }

    fn refused_at(&self, error: &ConnectError, now_ms: u64) -> Option<String> {
        let ConnectError::Refused { status: 403, body, .. } = error else { return None };
        let said: String = pod_core::text::one_line(body).chars().take(200).collect();
        let why = match now_ms.checked_sub(self.expires_ms) {
            Some(late) => format!("it ended {} s ago by the clock of this host; draw a new one", late / 1000),
            None => {
                "it is used already, or the pair of the node ended, or the net removed one of the two machines; draw \
                     a new one, and the answer names the cause"
                    .to_string()
            }
        };
        Some(format!("the relay refused the token of one leg (403: {said}): {why}"))
    }
}

#[derive(Deserialize)]
struct Answer {
    name: String,
    token: String,
    expires: u64,
}

/// The path of a leg to the node of `key`.
pub fn path(key: &PublicKey) -> String {
    format!("/v1/leg/{}", key.hex())
}

/// Ask the role of `ctx` for a leg to the node of `node`, proving
/// `identity`, or this host's client key with none.
pub async fn ask(ctx: &PairContext<'_>, node: &PublicKey, identity: Option<&Identity>) -> Result<Drawn, PairError> {
    let (host, port) = (&ctx.relay.host, ctx.relay.port);
    let path = path(node);
    let response = crate::keyed::post_by(ctx.ctx, identity, host, port, &path, "", &json!({}), ctx.trust, ctx.timeout)
        .await
        .map_err(PairError::Connect)?;
    match response.status {
        200..=299 => parse(&response.body),
        status => Err(refused(status, &response)),
    }
}

/// The role's answer: a name that cannot change the path, and a token of a
/// token's shape. No error quotes the body, which holds the token.
pub(super) fn parse(body: &[u8]) -> Result<Drawn, PairError> {
    let Answer { name, token, expires } =
        serde_json::from_slice(body).map_err(|_| PairError::BadAnswer("not the expected JSON of a leg"))?;
    let token = Zeroizing::new(token);
    check_node_name(&name).map_err(|_| PairError::BadAnswer("the name could change the relay path"))?;
    if !valid_token(&token) {
        return Err(PairError::BadAnswer("the token does not have the shape of a token"));
    }
    Ok(Drawn { name, token, expires_ms: expires })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_leg_reads_its_name_and_token_and_refuses_a_name_that_leaves_the_path() {
        let token = "ab".repeat(32);
        let body = format!(r#"{{"name":"p-a","token":"{token}","expires":5}}"#);
        let drawn = parse(body.as_bytes()).expect("a leg");
        assert_eq!((drawn.name.as_str(), drawn.token(), drawn.expires_ms), ("p-a", token.as_str(), 5));
        let body = format!(r#"{{"name":"../x","token":"{token}","expires":5}}"#);
        assert!(parse(body.as_bytes()).is_err());
        assert!(parse(br#"{"name":"p-a","token":"x","expires":5}"#).is_err(), "a token too short");
        assert!(parse(b"not json").is_err());
    }

    #[test]
    fn a_refused_token_says_what_this_host_knows_of_the_cause() {
        let body = format!(r#"{{"name":"p-a","token":"{}","expires":300000}}"#, "ab".repeat(32));
        let drawn = parse(body.as_bytes()).expect("a leg");
        let refused = |status| ConnectError::Refused { status, body: "reverse: forbidden\n".into(), relay: true };
        let late = drawn.refused_at(&refused(403), 312_500).expect("the words");
        assert!(
            late.starts_with("the relay refused the token of one leg (403: reverse: forbidden): it ended 12 s ago")
        );
        let early = drawn.refused_at(&refused(403), 299_999).expect("the words");
        assert!(early.contains("used already") && early.contains("removed one of the two machines"), "{early}");
        assert!(![late, early].iter().any(|words| words.contains(drawn.token())), "no token in the words");
        assert_eq!(drawn.refused_at(&refused(426), 0), None);
    }

    #[test]
    fn the_path_names_the_node_s_key_in_hex() {
        let key = PublicKey([1; 32]);
        assert_eq!(path(&key), format!("/v1/leg/{}", "01".repeat(32)));
    }
}
