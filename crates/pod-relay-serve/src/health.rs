//! The document of `/health`, in the shape that the health judgement of
//! the Workers reads (`pod_relay_core::middleware::judge`): `ok`, `paused`,
//! and `roads` with each road by its name of the contract, `true` when the
//! daemon serves it now. A Worker of a relay takes the middleware only when
//! its road is not false. `versions` gives the contract version of each
//! relay; `connections`, `memory` and `derp_list` tell an operator why.

use pod_derp::server::keys::copy_age;
use pod_relay_core::contract::{iroh, ssh, ts};
use pod_relay_core::middleware::Relay;
use serde_json::{Value, json};

use crate::Roads;
use crate::budget::Budget;

/// The document now: `ok` is false while the process is over its memory
/// ceiling, as each new session is refused then.
pub fn document(roads: &Roads, budget: &Budget) -> Value {
    let over = budget.over_ceiling();
    let derp = roads.derp.as_ref().is_some_and(|d| d.ready());
    // The road of the ssh contract is not in this daemon yet (T-036).
    let on = [(Relay::Ssh, false), (Relay::Ts, derp), (Relay::Iroh, roads.iroh.is_some())];
    let named: serde_json::Map<String, Value> = on.iter().map(|(r, on)| (r.road().to_string(), json!(on))).collect();
    let mut doc = json!({
        "ok": !over,
        "paused": false,
        "roads": named,
        "versions": { "ssh": ssh::VERSION, "ts": ts::VERSION, "iroh": iroh::VERSION },
        "connections": {
            "open": budget.open(),
            "cap": budget.limits().connections,
            "refused": budget.refused(),
        },
        "memory": {
            "resident_bytes": budget.resident(),
            "ceiling_bytes": budget.limits().memory,
            "over": over,
            "refused": budget.over_refused(),
        },
    });
    if let Some(server) = &roads.derp {
        doc["derp_clients"] = json!(server.connected());
    }
    if let Some((feed, file)) = &roads.derp_feed {
        let feed = feed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        doc["derp_list"] = feed.health(copy_age(file, std::time::SystemTime::now()));
    }
    doc
}

/// The answer of `/health`: 200 with the JSON, never cached.
pub fn answer(doc: &Value) -> Vec<u8> {
    let body = doc.to_string();
    let mut out = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nCache-Control: no-store\r\n\
         Access-Control-Allow-Origin: *\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use pod_relay_core::middleware::{Reason, judge};

    use super::*;
    use crate::budget::Limits;

    fn budget(resident: u64) -> Arc<Budget> {
        Budget::with_meter(Limits { connections: 8, memory: Some(100) }, Arc::new(move || Some(resident)))
    }

    #[test]
    fn a_daemon_with_no_road_is_healthy_for_no_relay() {
        let doc = document(&Roads::default(), &budget(1));
        let body = doc.to_string();
        for relay in Relay::ALL {
            assert_eq!(judge(200, body.as_bytes(), relay), Err(Reason::Road(relay.road())), "{body}");
        }
        assert_eq!(doc["versions"]["ts"], ts::VERSION);
        assert_eq!(doc["connections"]["cap"], 8);
    }

    #[test]
    fn over_the_ceiling_the_daemon_is_not_ok() {
        let doc = document(&Roads::default(), &budget(100));
        assert_eq!(doc["ok"], false);
        assert_eq!(doc["memory"]["over"], true);
        assert_eq!(judge(200, doc.to_string().as_bytes(), Relay::Iroh), Err(Reason::NotOk));
    }

    #[test]
    fn the_answer_is_json_with_its_length() {
        let text = String::from_utf8(answer(&json!({"ok": true}))).unwrap();
        assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
        assert!(text.contains("Content-Length: 11\r\n"), "{text}");
        assert!(text.ends_with("\r\n\r\n{\"ok\":true}"), "{text}");
    }
}
