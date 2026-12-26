//! A pair that its owner or its node renews (T-2049). `POST /v1/renew/<name>`
//! with the stop token or the node token extends the pair to 72 h from then
//! with its three tokens, so that each operator's file keeps working; and the
//! relay role's status names the pair's end beside the contract's fields, so
//! that an operator's host, whose file names the end that it was given,
//! learns the new one. A relay that renews no pair answers the path as one
//! that it does not have (404, or 405), which is no refusal, or with `400`
//! and the list of its reverse paths (PodUtils/podssh#294), which says the
//! same. An older relay role renews with the stop token alone. A node that
//! runs renews its pair by itself (`own`).

use serde::Deserialize;

use super::given::UNKNOWN_EXPIRY;
use super::{OperatorPart, Pair, PairContext, PairError, Presence, checked, refused, with_token};

/// The renewal that a node does while it runs.
pub(crate) mod own;

/// The path of a renewal, before the pair's name.
pub const PATH: &str = "/v1/renew/";

/// What a renewal gave.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Renewed {
    /// The pair's new end, in milliseconds since the epoch.
    Until(i64),
    /// The relay renews no pair: 404 or 405 at the path.
    NotServed,
}

#[derive(Deserialize)]
struct Answer {
    /// The pair's name; an older relay role does not give it.
    #[serde(default)]
    name: Option<String>,
    expires: i64,
}

/// `POST /v1/renew/<name>` with `pair`'s stop token, or with its node token
/// where the pair has no stop token (`Pair::for_node`). A `403` is the
/// contract's refusal of a token: the pair was stopped, or it ended; or an
/// older relay role renews with the stop token alone.
pub async fn renew(ctx: &PairContext<'_>, pair: &Pair) -> Result<Renewed, PairError> {
    let token = if pair.stop_token().is_empty() { pair.node_token() } else { pair.stop_token() };
    let response = with_token(ctx, "POST", &path_of(pair)?, token).await?;
    read(pair, &response)
}

/// The path of the renewal of `pair`.
fn path_of(pair: &Pair) -> Result<String, PairError> {
    Ok(format!("{PATH}{}", checked(&pair.name)?))
}

/// What the relay's answer to a renewal of `pair` says.
fn read(pair: &Pair, response: &pod_proxy::http::Response) -> Result<Renewed, PairError> {
    match response.status {
        200..=299 => {
            let answer: Answer = serde_json::from_slice(&response.body)
                .map_err(|_| PairError::BadAnswer("not the expected answer to renew"))?;
            if answer.name.is_some_and(|name| name != pair.name) {
                return Err(PairError::BadAnswer("the renewal of another pair"));
            }
            // The relay's end is never earlier than it was: an answer that
            // says so renewed nothing.
            if pair.expires_ms != UNKNOWN_EXPIRY && answer.expires < pair.expires_ms {
                return Err(PairError::BadAnswer("an end before the pair's own"));
            }
            Ok(Renewed::Until(answer.expires))
        }
        status if not_served(status, &response.body) => Ok(Renewed::NotServed),
        status => Err(refused(status, response)),
    }
}

/// Whether `status` with `body` says that the relay has no path of a
/// renewal: `404` or `405`, or a `400` that lists the contract's reverse
/// paths (`reverse: use /v1/node/<name>, ... or /v1/stop/<name>`).
pub fn not_served(status: u16, body: &[u8]) -> bool {
    let words = String::from_utf8_lossy(body);
    let words = words.trim_start().to_ascii_lowercase();
    match status {
        404 | 405 => true,
        400 => words.starts_with("reverse:") && words.contains("/v1/stop/"),
        _ => false,
    }
}

impl Pair {
    /// This pair with its end at `expires_ms` and its tokens the same: the
    /// copy that a renewal keeps. Each copy zeroes its tokens when it is
    /// dropped.
    pub fn with_expiry(&self, expires_ms: i64) -> Pair {
        Pair {
            relay: self.relay.clone(),
            name: self.name.clone(),
            node_token: self.node_token.clone(),
            connect_token: self.connect_token.clone(),
            stop_token: self.stop_token.clone(),
            expires_ms,
            once: self.once,
            layered: self.layered,
            placement: self.placement.clone(),
        }
    }
}

/// A pair's status, and its end where the relay names it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Status {
    pub online: bool,
    pub sessions: u64,
    /// The end in milliseconds since the epoch: podssh's relay role gives
    /// it, a relay of the contract does not.
    #[serde(default)]
    pub expires: Option<i64>,
    /// Its owner halted it, and why (podssh T-647): podssh's relay role says so, a
    /// relay of the contract says neither.
    #[serde(default)]
    pub halted: bool,
    #[serde(default)]
    pub halt_reason: Option<String>,
}

impl Status {
    /// The contract's part of it.
    pub fn presence(&self) -> Presence {
        Presence { online: self.online, sessions: self.sessions }
    }
}

/// `GET /v1/status/<name>` with the connect token, as [`super::status`]
/// asks it, with the pair's end where the relay gives it.
pub async fn status(ctx: &PairContext<'_>, part: &OperatorPart) -> Result<Status, PairError> {
    let path = format!("/v1/status/{}", checked(&part.name)?);
    let response = with_token(ctx, "GET", &path, part.connect_token()).await?;
    match response.status {
        200..=299 => {
            serde_json::from_slice(&response.body).map_err(|_| PairError::BadAnswer("not the expected status"))
        }
        status => Err(refused(status, &response).for_once(part.once)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_of_the_contract_has_no_end_and_the_role_s_has_one() {
        let contract: Status = serde_json::from_str(r#"{"online": false, "sessions": 0}"#).unwrap();
        assert_eq!(contract.expires, None);
        assert_eq!(contract.presence(), Presence { online: false, sessions: 0 });
        let role: Status = serde_json::from_str(r#"{"online": true, "sessions": 2, "expires": 5}"#).unwrap();
        assert_eq!((role.online, role.sessions, role.expires), (true, 2, Some(5)));
        assert!(!contract.halted && !role.halted && role.halt_reason.is_none());
        let halted = r#"{"online": true, "sessions": 0, "expires": 5, "halted": true, "halt_reason": "a disk"}"#;
        let halted: Status = serde_json::from_str(halted).unwrap();
        assert_eq!((halted.halted, halted.halt_reason.as_deref()), (true, Some("a disk")), "the role's halt (T-647)");
    }

    /// The default relay's answer to the path of a renewal is no refusal:
    /// it renews no pair (PodUtils/podssh#294). Another 400 is one.
    #[test]
    fn the_default_relay_s_400_with_the_reverse_paths_renews_no_pair() {
        let body = b"reverse: use /v1/node/<name>, /v1/connect/<name>, /v1/status/<name> or /v1/stop/<name>\n";
        assert!(not_served(400, body));
        assert!(not_served(404, b"not found") && not_served(405, b""));
        assert!(!not_served(400, b"reverse: the pair's name is not valid"));
        assert!(!not_served(400, b"bad request"));
        assert!(!not_served(403, body));
    }

    /// The name of the answer is the pair's, or is not given; the end is not
    /// before the pair's own, where the pair knows its own.
    #[test]
    fn an_answer_of_another_pair_or_of_an_earlier_end_renews_nothing() {
        let relay = || crate::relay::Relay { host: "relay.test".into(), port: 443 };
        let given = Pair::for_node(relay(), "p-1", "testonlynodetoken").unwrap();
        let answer = |body: &str| pod_proxy::http::Response {
            status: 200,
            reason: "OK".into(),
            headers: Vec::new(),
            body: body.as_bytes().to_vec(),
            url: String::new(),
        };
        let kept = given.with_expiry(1_000);
        assert!(matches!(read(&given, &answer(r#"{"name":"p-1","expires":5}"#)), Ok(Renewed::Until(5))));
        assert!(matches!(read(&kept, &answer(r#"{"expires":1000}"#)), Ok(Renewed::Until(1_000))), "an older role");
        for bad in [r#"{"name":"p-1","expires":999}"#, r#"{"name":"p-2","expires":2000}"#, r#"{"name":"p-1"}"#] {
            assert!(matches!(read(&kept, &answer(bad)), Err(PairError::BadAnswer(_))), "{bad}");
        }
    }

    #[test]
    fn a_renewed_copy_keeps_each_token_and_takes_the_new_end() {
        let (name, token) = (format!("p-{}", "0".repeat(32)), "a".repeat(64));
        let body = format!(
            r#"{{"name":"{name}","node_token":"{token}","connect_token":"{token}","stop_token":"{token}","expires":3600000}}"#
        );
        let relay = crate::relay::Relay { host: "relay.test".into(), port: 443 };
        let pair = super::super::parse(&relay, body.as_bytes(), 0).unwrap();
        let renewed = pair.with_expiry(7_200_000);
        assert_eq!((renewed.name.as_str(), renewed.expires_ms), (name.as_str(), 7_200_000));
        assert_eq!(renewed.stop_token(), pair.stop_token());
        assert_eq!(renewed.connect_token(), pair.connect_token());
        assert_eq!(renewed.node_token(), pair.node_token());
    }
}
