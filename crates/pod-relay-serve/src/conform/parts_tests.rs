//! The tests of the parts of a contract: a newer relay passes with a remark,
//! an older one names what it lacks, and a part that a client uses and that is
//! missing or wrong fails.

use pod_relay_core::contract::facts;
use pod_relay_core::docs::{self, Live, Site};
use serde_json::json;

use super::super::doc::closes;
use super::*;

/// The full document of `relay` as this build writes it for its Worker or its
/// middleware.
fn text(relay: Relay, kind: Kind) -> String {
    let all = facts::own();
    let deployment = all.iter().find(|d| d.relay == relay).expect("a deployment");
    let host = match kind {
        Kind::Worker => deployment.origin.as_str(),
        Kind::Middleware => deployment.middlewares[0].host.as_str(),
    };
    docs::files(&Site::new(deployment, kind, Some(host)), &Live::of(kind, relay)).full
}

/// `text` as a relay with the version `version` of its contract writes it.
fn at(relay: Relay, text: &str, version: &str) -> String {
    text.replace(version_of(relay), version)
}

fn holds(relay: Relay, kind: Kind, text: &str) -> Result<(), String> {
    closes(closes_of(relay, kind, text), text).and_then(|()| routes(relay, text))
}

#[test]
fn each_document_of_this_build_passes_each_part() {
    for relay in Relay::ALL {
        for kind in [Kind::Worker, Kind::Middleware] {
            let text = text(relay, kind);
            assert_eq!(version(relay, &text), Verdict::Pass, "{relay:?} {kind:?}");
            assert_eq!(holds(relay, kind, &text), Ok(()), "{relay:?} {kind:?}");
        }
    }
}

#[test]
fn a_newer_contract_passes_with_a_remark_while_its_parts_hold() {
    for newer in ["2026-12-25-r10", "2027-01-02-r1"] {
        for relay in Relay::ALL {
            let text = at(relay, &text(relay, Kind::Worker), newer);
            let Verdict::Noted(words) = version(relay, &text) else { panic!("{:?}", version(relay, &text)) };
            assert!(words.contains(newer) && words.contains("newer than this build"), "{words}");
            assert_eq!(holds(relay, Kind::Worker, &text), Ok(()), "{relay:?}");
        }
        // A part that went is a fault, also in a newer contract.
        let text = at(Relay::Ssh, &text(Relay::Ssh, Kind::Worker), newer);
        let words = holds(Relay::Ssh, Kind::Worker, &text.replace("node replaced", "node moved")).unwrap_err();
        assert!(words.contains("1001 node replaced"), "{words}");
        let words = holds(Relay::Ssh, Kind::Worker, &text.replace("/v1/renew/", "/v2/renew/")).unwrap_err();
        assert!(words.contains("/v1/renew/") && !words.contains("/v1/pair"), "{words}");
    }
}

#[test]
fn an_older_contract_names_the_part_that_it_lacks() {
    let new = text(Relay::Ssh, Kind::Worker);
    // It lacks the renewal and the replacement, and no client needs them.
    let old = at(Relay::Ssh, &new, "2026-12-20-r1").replace("node replaced", "x").replace("/v1/renew/", "/x/");
    let Verdict::Noted(words) = version(Relay::Ssh, &old) else { panic!("{:?}", version(Relay::Ssh, &old)) };
    assert!(words.contains("older than this build") && words.contains("?replace=1"), "{words}");
    assert_eq!(holds(Relay::Ssh, Kind::Worker, &old), Ok(()));
    let Verdict::Fail(words) = version(Relay::Ssh, &at(Relay::Ssh, &new, "2026-10-03-r2")) else { panic!("it passed") };
    assert!(words.contains("needs") && words.contains("/v1/mint") && !words.contains("?replace=1"), "{words}");
    assert!(matches!(version(Relay::Ssh, "no version"), Verdict::Fail(_)));
}

#[test]
fn a_path_is_named_as_a_whole() {
    assert!(names("GET `/relay` or wss://h/relay.", "/relay") && !names("https://h/relays.json", "/relay"));
    assert!(names("https://h/relays.json |", "/relays.json") && !names("/healthz /health.json /health/x", "/health"));
    assert!(names("/v1/node/<name>", "/v1/node/"));
}

#[test]
fn the_fields_and_the_limits_are_read_by_their_meaning() {
    let worker = json!({
        "forward": { "taken": "frame" },
        "pool": [{ "host": "relay.example", "new": 1 }],
        "limits": {
            "udp": "unsupported", "connect_timeout_ms": 10_000, "idle_timeout_ms": 180_000, "max_session_ms": 43_200_000,
            "max_session_bytes": 9_007_199_254_740_991_u64, "max_frame_bytes": 262_144,
            "max_reverse_session_bytes": 9_007_199_254_740_991_u64, "reverse_queue_bytes": 8_388_608,
        },
    });
    assert_eq!(fields(Relay::Ssh, &worker).and_then(|()| limits(&worker)), Ok(()));
    let with = |at: &str, value: Value| {
        let mut doc = worker.clone();
        *doc.pointer_mut(at).expect("a member") = value;
        doc
    };
    // The owner of a relay sets a cap, or publishes nothing of the reverse road.
    assert_eq!(limits(&with("/limits/max_session_bytes", json!(8 << 20))), Ok(()));
    assert_eq!(limits(&with("/limits/reverse_queue_bytes", Value::Null)), Ok(()));
    for (at, value, word) in [
        ("/limits/max_frame_bytes", json!(65_536), "max_frame_bytes"),
        ("/limits/reverse_queue_bytes", json!(65_536), "reverse_queue_bytes"),
        ("/limits/idle_timeout_ms", json!("3 min"), "idle_timeout_ms"),
        ("/limits/max_session_ms", json!(0), "max_session_ms"),
    ] {
        let words = limits(&with(at, value)).unwrap_err();
        assert!(words.contains(word), "{words}");
    }
    assert!(fields(Relay::Ssh, &with("/forward/taken", json!("bytes"))).unwrap_err().contains("forward.taken"));
    assert!(fields(Relay::Ssh, &with("/pool", json!([]))).unwrap_err().contains("pool"));
    let ts_doc = json!({ "service": ts::SERVICE, "version": "2027-01-02-r1", "hosts": [{ "host": "h", "url": "u" }] });
    assert_eq!(fields(Relay::Ts, &ts_doc), Ok(()), "a newer version is no fault of the document");
    assert!(fields(Relay::Iroh, &ts_doc).unwrap_err().contains("service"));
    assert!(document(b"[]").is_err() && document(b"x").is_err());
}
