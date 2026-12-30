//! `/relays.json` and `/trace` of the role as pure documents, with
//! podssh's tests of `serve/docs.rs`. The dial of a trace and the answers
//! on a socket are `pod-relay-serve`'s tests.

use serde_json::json;

use super::*;
use crate::contract::ssh::Limits;

fn offer<'a>(policy: &'a Policy, target: &'a str, limits: Limits) -> Offer<'a> {
    Offer {
        service: "tcp-ssh-relay",
        version: "test",
        host: Some("relay-a.test:8443"),
        target,
        policy,
        program: "podrelay",
        egress: json!({ "ipv6": null, "known_by": "test" }),
        forward: crate::ssh::layer::offer(256 << 20, 4 << 20, None, None),
        meet: Meet::default(),
        limits,
        per_address: 0,
        connections: 0,
        http: None,
    }
}

#[test]
fn relays_json_names_this_host_the_target_and_the_limits() {
    let policy = Policy::default();
    let doc = relays(&offer(&policy, "/relays.json?host=github.com&port=22", LIMITS));
    assert_eq!(doc["pool"][0]["host"], "relay-a.test");
    assert_eq!(doc["connect"], "wss://relay-a.test:8443/connect/github.com/22");
    let l = &doc["limits"];
    assert_eq!(
        (&l["connect_timeout_ms"], &l["idle_timeout_ms"], &l["max_session_ms"]),
        (&json!(10000), &json!(180000), &json!(43200000))
    );
    assert_eq!((&l["max_session_bytes"], &l["max_frame_bytes"]), (&json!(9_007_199_254_740_991_u64), &json!(262144)));
    assert_eq!(l["max_reverse_session_bytes"], json!(9_007_199_254_740_991_u64), "no cap on the reverse road");
    assert_eq!(l["reverse_queue_bytes"], json!(1 << 20), "the contract's queue for one receiver");
    assert_eq!(doc["reverse"]["pair_once"], true, "pairs of one upgrade are offered");
    assert_eq!((&doc["reverse"]["leg_tokens"], &doc["reverse"]["rotate"]), (&json!(true), &json!(true)));
    assert_eq!(doc["forward"]["layer"], true, "the resumable layer is offered: {doc}");
    assert_eq!(doc["forward"]["end"], "frame", "the end of the client's side in a frame: {doc}");
    assert_eq!(doc["forward"]["taken"], "frame", "the count of the bytes taken: {doc}");
    assert_eq!(doc["service"], "tcp-ssh-relay");
    assert_eq!(doc["limits"]["probe"]["body_max_bytes"], crate::ssh::probe::BODY_MAX, "{doc}");
    // The default relay's `auth`: a token, its three forms.
    assert_eq!(doc["auth"]["token_forms"][2], "header X-Relay-Token");
    assert_eq!(doc["auth"]["allow"], "any public target");
    assert!(doc["limits"].get("http").is_none(), "no HTTP road, no limits of it: {doc}");
    let wire = crate::ssh::http_road::Wire { batch_max: 256 * 1024, down_max: 1 << 20, wait_max_ms: 25_000 };
    let http = crate::ssh::http_road::limits(&wire);
    let doc = relays(&Offer { http: Some(http.clone()), ..offer(&policy, "/relays.json", LIMITS) });
    assert_eq!(doc["limits"]["http"], http, "the HTTP road's own limits beside the contract's");
}

// The document publishes the limits in force, not the compiled ones, and
// never the keepalive (the contract is pinned).
#[test]
fn relays_json_publishes_the_limits_in_force() {
    let set = Limits {
        connect_timeout_ms: 3000,
        idle_timeout_ms: 5000,
        max_session_ms: 2 * 3600 * 1000,
        max_session_bytes: 8 << 20,
        max_reverse_session_bytes: 16 << 20,
        reverse_queue_bytes: 8 << 20,
        ..LIMITS
    };
    let policy = Policy::default();
    let mut asked = offer(&policy, "/relays.json", set);
    (asked.per_address, asked.connections) = (256, 0);
    let doc = relays(&asked);
    let l = &doc["limits"];
    assert_eq!(
        (&l["connect_timeout_ms"], &l["idle_timeout_ms"], &l["max_session_ms"], &l["max_session_bytes"]),
        (&json!(3000), &json!(5000), &json!(7_200_000), &json!(8 << 20))
    );
    assert_eq!(l["max_reverse_session_bytes"], json!(16 << 20), "the reverse road has its own member");
    assert_eq!(l["reverse_queue_bytes"], json!(8 << 20), "and the queue that it holds");
    assert!(l.get("keepalive_ms").is_none() && !doc.to_string().contains("keepalive"), "{doc}");
    assert_eq!((&l["max_connections_per_address"], &l["max_connections"]), (&json!(256), &json!(0)));
    assert_eq!((&doc["target"], &doc["connect"]), (&serde_json::Value::Null, &serde_json::Value::Null));
}

/// A road with no cap publishes the largest number that a client in
/// JavaScript reads exactly, whatever larger number the road holds.
#[test]
fn no_cap_is_a_number_that_javascript_reads() {
    let policy = Policy::default();
    let none = Limits { max_session_bytes: u64::MAX, max_reverse_session_bytes: u64::MAX, ..LIMITS };
    let doc = relays(&offer(&policy, "/relays.json", none));
    for member in ["max_session_bytes", "max_reverse_session_bytes"] {
        assert_eq!(doc["limits"][member], json!((1_u64 << 53) - 1), "{member}");
    }
}

/// A `Host` that is no authority goes into no document.
#[test]
fn a_host_that_is_no_authority_is_not_written() {
    let policy = Policy::default();
    let mut asked = offer(&policy, "/relays.json", LIMITS);
    asked.host = Some("evil\"host <x>");
    let doc = relays(&asked);
    assert_eq!(doc["pool"][0]["host"], crate::docs::NO_HOST);
}

/// The meeting points: each `null` when off.
#[test]
fn the_meeting_points_are_named_where_they_are_on() {
    let off = Meet::default().doc("mw.test");
    assert_eq!((&off["iroh"], &off["derp"], &off["probe"]), (&json!(null), &json!(null), &json!(null)));
    let on = Meet { iroh: true, derp: true }.doc("mw.test");
    assert_eq!(
        (&on["iroh"], &on["derp"], &on["probe"]),
        (&json!("https://mw.test/"), &json!("mw.test"), &json!("/generate_204"))
    );
}

#[test]
fn trace_takes_no_token_in_the_url_and_dials_with_one_alone() {
    assert_eq!(trace("/trace?token=x", || true), Err((400, "trace: a token belongs in the X-Relay-Token header")));
    assert_eq!(trace("/trace?target=github.com:22", || false), Err((403, "trace: missing or wrong token")));
    assert_eq!(trace("/trace", || false), Ok(Trace::Plain));
    assert_eq!(trace("/trace?target=github.com", || true), Err((400, "trace: the target is HOST:PORT")));
    assert_eq!(trace("/trace?target=[::1]:22", || true), Ok(Trace::Dial { host: "::1".into(), port: 22 }));
    assert!(trace_doc("podrelay", "podrelay 0.0.0").to_string().contains("\"relay\""));
}

/// The leg names the proxy by its kind, and a target that said nothing is
/// silent.
#[test]
fn the_leg_of_a_trace_names_its_road() {
    let first = Some((3, 27, banner(b"SSH-2.0-through-the-proxy\r\nrest")));
    let leg = Traced {
        host: "10.255.255.1",
        port: 22,
        dialed: "10.255.255.1",
        family: Some(4),
        proxy: Some("http"),
        connect_ms: 1,
        first,
    }
    .json();
    assert_eq!((&leg["road"], &leg["proxy"], &leg["address_family"]), (&json!("proxy"), &json!("http"), &json!("4")));
    assert_eq!((&leg["banner"], &leg["verdict"]), (&json!("SSH-2.0-through-the-proxy"), &json!("live")));
    let silent =
        Traced { host: "h.test", port: 22, dialed: "h.test", family: None, proxy: None, connect_ms: 1, first: None }
            .json();
    assert_eq!((&silent["road"], &silent["verdict"]), (&json!("direct"), &json!("silent-or-unreachable")));
    assert_eq!((&silent["dialed_literal"], &silent["address_family"]), (&json!(false), &json!(null)));
}

#[test]
fn the_document_offers_no_link_to_a_blocked_port() {
    let policy = Policy { denied_ports: vec![2525], ..Policy::default() };
    let doc = relays(&offer(&policy, "/relays.json?host=target.invalid&port=2525", LIMITS));
    assert!(doc["connect"].is_null());
    assert!(doc["policy"]["note"].as_str().unwrap().contains("port 2525 is blocked"));
    let allowed = relays(&offer(&policy, "/relays.json?host=target.invalid&port=25", LIMITS));
    assert!(allowed["connect"].is_string());
}
