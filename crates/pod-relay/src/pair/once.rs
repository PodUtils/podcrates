//! A pair whose connect token takes one upgrade alone (podssh T-226), which
//! podssh's relay role makes for `POST /v1/pair?once=1` and offers in its
//! `/relays.json`: a token that leaks from a log after its use is worth
//! nothing. The query holds no credential, and the proof of a key (podssh T-448)
//! signs the path alone, as the role checks it.

use serde_json::Value;
use zeroize::Zeroizing;

use super::{LocationHint, Pair, PairContext, PairError, not_made, now_ms, parse_least, place};
use crate::cache::MIN_REMAINING_MS;

/// `POST /v1/pair`, asking with `once` for a connect token of one upgrade:
/// the pair, and whether the relay said that its token is so (`"once":
/// true`). A relay that does not offer it makes a pair of before, which the
/// caller refuses or keeps. A `409` means "pair again", which is done once.
pub async fn create_with(ctx: &PairContext<'_>, once: bool) -> Result<(Pair, bool), PairError> {
    create_by(ctx, once, None, None).await
}

/// [`create_with`], proving `identity` where the relay asks for a key, so
/// that the pair's maker is that key (podssh T-434): a node's pair at a member of
/// its net, which another member finds by the node's key. `near` is a wish
/// for the place of the pair, which never costs the pair: a relay that answers
/// it with `400`, as `podrelay` before T-4561, is asked again with no wish.
pub async fn create_by(
    ctx: &PairContext<'_>,
    once: bool,
    identity: Option<&pod_identity::Identity>,
    near: Option<&LocationHint>,
) -> Result<(Pair, bool), PairError> {
    let asked = Asked { once, identity, near, token: None, more: Value::Null, least_ms: MIN_REMAINING_MS };
    ask(ctx, asked).await.map(|(pair, _)| {
        let once = pair.once;
        (pair, once)
    })
}

/// A request of `/v1/pair`.
pub(super) struct Asked<'a> {
    pub once: bool,
    pub identity: Option<&'a pod_identity::Identity>,
    pub near: Option<&'a LocationHint>,
    /// The owner's token of a labelled pair.
    pub token: Option<&'a str>,
    /// The members of the body beside the wish for a place, or null.
    pub more: Value,
    /// The least time that the pair must have left.
    pub least_ms: i64,
}

/// Ask for a pair: the pair, and the body of the answer.
pub(super) async fn ask(ctx: &PairContext<'_>, asked: Asked<'_>) -> Result<(Pair, Zeroizing<Vec<u8>>), PairError> {
    let Asked { once, identity, mut near, token, more, least_ms } = asked;
    let query = if once { "?once=1" } else { "" };
    let (host, port, path) = (&ctx.relay.host, ctx.relay.port, "/v1/pair");
    let mut again = false;
    loop {
        let mut wish = place::asked(near);
        if let (Some(wish), Some(more)) = (wish.as_object_mut(), more.as_object()) {
            wish.extend(more.clone());
        }
        let (trust, timeout) = (ctx.trust, ctx.timeout);
        let asked = crate::keyed::post_as(ctx.ctx, identity, token, host, port, path, query, &wish, trust, timeout);
        let response = asked.await.map_err(PairError::Connect)?;
        match response.status {
            200..=299 => {
                let body = Zeroizing::new(response.body);
                return parse_least(ctx.relay, &body, now_ms(), least_ms).map(|pair| (pair, body));
            }
            400 if near.is_some() => near = None,
            409 if !again => again = true,
            409 => {
                let detail = ": the relay asked twice to pair again".into();
                return Err(PairError::Failed { status: 409, detail });
            }
            // A `403` here names no pair: none was made.
            status => return Err(not_made(status, &response)),
        }
    }
}

/// Whether an answer of `/v1/pair` says that its connect token takes one
/// upgrade: a guarantee that `--once` asks for, which only `true` gives
/// (`pod_session::answer`).
pub fn said_once(body: &[u8]) -> bool {
    let answer = serde_json::from_slice::<serde_json::Value>(body);
    answer.is_ok_and(|answer| pod_session::answer::says_true(answer.get("once")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_answer_that_says_once_is_one() {
        assert!(said_once(br#"{"name":"p-a","once":true}"#));
        for body in
            [&br#"{"name":"p-a"}"#[..], br#"{"once":false}"#, br#"{"once":"true"}"#, br#"{"once":1}"#, b"not json"]
        {
            assert!(!said_once(body), "{}", String::from_utf8_lossy(body));
        }
    }
}
