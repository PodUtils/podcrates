//! `pod_relay_core::contract`: the constants of each relay keep their
//! relations, and `vectors/relay-facts.json` holds the contract that the
//! constants give now. The test `relay_facts_json_equals_the_model` of
//! `pod-services` checks the whole file with the facts of each deployment.

use std::collections::BTreeSet;

use pod_relay_core::contract::{self, Close, facts, iroh, ssh, ts};
use pod_relay_core::middleware::Relay;
use pod_relay_core::token;
use serde_json::Value;

const WRITE: &str = "run cargo test -p pod-services --test relay_facts -- --ignored write_the_generated_files";

fn doc() -> Value {
    let text = include_str!("../vectors/relay-facts.json");
    serde_json::from_str(text).expect("relay-facts.json is JSON")
}

#[test]
fn the_contract_of_each_relay_is_in_relay_facts_json() {
    let doc = doc();
    assert_eq!(doc["schema"], facts::SCHEMA);
    assert_eq!(doc["token"], contract::token_json(), "the token form; {WRITE}");
    for relay in Relay::ALL {
        let name = facts::name(relay);
        assert_eq!(doc["relays"][name]["contract"], facts::contract(relay), "the contract of {name}; {WRITE}");
    }
}

#[test]
fn the_contract_limits_are_the_members_of_relays_json() {
    let named: Vec<&str> = ssh::LIMITS.named().iter().map(|(k, _)| *k).collect();
    assert_eq!(
        named,
        ["connect_timeout_ms", "idle_timeout_ms", "max_session_ms", "max_session_bytes", "max_frame_bytes"]
    );
    assert_eq!(ssh::LIMITS.max_session_ms, 720 * 60 * 1000, "the contract gives 720 min");
    let caps = (ssh::LIMITS.max_session_bytes, ssh::LIMITS.max_reverse_session_bytes);
    assert_eq!(caps, (ssh::NO_BYTE_CAP, ssh::NO_BYTE_CAP), "no byte cap of a session on each road");
    assert_eq!(ssh::NO_BYTE_CAP, (1 << 53) - 1, "the largest whole number that JavaScript holds exactly");
    let json = ssh::LIMITS.json();
    assert_eq!(json[ssh::REVERSE_BYTES], ssh::NO_BYTE_CAP, "{json}");
    assert_eq!(json[ssh::REVERSE_QUEUE], ssh::reverse::BACKPRESSURE_BYTES, "{json}");
    assert_eq!(json.as_object().map(|members| members.len()), Some(named.len() + 2), "{json}");
    assert_eq!(ssh::UNPUBLISHED_SESSION_BYTES, 64 << 20, "what a client counts on at an unknown relay");
}

// A Close payload holds 2 bytes of code and 123 of reason.
const _: () = assert!(ssh::reverse::CLOSE_REASON_MAX_BYTES <= 123);
// The relay pauses the read of the target before a queue reaches its cap.
const _: () = assert!(ssh::flow::RESUME_BYTES < ssh::flow::PAUSE_BYTES);
const _: () = assert!(ssh::flow::PAUSE_BYTES < ssh::flow::BACKLOG_MAX_BYTES);
// The window of an upload leaves room in the queue to the target.
const _: () = assert!(pod_relay_core::ssh::asked::taken::WINDOW < ssh::flow::TARGET_BACKLOG_MAX_BYTES);
const _: () = assert!(ssh::reverse::BACKPRESSURE_BYTES <= ssh::reverse::WORKER_QUEUE_BYTES);

#[test]
fn the_contract_caps_of_the_reverse_road_keep_their_relations() {
    assert_eq!(ssh::reverse::NODE_FRAME_MAX, 65568, "id + payload == cap");
    assert_eq!(ssh::reverse::NODE_PAYLOAD_MAX, ssh::reverse::OPERATOR_PAYLOAD_MAX);
    assert_eq!(ssh::reverse::PAIR_LIFE_MS, token::LIFE_MAX_MS);
    assert_eq!(ts::admit::TTL_MAX_S * 1000, token::LIFE_MAX_MS, "an admission lives as long as a token");
    assert_eq!(iroh::TOKEN.scope, token::Scope::Iroh);
    assert_eq!(ssh::TOKEN.scope, token::Scope::Forward);
    assert!(ssh::TOKEN.forms.iter().any(|f| f.contains(ssh::TOKEN_HEADER)));
}

/// The Worker counts an upload and takes no end frame; a middleware does both.
#[test]
fn the_facts_say_which_host_offers_each_option_of_the_forward_road() {
    let forward = &doc()["relays"]["ssh"]["contract"]["forward"];
    let of = |member: &str| (forward[member]["worker"].as_bool(), forward[member]["middleware"].as_bool());
    assert_eq!((of("taken"), of("end")), ((Some(true), Some(true)), (Some(false), Some(true))), "{forward}; {WRITE}");
}

/// Each close has a code that a peer may send, a reason that fits a Close
/// frame, and no two rows of one list are the same.
#[test]
fn each_close_of_the_contract_is_a_close_that_a_peer_sends() {
    for (name, list) in [("ssh forward", ssh::FORWARD_CLOSES), ("ssh reverse", ssh::REVERSE_CLOSES), ("ts", ts::CLOSES)]
    {
        let mut seen = BTreeSet::new();
        for &Close { code, reason, side } in list {
            assert!((1000..=4999).contains(&code) && ![1004, 1005, 1006, 1015].contains(&code), "{name}: {code}");
            assert!(!reason.is_empty() && reason.len() <= ssh::reverse::CLOSE_REASON_MAX_BYTES, "{name}: {reason}");
            assert!(["client", "node", "operator", "either"].contains(&side), "{name}: {side}");
            assert!(seen.insert((code, reason)), "{name}: {code} {reason} twice");
        }
    }
}

#[test]
fn the_contract_versions_have_the_form_of_a_deployment() {
    for v in [ssh::VERSION, ts::VERSION, iroh::VERSION] {
        let (date, rev) = v.split_at(10);
        assert!(
            date.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() }),
            "{v}"
        );
        assert!(rev.starts_with("-r") && rev[2..].parse::<u32>().is_ok(), "{v}");
    }
}
