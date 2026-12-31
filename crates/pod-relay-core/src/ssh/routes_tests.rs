use super::*;

const ALL: Served = Served { derp: true, iroh: true };

/// The list of public routes, and the reach of each. A route added to
/// `ROUTES` fails here until it is reviewed and listed; a handler with no
/// row is unreachable, which the router's `None` says.
#[test]
fn every_public_route_is_in_the_allow_list() {
    let stated: &[(Method, Id, Reach, &str)] = &[
        (Method::Any, Id::Mint, Reach::Open, "/v1/mint"),
        (Method::Get, Id::Health, Reach::Local, "/health"),
        (Method::Get, Id::Relays, Reach::Local, "/relays.json"),
        (Method::Get, Id::Trace, Reach::Local, "/trace"),
        (Method::Get, Id::Spec, Reach::Local, "/llms-full.txt"),
        (Method::Get, Id::Llms, Reach::Local, "/llms.txt"),
        (Method::Any, Id::Probe, Reach::Local, "/v1/probe/drip"),
        (Method::Any, Id::Delegate, Reach::Token, "/v1/delegate"),
        (Method::Any, Id::HttpRoad, Reach::Token, "/v1/http/open/host/22"),
        (Method::Any, Id::SplitHttp, Reach::Token, "/s/0123456789abcdef0123456789abcdef"),
        (Method::Get, Id::Connect, Reach::Token, "/connect/host/22"),
        (Method::Get, Id::Layer, Reach::Token, "/v1/layer/host/22"),
        (Method::Any, Id::Mailbox, Reach::Token, "/v1/mailbox"),
        (Method::Any, Id::Leg, Reach::Token, "/v1/leg/p-1/0"),
        (Method::Any, Id::Net, Reach::Token, "/v1/net/owner/get"),
        (Method::Any, Id::Labels, Reach::Token, "/v1/labels"),
        (Method::Any, Id::Reverse, Reach::Token, "/v1/pair"),
        (Method::Any, Id::Derp, Reach::Token, "/derp"),
        (Method::Any, Id::Meet, Reach::Token, "/ping"),
    ];
    assert_eq!(ROUTES.len(), stated.len(), "a route was added or removed without a row here");
    for (route, (method, id, reach, example)) in ROUTES.iter().zip(stated) {
        assert_eq!((route.method, route.id, route.reach, route.example), (*method, *id, *reach, *example));
        // The row's own example reaches this row when each road is on. A
        // road that is off (DERP, iroh) has an example that no row matches.
        let found = classify(route.method.as_str(), route.example, ALL).map(|r| r.id);
        assert_eq!(found, Some(route.id), "{example}");
        match classify(route.method.as_str(), route.example, Served::default()).map(|r| r.id) {
            Some(id) => assert_eq!(id, route.id, "{example}"),
            None => assert!(matches!(route.id, Id::Derp | Id::Meet), "the example of {example} is not this row's"),
        }
    }
    // A path that is no route is none, and a method that a route does not
    // take is none too.
    for other in ["/", "/healthz", "/v1/", "/v1/delegate/x", "/relay"] {
        assert_eq!(classify("GET", other, Served::default()).map(|r| r.id), None, "{other}");
    }
    assert!(classify("POST", "/health", ALL).is_none(), "a document is a GET");
    assert_eq!(classify("GET", "/v1/mint", ALL).map(|r| r.id), Some(Id::Mint), "the mint is any method here");
    assert_eq!(classify("POST", "/v1/mint", ALL).map(|r| r.id), Some(Id::Mint));
}

/// Under a cover, the documents and the probes are not public, while the
/// mint and the token's roads are.
#[test]
fn a_cover_moves_the_documents_and_keeps_the_mint() {
    for (id, moved) in [
        (Id::Health, true),
        (Id::Relays, true),
        (Id::Trace, true),
        (Id::Spec, true),
        (Id::Llms, true),
        (Id::Probe, true),
        (Id::Mint, false),
        (Id::Connect, false),
        (Id::Delegate, false),
        (Id::Reverse, false),
    ] {
        let route = ROUTES.iter().find(|r| r.id == id).expect("a route");
        assert_eq!(route.reach == Reach::Local, moved, "{id:?}");
    }
}

/// DERP and iroh answer only where the owner turned them on; the
/// captive-portal probe answers for either.
#[test]
fn the_roads_that_an_owner_turns_on_answer_only_when_on() {
    let derp = Served { derp: true, iroh: false };
    let iroh = Served { derp: false, iroh: true };
    for path in ["/derp", "/derp/probe", "/derp/latency-check"] {
        assert!(derp_serves(path, derp) && !derp_serves(path, iroh), "{path}");
    }
    assert!(!derp_serves("/derp/", derp));
    assert!(meet_serves("/relay", iroh) && meet_serves("/ping", iroh));
    assert!(!meet_serves("/relay", derp) && !meet_serves("/ping", derp));
    assert!(meet_serves("/generate_204", derp) && meet_serves("/generate_204", iroh));
    assert!(!meet_serves("/generate_204", Served::default()));
    assert!(serves("/generate_204", derp) && !serves("/generate_204", Served::default()));
    for path in ["/health", "/v1/mint", "/llms.txt", "/connect/h/22", "/v1/anything"] {
        assert!(serves(path, Served::default()), "{path}");
    }
    assert!(!serves("/", ALL) && !serves("/derp", Served::default()));
}

/// Each path of the reverse road that the contract gives has a route.
#[test]
fn the_reverse_paths_of_the_contract_are_served() {
    use crate::contract::ssh::path::{NODE, OPERATOR, PAIR, RENEW, STATUS, STOP};
    for template in [NODE, OPERATOR, PAIR, RENEW, STATUS, STOP] {
        assert!(reverse_serves(&template.replace("{name}", "p-1")), "{template}");
    }
}

/// Each prefix of the reverse road, and the paths of each other road.
#[test]
fn each_road_knows_its_paths() {
    for path in ["/v1/pair", "/v1/node/a", "/v1/connect/a", "/v1/status/a", "/v1/stop/a", "/v1/renew/a"] {
        assert!(reverse_serves(path), "{path}");
    }
    for path in ["/v1/rotate/a", "/v1/halt/a", "/v1/resume/a"] {
        assert!(reverse_serves(path), "{path}");
    }
    assert!(!reverse_serves("/v1/pairs") && !reverse_serves("/v1/mint"));
    assert!(http_road_serves("/v1/http/s/k?x=1") && !http_road_serves("/v1/httpx"));
    assert!(probe_serves("/v1/probe/anything") && !probe_serves("/v1/probe/"));
    assert!(mailbox_serves("/v1/mailbox") && !mailbox_serves("/v1/mailbox/x"));
    assert!(net_serves("/v1/net/a/put") && !net_serves("/v1/nets"));
    for path in ["/v1/owner", "/v1/labels", "/v1/labels/a", "/v1/labels/a/revoke"] {
        assert!(labels_serves(path) && !reverse_serves(path), "{path}");
    }
    assert!(!labels_serves("/v1/labelsx") && !labels_serves("/v1/owner/x"));
    assert!(leg_serves("/v1/leg/p/0") && layer_serves("/v1/layer/h/22"));
    assert!(derp_probe("/derp/probe") && !derp_probe("/derp"));
}

#[test]
fn a_probe_of_http_1_1_keeps_its_connection_and_a_close_a_body_or_http_1_0_ends_it() {
    for path in ["/derp/probe", "/derp/latency-check", "/generate_204", "/ping"] {
        for method in ["GET", "HEAD"] {
            assert!(keeps_probe(path, method, 1, None, false), "{method} {path}");
            assert!(keeps_probe(path, method, 1, Some("keep-alive"), false), "{method} {path}");
        }
        assert!(!keeps_probe(path, "GET", 1, Some("keep-alive, Close"), false), "{path}: a close asked");
        assert!(!keeps_probe(path, "GET", 0, None, false), "{path}: HTTP/1.0");
        assert!(!keeps_probe(path, "GET", 1, None, true), "{path}: a body");
        assert!(!keeps_probe(path, "POST", 1, None, false), "{path}: a POST");
    }
    for path in ["/derp", "/relay", "/health", "/v1/probe/drip", "/generate_204/x"] {
        assert!(!keeps_probe(path, "GET", 1, None, false), "{path} is no probe");
    }
}

#[test]
fn the_answer_of_a_kept_probe_has_no_close_and_keeps_each_other_byte() {
    let answer = b"HTTP/1.1 204 No Content\r\nX-A: Connection: close\r\nConnection: close\r\n\r\nConnection: close\r\n";
    let kept = kept_answer(answer);
    let want = b"HTTP/1.1 204 No Content\r\nX-A: Connection: close\r\n\r\nConnection: close\r\n";
    assert_eq!(String::from_utf8_lossy(&kept), String::from_utf8_lossy(want));
    let open = b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n";
    assert_eq!(kept_answer(open), open.to_vec());
}
