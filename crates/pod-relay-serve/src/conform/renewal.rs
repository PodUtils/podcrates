//! The case of the renewal of a pair of the reverse road: a new pair, the
//! refusal of its connect token, the renewal by its node token, and the stop
//! of the pair. A relay that makes no pair for this run, or renews none, does
//! not fail: the row is not seen.

use pod_proxy::http::Response;
use pod_relay::pair::renew::not_served;
use pod_relay_core::contract::ssh;
use serde_json::Value;

use super::web::{Web, answered};
use super::{Host, Row, Verdict, row};

/// The parts of a new pair that the case needs. It has no `Debug`: each token
/// is a credential.
pub(super) struct Made {
    pub(super) name: String,
    pub(super) node: String,
    pub(super) connect: String,
    stop: String,
    expires: u64,
}

/// The pair of the answer of `/v1/pair`, with a name that cannot change a
/// path.
fn made(body: &[u8]) -> Option<Made> {
    let doc: Value = serde_json::from_slice(body).ok()?;
    let text = |key: &str| doc[key].as_str().map(str::to_string);
    let name = text("name").filter(|name| pod_core::names::check_node_name(name).is_ok())?;
    let (node, connect, stop) = (text("node_token")?, text("connect_token")?, text("stop_token")?);
    Some(Made { name, node, connect, stop, expires: doc["expires"].as_u64()? })
}

/// The path of the contract `template` for the pair `name`.
fn path(template: &str, name: &str) -> String {
    template.replace("{name}", name)
}

/// A new pair of `host`, or the verdict of a case that needs one.
pub(super) async fn make(web: &Web, host: &Host) -> Result<Made, Verdict> {
    match web.ask(host, "POST", ssh::path::PAIR, &[]).await {
        // The body can hold a token: no word of it is said.
        Ok(answer) if answer.status == 200 => {
            made(&answer.body).ok_or_else(|| Verdict::Fail("the answer of /v1/pair is no pair".into()))
        }
        Ok(answer) => Err(Verdict::NotSeen(format!("the host makes no pair for this run ({})", answer.status))),
        Err(why) => Err(Verdict::Fail(why)),
    }
}

/// The end of `pair`, which is of this run alone; one that stays ends by
/// itself.
pub(super) async fn stop(web: &Web, host: &Host, pair: &Made) {
    let _ = web.ask(host, "POST", &path(ssh::path::STOP, &pair.name), &[(ssh::TOKEN_HEADER, pair.stop.as_str())]).await;
}

/// The row of the renewal of a pair on `host`.
pub async fn renews(web: &Web, host: &Host) -> Row {
    let case = "node token renews a pair";
    let pair = match make(web, host).await {
        Ok(pair) => pair,
        Err(verdict) => return row(host, case, false, verdict),
    };
    let ask = async |token: &str| {
        web.ask(host, "POST", &path(ssh::path::RENEW, &pair.name), &[(ssh::TOKEN_HEADER, token)]).await
    };
    let verdict = match ask(pair.node.as_str()).await {
        Ok(answer) => match judge(&pair, &answer) {
            // Only a relay with the renewal says something of the token.
            Verdict::Pass => match ask(pair.connect.as_str()).await {
                Ok(answer) if matches!(answer.status, 401 | 403) => Verdict::Pass,
                Ok(answer) => Verdict::Fail(format!("the connect token renewed the pair: {}", answer.status)),
                Err(why) => Verdict::Fail(why),
            },
            other => other,
        },
        Err(why) => Verdict::Fail(why),
    };
    stop(web, host, &pair).await;
    row(host, case, false, verdict)
}

/// The verdict of the answer to the node token of `pair`.
fn judge(pair: &Made, answer: &Response) -> Verdict {
    if not_served(answer.status, &answer.body) {
        return Verdict::NotSeen(format!("the relay renews no pair ({})", answer.status));
    }
    match answer.status {
        200 => {}
        403 => return Verdict::NotSeen("the relay does not renew with the node token (403)".into()),
        _ => return Verdict::Fail(answered("POST", ssh::path::RENEW, answer)),
    }
    let doc: Value = serde_json::from_slice(&answer.body).unwrap_or(Value::Null);
    match doc["expires"].as_u64() {
        _ if doc["name"] != pair.name.as_str() => {
            Verdict::Fail("the answer of the renewal does not name the pair".into())
        }
        Some(expires) if expires >= pair.expires => Verdict::Pass,
        Some(_) => Verdict::Fail("the renewal gave an end before the end of the pair".into()),
        None => Verdict::Fail("the answer of the renewal has no end".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, body: &str) -> Response {
        let (reason, url) = (String::new(), String::new());
        Response { status, reason, headers: Vec::new(), body: body.as_bytes().to_vec(), url }
    }

    /// A relay with no renewal, or with one for the stop token alone, is not
    /// seen; one whose renewal is wrong fails.
    #[test]
    fn a_relay_without_the_renewal_does_not_fail() {
        let text = r#"{"name":"p-1","node_token":"n","connect_token":"c","stop_token":"s","expires":50}"#;
        let pair = made(text.as_bytes()).expect("a pair");
        assert!(
            made(br#"{"name":"../x","node_token":"n","connect_token":"c","stop_token":"s","expires":5}"#).is_none()
        );
        let paths = "reverse: use /v1/node/<name>, /v1/connect/<name>, /v1/status/<name> or /v1/stop/<name>";
        for (status, body) in [(404, "not found"), (405, ""), (400, paths), (403, "reverse: forbidden")] {
            let verdict = judge(&pair, &answer(status, body));
            assert!(matches!(verdict, Verdict::NotSeen(_)), "{status}: {verdict:?}");
        }
        assert_eq!(judge(&pair, &answer(200, r#"{"name":"p-1","expires":50}"#)), Verdict::Pass);
        for bad in [r#"{"expires":60}"#, r#"{"name":"p-2","expires":60}"#, r#"{"name":"p-1","expires":49}"#, "{"] {
            assert!(matches!(judge(&pair, &answer(200, bad)), Verdict::Fail(_)), "{bad}");
        }
        assert!(matches!(judge(&pair, &answer(500, "")), Verdict::Fail(_)));
    }
}
