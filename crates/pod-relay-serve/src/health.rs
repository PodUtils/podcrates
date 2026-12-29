//! The document of `/health`, in the shape that the health judgement of
//! the Workers reads (`pod_relay_core::middleware::judge`): `ok`, `paused`,
//! and `roads` with each road by its name of the contract, `true` when the
//! daemon serves it now. A Worker of a relay takes the middleware only when
//! its road is not false. `versions` gives the contract version of each
//! relay; `reverse.enabled` says whether `/v1/pair` makes a pair, as the
//! relay role says it; `connections`, `memory` and `derp_list` tell an
//! operator why.
//! `derp` and `iroh` count what each road carried and dropped since the
//! start, `null` where the road is off. With the ssh road, `service` and
//! `contract` say so as the relay role says them, which the health check of
//! `pod_relay::health` reads, over TLS and on the cleartext road; `mint`
//! says who may mint (`anyone`, `nobody`, `keys`, `net`, `net,keys`).

use std::sync::atomic::Ordering::Relaxed;

use pod_derp::server::DerpServer;
use pod_derp::server::keys::copy_age;
use pod_iroh::serve::Relay as IrohRelay;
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
    let on = [(Relay::Ssh, roads.ssh.is_some()), (Relay::Ts, derp), (Relay::Iroh, roads.iroh.is_some())];
    let mut named: serde_json::Map<String, Value> =
        on.iter().map(|(r, on)| (r.road().to_string(), json!(on))).collect();
    // The reverse road and the mailbox of the ssh contract, beside its
    // forward road: a node goes to a host that serves them.
    let reverse = roads.ssh.as_ref().is_some_and(|ssh| ssh.reverse_on());
    named.insert("reverse".into(), json!(reverse));
    named.insert("mailbox".into(), json!(roads.ssh.is_some()));
    // The UDP ports beside DERP and iroh, which a monitor reads here.
    named.insert("stun".into(), json!(roads.stun_port.is_some()));
    named.insert("qad".into(), json!(roads.qad_port.is_some()));
    let mut doc = json!({
        "ok": !over,
        "paused": false,
        "roads": named,
        "versions": { "ssh": ssh::VERSION, "ts": ts::VERSION, "iroh": iroh::VERSION },
        // As the relay role says it, which `pod_relay::health` reads.
        "reverse": { "enabled": reverse },
        "connections": {
            "open": budget.open(),
            "cap": budget.limits().connections,
            "per_address": budget.limits().per_address,
            "refused": budget.refused(),
        },
        "memory": {
            "resident_bytes": budget.resident(),
            "ceiling_bytes": budget.limits().memory,
            "over": over,
            "refused": budget.over_refused(),
        },
    });
    if let Some(road) = &roads.ssh {
        doc["service"] = json!(pod_relay::health::SERVICE);
        doc["version"] = json!(crate::SERVER);
        doc["contract"] = json!(ssh::VERSION);
        // Who may mint: `keys` asks a key's signature.
        doc["mint"] = json!(road.mint.word());
        // Counts alone: no name of an owner and no key.
        if let Some(held) = &road.nets {
            doc["nets"] = crate::ssh::nets::health(held, &road.pairs);
        }
    }
    if let Some(server) = &roads.derp {
        doc["derp_clients"] = json!(server.connected());
    }
    doc["derp"] = roads.derp.as_deref().map_or(Value::Null, derp_counts);
    doc["iroh"] = roads.iroh.as_ref().map_or(Value::Null, iroh_counts);
    if let Some((feed, file)) = &roads.derp_feed {
        let feed = feed.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        doc["derp_list"] = feed.health(copy_age(file, std::time::SystemTime::now()));
    }
    doc
}

/// DERP's links, the packets that it forwarded and their bytes, and the
/// packets that it dropped by reason: no peer, a full queue
/// (`pod_derp::server::hub::QUEUE` packets or `QUEUE_BYTES` a client), a
/// failed write.
fn derp_counts(server: &DerpServer) -> Value {
    let c = server.counts();
    json!({
        "links": server.connected(),
        "accepted": c.accepted.load(Relaxed),
        "refused": c.refused.load(Relaxed),
        "forwarded": c.forwarded.load(Relaxed),
        "forwarded_bytes": c.forwarded_bytes.load(Relaxed),
        "dropped": {
            "no_peer": c.dropped_no_peer.load(Relaxed),
            "queue_full": c.dropped_queue_full.load(Relaxed),
            "write": c.dropped_write.load(Relaxed),
        },
    })
}

/// What iroh's relay carried, as iroh-relay's server counts it: datagrams
/// received, sent and dropped (a peer that is gone, or a client's queue
/// that is full), the other frames dropped, the bytes each way, and the
/// clients that came and went.
fn iroh_counts(relay: &IrohRelay) -> Value {
    let m = relay.metrics();
    json!({
        "datagrams_received": m.send_packets_recv.get(),
        "datagrams_sent": m.send_packets_sent.get(),
        "datagrams_dropped": m.send_packets_dropped.get(),
        "other_dropped": m.other_packets_dropped.get(),
        "bytes_received": m.bytes_recv.get(),
        "bytes_sent": m.bytes_sent.get(),
        "accepts": m.accepts.get(),
        "disconnects": m.disconnects.get(),
    })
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
        Budget::with_meter(
            Limits { connections: 8, per_address: 4, memory: Some(100) },
            Arc::new(move || Some(resident)),
        )
    }

    #[test]
    fn a_daemon_with_no_road_is_healthy_for_no_relay() {
        let doc = document(&Roads::default(), &budget(1));
        let body = doc.to_string();
        for relay in Relay::ALL {
            assert_eq!(judge(200, body.as_bytes(), relay), Err(Reason::Road(relay.road())), "{body}");
        }
        assert_eq!(doc["versions"]["ts"], ts::VERSION);
        assert_eq!((&doc["connections"]["cap"], &doc["connections"]["per_address"]), (&json!(8), &json!(4)));
    }

    /// The health check of a client of the ssh relay takes a document that
    /// names its service.
    #[test]
    fn with_the_ssh_road_the_document_names_the_service_of_the_relay() {
        let ssh = crate::ssh::Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
        let roads = Roads { ssh: Some(Arc::new(ssh)), ..Roads::default() };
        let doc = document(&roads, &budget(1));
        assert_eq!((&doc["service"], &doc["contract"]), (&json!("tcp-ssh-relay"), &json!(ssh::VERSION)));
        assert!(doc["version"].as_str().is_some_and(|v| v.starts_with("podrelay ")), "{doc}");
        assert_eq!(doc["mint"], "anyone", "who may mint");
        let mut keyed = crate::ssh::Ssh::new(Vec::new(), Arc::new(pod_core::NoEvents)).unwrap();
        keyed.mint = crate::ssh::Mint::Keys(crate::ssh::keys::List::File("allow".into()));
        let roads = Roads { ssh: Some(Arc::new(keyed)), ..Roads::default() };
        assert_eq!(document(&roads, &budget(1))["mint"], "keys");
        let none = document(&Roads::default(), &budget(1));
        assert_eq!((&none["service"], &none["mint"]), (&Value::Null, &Value::Null), "no ssh road, no service");
    }

    /// The sample of the vectors is what a monitor and the Workers read
    /// (T-4616).
    #[test]
    fn the_document_names_each_road_of_the_sample_of_the_vectors() {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../pod-relay-core/vectors/middlewares.json");
        let vectors: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
        let sample = vectors["judge"].as_array().unwrap().iter().find(|v| v["name"] == "the /health of a middleware");
        let sample: Value = serde_json::from_str(sample.unwrap()["body"].as_str().unwrap()).unwrap();
        let named = sample["roads"].as_object().unwrap();
        assert!(named.contains_key("stun") && named.contains_key("qad"), "{sample}");
        let on = Roads { stun_port: Some(3478), qad_port: Some(7842), ..Roads::default() };
        for (roads, udp) in [(on, true), (Roads::default(), false)] {
            let doc = document(&roads, &budget(1));
            for name in named.keys() {
                assert!(doc["roads"][name].is_boolean(), "{name} is not in {}", doc["roads"]);
            }
            assert_eq!((&doc["roads"]["stun"], &doc["roads"]["qad"]), (&json!(udp), &json!(udp)));
        }
    }

    #[test]
    fn a_road_that_is_off_has_no_counts() {
        let doc = document(&Roads::default(), &budget(1));
        assert_eq!((&doc["derp"], &doc["iroh"]), (&Value::Null, &Value::Null));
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
