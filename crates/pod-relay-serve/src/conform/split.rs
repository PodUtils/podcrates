//! The case of the Split-HTTP transport (`/s/ID`) of the forward road, which
//! `/relays.json` offers to a client whose way refuses a WebSocket: the
//! refusal of a malformed id, then a session of some bytes. A relay that
//! offers the transport and does not serve it fails.

use pod_core::entropy::{Entropy, OsEntropy};
use pod_proxy::http::Response;
use pod_relay::forward_layer::offer;
use pod_relay::relay::Relay as At;
use pod_relay_core::contract::ssh;
use pod_relay_core::docs::Kind;
use pod_relay_core::ssh::routes::path;
use pod_ws::client::{ANSWER, ANSWER_HEADER};

use super::web::{Web, answered};
use super::{Host, Row, Verdict, row};

/// An id that no session can have: one has 32 lower-case hex digits.
const NO_ID: &str = "no-session-id";
/// The path of a request as a message gives it.
const SHOWN: &str = "/s/ID";

/// The row of the transport on `host`, with a `token` of its relay. It is
/// required where the host offers the transport.
pub async fn carries(web: &Web, host: &Host, token: Option<&str>) -> Row {
    let case = "split http";
    let offered = match web.ask(host, "GET", ssh::path::RELAYS, &[]).await {
        Ok(answer) => offer::of(&answer.body, &At { host: host.name.clone(), port: host.port }).split,
        Err(why) => return row(host, case, false, Verdict::Fail(why)),
    };
    if !offered {
        return row(host, case, false, Verdict::NotSeen("/relays.json does not offer the transport".into()));
    }
    let refused = match web.ask(host, "POST", &format!("{}{NO_ID}", path::SPLIT_HTTP), &[]).await {
        Ok(answer) => refusal(host.kind, &answer),
        Err(why) => Verdict::Fail(why),
    };
    let verdict = match (refused, token) {
        (Verdict::Fail(why), _) => Verdict::Fail(why),
        (good, None) => noted(good, "no host gave a token, so no session was opened"),
        (good, Some(token)) => match web.options.target.as_deref() {
            Some(target) => session(web, host, token, target).await.map_or_else(Verdict::Fail, |()| good),
            None => taken(web, host, token)
                .await
                .map_or_else(Verdict::Fail, |()| noted(good, "with no target, no session was opened")),
        },
    };
    row(host, case, true, verdict)
}

/// `verdict` with one more remark.
fn noted(verdict: Verdict, more: &str) -> Verdict {
    match verdict {
        Verdict::Noted(words) => Verdict::Noted(format!("{words}; {more}")),
        _ => Verdict::Noted(more.to_string()),
    }
}

/// The verdict of the answer to a malformed id. The road says `400` in its
/// own words: `404` is a host with no such road, and `503` one that has it
/// off. A middleware marks its refusals, so that a client tells them from
/// those of a proxy; a Worker does not, which its row says.
fn refusal(kind: Kind, answer: &Response) -> Verdict {
    let ours = answer.text().to_ascii_lowercase().contains("split");
    if answer.status != 400 {
        let said = answered("POST", SHOWN, answer);
        return Verdict::Fail(format!("/relays.json offers the transport, and a malformed id got no 400: {said}"));
    }
    match (answer.header(ANSWER_HEADER), kind) {
        (Some(ANSWER), _) => Verdict::Pass,
        // The road answered, with a mark that the clients do not read as one.
        (Some(mark), _) if ours => {
            let mark = pod_core::text::one_line(mark);
            Verdict::Noted(format!("the refusal has {ANSWER_HEADER}: {mark}, and a client reads {ANSWER} alone"))
        }
        (None, Kind::Worker) if ours => Verdict::Noted(format!("the refusal has no {ANSWER_HEADER}")),
        (None, _) => {
            Verdict::Fail(format!("{}, with no {ANSWER_HEADER}: a proxy's refusal", answered("POST", SHOWN, answer)))
        }
        (Some(_), _) => Verdict::Fail(format!("{}, not in the words of the road", answered("POST", SHOWN, answer))),
    }
}

/// The path of a new session.
fn new_session() -> Result<String, String> {
    let mut id = [0u8; 16];
    OsEntropy.fill(&mut id).map_err(|e| e.to_string())?;
    Ok(format!("{}{:032x}", path::SPLIT_HTTP, u128::from_be_bytes(id)))
}

/// The road takes `token`: a session that it does not have is `404`. The relay
/// dials nothing.
async fn taken(web: &Web, host: &Host, token: &str) -> Result<(), String> {
    let at = new_session()?;
    let answer = web.ask(host, "DELETE", &at, &[(ssh::TOKEN_HEADER, token)]).await?;
    match answer.status {
        // The end of a session that a relay does not have can be no fault.
        404 | 410 | 200 | 204 => Ok(()),
        _ => Err(answered("DELETE", SHOWN, &answer)),
    }
}

/// A session to `target` with `token`: its first bytes come back, in the
/// answer to the first `POST` or to a `GET` after it. The run ends it.
async fn session(web: &Web, host: &Host, token: &str, target: &str) -> Result<(), String> {
    let at = new_session()?;
    let (name, port) = target.rsplit_once(':').unwrap_or((target, "22"));
    let query = format!("host={}&port={port}", name.replace(':', "%3A"));
    let bytes = first_bytes(web, host, token, &format!("{at}?{query}")).await;
    let _ = web.ask(host, "DELETE", &at, &[(ssh::TOKEN_HEADER, token)]).await;
    bytes
}

async fn first_bytes(web: &Web, host: &Host, token: &str, session: &str) -> Result<(), String> {
    let deadline = tokio::time::Instant::now() + web.options.limit;
    let headers = [(ssh::TOKEN_HEADER, token)];
    // An sshd reads the line of its client at any time.
    let sent = Some(("application/octet-stream", b"SSH-2.0-conform\r\n".to_vec()));
    let mut answer = web.send(host, "POST", &format!("{session}&piggyback=1&wait=1000"), &headers, sent).await?;
    let mut method = "POST";
    while (200..300).contains(&answer.status) {
        if !answer.body.is_empty() {
            return Ok(());
        }
        if tokio::time::Instant::now() >= deadline {
            return Err("the target sent nothing through the session in time".into());
        }
        method = "GET";
        answer = web.ask(host, method, &format!("{session}&wait=1000"), &headers).await?;
    }
    Err(answered(method, SHOWN, &answer))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(status: u16, mark: Option<&str>, body: &str) -> Response {
        let headers = mark.map(|mark| (ANSWER_HEADER.to_ascii_lowercase(), mark.to_string())).into_iter().collect();
        Response { status, reason: String::new(), headers, body: body.as_bytes().to_vec(), url: String::new() }
    }

    #[test]
    fn a_host_that_offers_the_transport_answers_a_malformed_id_itself() {
        let ours = "split: bad session id\n";
        assert_eq!(refusal(Kind::Middleware, &answer(400, Some(ANSWER), ours)), Verdict::Pass);
        assert!(matches!(refusal(Kind::Worker, &answer(400, None, ours)), Verdict::Noted(_)));
        // The relay role of podssh marks its refusals with 1.
        let older = refusal(Kind::Middleware, &answer(400, Some("1"), ours));
        assert!(matches!(&older, Verdict::Noted(why) if why.contains("X-Relay-Answer: 1")), "{older:?}");
        for (kind, status, mark, body) in [
            (Kind::Middleware, 404, Some(ANSWER), "no road of this middleware has this path"),
            (Kind::Middleware, 400, None, ours),
            (Kind::Worker, 400, None, "<html><title>400 Bad Request</title></html>"),
            (Kind::Worker, 503, None, "relay: split-http transport is not enabled on this host"),
        ] {
            let verdict = refusal(kind, &answer(status, mark, body));
            assert!(matches!(&verdict, Verdict::Fail(why) if why.contains(&status.to_string())), "{verdict:?}");
        }
    }
}
