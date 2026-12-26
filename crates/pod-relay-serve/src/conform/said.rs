//! The case of the limits that a relay says in its frames: a new pair, the
//! `hello` to its node, and the `ready` to its operator, against `/relays.json` of
//! the host. A relay that says none is not seen: its clients go by the page.

use pod_relay::reverse::Said;
use pod_relay_core::contract::ssh;
use pod_relay_core::contract::ssh::reverse::{QUEUE_MEMBER, SESSION_MEMBER};
use pod_ws::frame::OPCODE_TEXT;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncWrite};

use super::web::Web;
use super::{Host, Row, Verdict, parts, renewal, roads, row};

/// The row of the limits in the frames of `host`.
pub async fn says(web: &Web, host: &Host) -> Row {
    let verdict = match renewal::make(web, host).await {
        Ok(pair) => {
            let judged = async {
                let page = web.ask(host, "GET", ssh::path::RELAYS, &[]).await?;
                let page = parts::document(&page.body)?;
                let (hello, ready) = frames(web, host, &pair).await?;
                Ok(judge(&page["limits"], &hello, &ready))
            };
            let verdict = judged.await.unwrap_or_else(Verdict::Fail);
            renewal::stop(web, host, &pair).await;
            verdict
        }
        Err(verdict) => verdict,
    };
    row(host, "limits in hello and ready", false, verdict)
}

/// The `hello` to the node of `pair`, and the `ready` to an operator, whose
/// session the node takes.
async fn frames(web: &Web, host: &Host, pair: &renewal::Made) -> Result<(Value, Value), String> {
    let node = roads::socket(web, host, &pair.node, &format!("/v1/node/{}", pair.name)).await?;
    let hello = text(web, &node, "hello").await?;
    let operator = roads::socket(web, host, &pair.connect, &format!("/v1/connect/{}", pair.name)).await?;
    let open = text(web, &node, "open").await?;
    let ready = json!({ "type": "ready", "id": open["id"] }).to_string();
    node.send_text(&ready).await.map_err(|e| format!("the relay did not take the node's ready: {e}"))?;
    let ready = text(web, &operator, "ready").await?;
    let _ = operator.send_close(1000, "").await;
    let _ = node.send_close(1000, "").await;
    Ok((hello, ready))
}

/// The next text of `socket` whose `type` is `kind`.
async fn text<S>(web: &Web, socket: &pod_ws::RelaySession<S>, kind: &str) -> Result<Value, String>
where
    S: AsyncRead + AsyncWrite + Send + Unpin,
{
    let read = async {
        loop {
            let frame = socket.read_frame().await.map_err(|e| format!("the socket ended before {kind}: {e}"))?;
            let message: Value = serde_json::from_slice(&frame.payload).unwrap_or(Value::Null);
            if frame.opcode == OPCODE_TEXT && message["type"] == kind {
                return Ok(message);
            }
        }
    };
    tokio::time::timeout(web.options.limit, read).await.map_err(|_| format!("no {kind} came in time"))?
}

/// The verdict of the limits in `hello` and `ready` beside `limits` of the page.
fn judge(limits: &Value, hello: &Value, ready: &Value) -> Verdict {
    let members = [(QUEUE_MEMBER, ssh::REVERSE_QUEUE), (SESSION_MEMBER, ssh::REVERSE_BYTES)];
    let frames = [("hello", hello), ("ready", ready)];
    if frames.iter().all(|(_, frame)| members.iter().all(|(member, _)| frame.get(member).is_none())) {
        return Verdict::NotSeen("the relay says no limits in its frames: a client goes by /relays.json".into());
    }
    for (kind, frame) in frames {
        let said = Said::in_frame(frame.to_string().as_bytes());
        for ((member, limit), said) in members.into_iter().zip([said.queue_bytes, said.session_bytes]) {
            let Some(value) = frame.get(member) else {
                return Verdict::Fail(format!("{kind} has no {member}, and another frame or member has"));
            };
            if said.is_none() {
                return Verdict::Fail(format!("{kind}: {member} is {value}, no whole number over 0"));
            }
            if said != limits[limit].as_u64() {
                return Verdict::Fail(format!("{kind}: {member} is {value}, and limits.{limit} is {}", limits[limit]));
            }
        }
    }
    Verdict::Pass
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_say_what_the_page_says_or_nothing() {
        let page = json!({ "reverse_queue_bytes": 8, "max_reverse_session_bytes": 9 });
        let none = json!({ "type": "ready" });
        let good = json!({ "queueBytes": 8, "sessionBytes": 9 });
        assert_eq!(judge(&page, &good, &good), Verdict::Pass);
        assert!(matches!(judge(&page, &none, &none), Verdict::NotSeen(_)), "a relay of before");
        for bad in [
            none,
            json!({ "queueBytes": 8 }),
            json!({ "queueBytes": 7, "sessionBytes": 9 }),
            json!({ "queueBytes": "8", "sessionBytes": 9 }),
            json!({ "queueBytes": 8, "sessionBytes": 0 }),
        ] {
            assert!(matches!(judge(&page, &good, &bad), Verdict::Fail(_)), "ready {bad}");
            assert!(matches!(judge(&page, &bad, &good), Verdict::Fail(_)), "hello {bad}");
        }
    }
}
