//! The documents of the ssh road that a client reads as JSON: `/relays.json`
//! and `/trace`, in the shapes of `pod_relay_core::ssh::relays`, with the
//! road's state now and the dial of a trace; and the answers of `200` with a
//! body, whose `Date` lets a client check its own clock.

use std::time::{Duration, Instant};

use pod_proxy::http::request::Request;

use crate::ssh::request::{PAGE_READS, refusal};
use pod_relay_core::contract::ssh::{LIMITS, Limits};
use pod_relay_core::ssh::policy::shown;
use pod_relay_core::ssh::relays::{self, Offer, Trace, Traced};
use serde_json::Value;
use tokio::io::AsyncReadExt;

use super::Ssh;
use super::dial::{cannot_reach, plan};
use super::egress;

/// How long `/trace` waits for a target's first bytes.
const BANNER_WAIT: Duration = Duration::from_secs(5);
/// The name of the program in the documents.
pub const PROGRAM: &str = "podrelay";

/// The limits of a session that are in force on `ssh`, which its documents
/// give.
pub fn in_force(ssh: &Ssh) -> Limits {
    let l = &ssh.limits;
    Limits {
        connect_timeout_ms: l.connect.as_millis() as u64,
        idle_timeout_ms: l.idle.as_millis() as u64,
        max_session_ms: l.session.as_millis() as u64,
        max_session_bytes: l.bytes,
        max_reverse_session_bytes: ssh.pairs.session_bytes(),
        reverse_queue_bytes: ssh.pairs.queues.one() as u64,
        ..LIMITS
    }
}

/// `/relays.json` of `ssh` for `head`, with the list of deployments that
/// the road signs as `signed`, where it has one: each client that trusts its
/// key takes the list's deployments. Nothing of a request goes into the
/// list, so the road signs no text that a client chose.
pub fn relays(ssh: &Ssh, head: &Request) -> Value {
    let mut doc = relays::relays(&Offer {
        service: pod_relay::health::SERVICE,
        version: crate::SERVER,
        host: head.header("host"),
        target: &head.target,
        policy: &ssh.policy,
        program: PROGRAM,
        egress: ssh.ipv6.doc(&ssh.egress),
        forward: ssh.resumes.offer(),
        meet: ssh.meet.now(),
        limits: in_force(ssh),
        per_address: ssh.caps().per_address as u64,
        connections: ssh.caps().total as u64,
        http: Some(super::http_road::limits()),
    });
    doc["split"] = Value::Bool(true);
    doc["transports"] = serde_json::json!(["ws", "split"]);
    if let Some(labels) = super::labels::offer(ssh) {
        doc["labels"] = labels;
    }
    if let Some(held) = &ssh.nets {
        doc["nets"] = held.offer();
    }
    if let Some(signer) = &ssh.signed {
        doc["signed"] = signer.current(i64::try_from(super::now_ms() / 1000).unwrap_or(0));
    }
    doc
}

/// `/trace`: public alone; the dial of `?target=HOST:PORT` needs a token of
/// the `forward` scope in its header, never in the URL, and its target
/// passes the policy.
pub async fn trace(ssh: &Ssh, head: &Request) -> Vec<u8> {
    let good = || head.header(pod_relay_core::ssh::target::TOKEN_HEADER).is_some_and(|t| ssh.forward_ok(t));
    let (host, port) = match relays::trace(&head.target, good) {
        Err((status, why)) => return refusal(status, why, &[]),
        Ok(Trace::Plain) => return json(&relays::trace_doc(PROGRAM, crate::SERVER)),
        Ok(Trace::Dial { host, port }) => (host, port),
    };
    if let Some(why) = ssh.policy.blocked_port(port) {
        return refusal(400, &format!("trace: {why}"), &[]);
    }
    let mut doc = relays::trace_doc(PROGRAM, crate::SERVER);
    doc["target"] = match plan(&ssh.policy, &ssh.ipv6, &ssh.egress, &host, port, None).await {
        Err(refused) => {
            if let Some(line) = refused.logged() {
                ssh.event(&line);
            }
            relays::trace_error(&refused.said())
        }
        Ok(plan) => dial(ssh, &host, port, &plan).await,
    };
    json(&doc)
}

/// The trace's dial, as a session's goes: through the host's proxy when one
/// is set, whose leg the answer names as it went.
async fn dial(ssh: &Ssh, host: &str, port: u16, plan: &egress::Plan) -> Value {
    let started = Instant::now();
    let (mut tcp, leg) = match egress::dial(host, plan, &ssh.egress, &ssh.ipv6, ssh.limits.connect).await {
        Ok(reached) => reached,
        Err(missed) => {
            if let Some(line) = missed.line {
                ssh.event(&format!("proxy: {line}"));
            }
            return relays::trace_error(&cannot_reach(&shown(host, port), &missed.said));
        }
    };
    let connect_ms = started.elapsed().as_millis() as u64;
    let mut buf = vec![0u8; 4096];
    let first = match tokio::time::timeout(BANNER_WAIT, tcp.read(&mut buf)).await {
        Ok(Ok(n)) if n > 0 => Some((started.elapsed().as_millis() as u64, n, relays::banner(&buf[..n]))),
        _ => None,
    };
    let kind = leg.proxy.map(|kind| kind.name());
    Traced { host, port, dialed: &leg.dialed, family: leg.family, proxy: kind, connect_ms, first }.json()
}

/// A `200` with a JSON body.
pub fn json(doc: &Value) -> Vec<u8> {
    ok("application/json", doc.to_string().as_bytes())
}

/// A `200` with a body of text.
pub fn text(body: &str) -> Vec<u8> {
    ok("text/plain; charset=utf-8", body.as_bytes())
}

fn ok(kind: &str, body: &[u8]) -> Vec<u8> {
    let now = i64::try_from(super::now_ms() / 1000).unwrap_or(0);
    let date = pod_core::clock::http_date(now);
    let (reads, whom) = PAGE_READS;
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nDate: {date}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         {reads}: {whom}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body);
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pod_core::http1::parse_request;
    use serde_json::json;

    use pod_relay_core::ssh::slots::Caps;

    use super::*;
    use crate::ssh::Ipv6Out;

    fn ssh() -> Ssh {
        Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap()
    }

    fn head(target: &str) -> Request {
        let text = format!("GET {target} HTTP/1.1\r\nHost: relay-a.test:8443\r\n\r\n");
        parse_request(text.as_bytes()).unwrap()
    }

    #[test]
    fn relays_json_names_this_host_the_target_and_the_road_s_state() {
        let doc = relays(&ssh(), &head("/relays.json?host=github.com&port=22"));
        assert_eq!(doc["pool"][0]["host"], "relay-a.test");
        assert_eq!(doc["connect"], "wss://relay-a.test:8443/connect/github.com/22");
        assert_eq!(doc["service"], "tcp-ssh-relay");
        assert_eq!(doc["split"], true);
        assert_eq!(doc["transports"], json!(["ws", "split"]));
        assert!(doc["version"].as_str().is_some_and(|v| v.starts_with("podrelay ")), "{doc}");
        let body = doc.to_string();
        assert!(pod_relay::forward_layer::offer::offered(body.as_bytes()), "the resumable layer is offered: {body}");
        assert_eq!(doc["policy"]["note"], "podrelay: public TCP targets, port 25 is blocked");
        // Whether the host routes IPv6 out, as the road knows it.
        let mut none = ssh();
        none.ipv6 = Ipv6Out::none();
        assert_eq!(relays(&none, &head("/relays.json"))["egress"]["ipv6"], false);
        let mut met = ssh();
        met.meet = crate::ssh::Meet { iroh: true, derp: None };
        assert_eq!(relays(&met, &head("/relays.json"))["meet"]["iroh"], json!("https://relay-a.test:8443/"));
    }

    #[test]
    fn relays_json_publishes_the_limits_in_force() {
        let mut set = ssh();
        set.limits.connect = Duration::from_secs(3);
        set.limits.idle = Duration::from_secs(5);
        set.limits.keepalive = Duration::from_secs(2);
        set.set_caps(Caps { per_address: 256, total: 4096 });
        let doc = relays(&set, &head("/relays.json"));
        let l = &doc["limits"];
        assert_eq!((&l["connect_timeout_ms"], &l["idle_timeout_ms"]), (&json!(3000), &json!(5000)));
        assert!(l.get("keepalive_ms").is_none() && !doc.to_string().contains("keepalive"), "{doc}");
        assert_eq!((&l["max_connections_per_address"], &l["max_connections"]), (&json!(256), &json!(4096)));
        assert_eq!(relays(&ssh(), &head("/relays.json"))["limits"]["max_connections_per_address"], json!(0), "no cap");
    }

    /// The byte cap of each road, by its own member: no cap by default, as
    /// a number that JavaScript reads, and the cap that the road has.
    #[test]
    fn relays_json_publishes_the_byte_cap_of_each_road() {
        let caps = |ssh: &Ssh| {
            let doc = relays(ssh, &head("/relays.json"));
            let member = |name: &str| doc["limits"][name].as_u64().expect("a whole number");
            (member("max_session_bytes"), member("max_reverse_session_bytes"))
        };
        let none = (1_u64 << 53) - 1;
        assert_eq!(caps(&ssh()), (none, none));
        let mut set = ssh();
        set.limits.bytes = u64::MAX;
        assert_eq!(caps(&set), (none, none), "a larger number is the same no cap");
        set.limits.bytes = 64 << 20;
        set.pairs = Arc::new(crate::ssh::reverse::Pairs::in_memory().with_session_bytes(32 << 20));
        assert_eq!(caps(&set), (64 << 20, 32 << 20));
    }

    /// The queue of one operator of the reverse road, as the road holds it.
    #[test]
    fn relays_json_publishes_the_queue_of_the_reverse_road() {
        use crate::ssh::reverse::{Pairs, queues};
        let queue = |ssh: &Ssh| relays(ssh, &head("/relays.json"))["limits"]["reverse_queue_bytes"].clone();
        assert_eq!(queue(&ssh()), json!(8 << 20), "the default of the daemon");
        let mut set = ssh();
        set.pairs = Arc::new(Pairs::in_memory().with_queues(queues::Queues::new(4 << 20, None)));
        assert_eq!(queue(&set), json!(4 << 20));
    }

    #[test]
    fn an_answer_has_its_date_and_its_length() {
        let text = String::from_utf8(json(&json!({"ok": true}))).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\nDate: ") && text.contains(" GMT\r\n"), "{text}");
        assert!(text.contains("Content-Length: 11\r\n") && text.ends_with("\r\n\r\n{\"ok\":true}"), "{text}");
    }

    #[tokio::test]
    async fn trace_takes_no_token_in_the_url_and_dials_with_one_alone() {
        let reply = |b: Vec<u8>| String::from_utf8(b).unwrap();
        let s = ssh();
        assert!(reply(trace(&s, &head("/trace?token=x")).await).starts_with("HTTP/1.1 400"));
        assert!(reply(trace(&s, &head("/trace?target=github.com:22")).await).starts_with("HTTP/1.1 403"));
        assert!(reply(trace(&s, &head("/trace")).await).contains("\"relay\""));
    }
}
