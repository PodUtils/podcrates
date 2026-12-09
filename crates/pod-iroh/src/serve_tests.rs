//! The parts of the server road that need no client: the version of the
//! protocol, the head that the hook of access reads (ported from podssh's
//! `serve/meet_iroh_tests.rs` at `f88aedc9`), the gate of the `iroh` token
//! and the answer of `/ping`.

use pod_core::http1::parse_request;
use pod_relay_core::token::{self, Refusal, Scope, Secret};

use super::*;

const SECRET: &[u8] = b"test-mint-secret-0123456789abcdef";
const NOW: u64 = 1_767_225_600_000;

fn head(target: &str, extra: &str) -> Request {
    let text = format!(
        "GET {target} HTTP/1.1\r\nHost: relay.test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
    );
    parse_request(text.as_bytes()).unwrap()
}

fn secret() -> Secret {
    Secret::new(SECRET).unwrap()
}

fn minted(scope: Scope) -> String {
    token::mint(&secret(), scope, NOW, 3_600_000).unwrap()
}

fn gate_check(gate: &Gate, head: &Request) -> Result<(), Shut> {
    let query = query_token(&head.target);
    let found = token::plain::from_request(head.header("authorization"), query.as_deref());
    gate.check(found, NOW + 1).map(|_| ())
}

// One table: what the client offers, and the version chosen with the
// relay's URLs (`bound`) and with none (v2 and v1 alone).
#[test]
fn the_newest_version_that_both_offer_is_chosen_and_v3_only_with_urls() {
    use ProtocolVersion::{V1, V2, V3};
    let cases: [(&str, Option<ProtocolVersion>, Option<ProtocolVersion>); 9] = [
        ("Sec-WebSocket-Protocol: iroh-relay-v3, iroh-relay-v2, iroh-relay-v1\r\n", Some(V3), Some(V2)),
        ("Sec-WebSocket-Protocol: iroh-relay-v2, iroh-relay-v1\r\n", Some(V2), Some(V2)),
        ("Sec-WebSocket-Protocol: iroh-relay-v1\r\n", Some(V1), Some(V1)),
        ("Sec-WebSocket-Protocol: iroh-relay-v1\r\nSec-WebSocket-Protocol: iroh-relay-v3\r\n", Some(V3), Some(V1)),
        ("Sec-WebSocket-Protocol: iroh-relay-v3\r\n", Some(V3), None),
        ("", None, None),
        ("Sec-WebSocket-Protocol: derp\r\n", None, None),
        ("Sec-WebSocket-Protocol: iroh-relay-v9\r\n", None, None),
        ("Sec-WebSocket-Protocol: iroh-relay-v4, iroh-relay-v2\r\n", Some(V2), Some(V2)),
    ];
    for (offered, with_urls, bare) in cases {
        assert_eq!(version_of(&head("/relay", offered), true), with_urls, "with URLs: {offered:?}");
        assert_eq!(version_of(&head("/relay", offered), false), bare, "no URL: {offered:?}");
    }
}

#[test]
fn the_hook_reads_the_request_s_path_and_headers() {
    let parts = parts_of(&head("/relay?token=abc", "Authorization: Bearer abc\r\n"));
    assert_eq!(parts.method, http::Method::GET);
    assert_eq!(parts.uri.path(), "/relay");
    assert_eq!(parts.uri.query(), Some("token=abc"));
    assert_eq!(parts.headers.get("authorization").and_then(|v| v.to_str().ok()), Some("Bearer abc"));
}

#[test]
fn the_gate_takes_a_live_iroh_token_as_a_bearer_or_in_the_query() {
    let gate = Gate::tokens(vec![secret()]);
    let live = minted(Scope::Iroh);
    assert_eq!(gate_check(&gate, &head("/relay", &format!("Authorization: Bearer {live}\r\n"))), Ok(()));
    assert_eq!(gate_check(&gate, &head("/relay", &format!("Authorization: bearer  {live}\r\n"))), Ok(()));
    assert_eq!(gate_check(&gate, &head(&format!("/relay?x=1&token={live}"), "")), Ok(()));
    // A client percent-encodes the query; the gate decodes it.
    let encoded = live.replace('.', "%2E");
    assert_eq!(gate_check(&gate, &head(&format!("/relay?token={encoded}"), "")), Ok(()));
}

#[test]
fn the_gate_refuses_no_token_and_each_token_that_is_not_live_for_iroh() {
    let gate = Gate::tokens(vec![secret()]);
    assert_eq!(gate_check(&gate, &head("/relay", "")), Err(Shut::NoToken));
    assert_eq!(gate_check(&gate, &head("/relay?token=", "Authorization: Basic YTpi\r\n")), Err(Shut::NoToken));
    let forward = minted(Scope::Forward);
    let other = head("/relay", &format!("Authorization: Bearer {forward}\r\n"));
    assert_eq!(gate_check(&gate, &other), Err(Shut::Refused(Refusal::OtherScope)));
    let ended = token::mint(&secret(), Scope::Iroh, NOW - 7_200_000, 3_600_000).unwrap();
    let expired = head(&format!("/relay?token={ended}"), "");
    assert_eq!(gate_check(&gate, &expired), Err(Shut::Refused(Refusal::Expired)));
    let foreign = token::mint(&Secret::new(&[7; 32]).unwrap(), Scope::Iroh, NOW, 3_600_000).unwrap();
    let wrong = head(&format!("/relay?token={foreign}"), "");
    assert_eq!(gate_check(&gate, &wrong), Err(Shut::Refused(Refusal::Mac)));
    // An empty list of secrets admits nobody.
    let live = minted(Scope::Iroh);
    let closed = Gate::tokens(Vec::new());
    let asked = head(&format!("/relay?token={live}"), "");
    assert_eq!(gate_check(&closed, &asked), Err(Shut::Refused(Refusal::NoSecret)));
}

#[test]
fn a_gate_for_anyone_asks_no_token() {
    let gate = Gate::anyone();
    assert!(!gate.asks_token());
    assert_eq!(gate_check(&gate, &head("/relay", "")), Ok(()));
}

#[test]
fn a_refusal_of_the_gate_never_holds_the_token() {
    let gate = Gate::tokens(vec![secret()]);
    let forward = minted(Scope::Forward);
    let shut = gate_check(&gate, &head(&format!("/relay?token={forward}"), "")).unwrap_err();
    let said = shut.to_string();
    assert!(!said.contains(&forward) && !said.contains("ephm1."), "{said}");
}

#[test]
fn the_query_token_is_the_first_one_and_a_fragment_is_not_its_part() {
    assert_eq!(query_token("/relay?token=a&token=b").as_deref(), Some("a"));
    assert_eq!(query_token("/relay?token=a#b").as_deref(), Some("a"));
    assert_eq!(query_token("/relay?tokens=a"), None);
    assert_eq!(query_token("/relay"), None);
}

#[test]
fn ping_answers_200_with_no_body() {
    let answer = String::from_utf8(ping()).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200 OK\r\n"), "{answer}");
    assert!(
        answer.contains("Access-Control-Allow-Origin: *\r\n")
            && answer.ends_with("Content-Length: 0\r\nConnection: close\r\n\r\n")
    );
}

/// A planned stop closes a session of the bridge with `1012 relay
/// restarting`, and waits for the client's answer; a session that comes
/// after the stop began gets the close at once.
#[tokio::test]
async fn a_planned_stop_closes_each_session_with_1012_and_waits_for_its_answer() {
    use pod_ws::frame::OPCODE_CLOSE;
    use pod_ws::session::{RelaySession, close_code_and_reason};
    let stop = Stop::default();
    // The frames live as iroh-relay's client holds them: their end would
    // close the session with 1000.
    let client_of = |stop: &Stop| {
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let frames = bridge(Arc::new(server::session(theirs, Vec::new(), None)), stop);
        (RelaySession::new(ours, Vec::new(), None, Duration::from_secs(5)), frames)
    };
    let close = |client: RelaySession<tokio::io::DuplexStream>| async move {
        let frame = tokio::time::timeout(Duration::from_secs(5), client.read_frame()).await.unwrap().unwrap();
        assert_eq!(frame.opcode, OPCODE_CLOSE);
        close_code_and_reason(&frame.payload)
    };
    let (client, _frames) = client_of(&stop);
    assert_eq!(stop.live(), 2, "the reader and the writer of the session");
    let (ended, said) = tokio::join!(stop.run(Duration::from_secs(5)), close(client));
    assert_eq!(said, (Some(1012), "relay restarting".to_string()));
    assert!(ended && stop.live() == 0, "the client's answer ended the session");
    let (late, _late_frames) = client_of(&stop);
    assert_eq!(close(late).await, (Some(1012), "relay restarting".to_string()), "a late session");
}

/// The URLs of v3 are each name of the certificate, with the TLS port where
/// it is not 443; a wildcard holds no URL, and no name offers no v3.
#[test]
fn the_urls_of_v3_are_the_names_on_the_tls_port() {
    let names = |given: &[&str]| given.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    let urls = urls_of(&names(&["mw-1.iroh.example", "*.iroh.example", "mw-1.iroh.example."]), 8443).unwrap();
    let held: Vec<&str> = urls.iter().collect();
    assert_eq!(held.len(), 2, "{held:?}");
    assert!(held.iter().any(|u| u.contains("mw-1.iroh.example:8443")) && !held.iter().any(|u| u.contains('*')));
    let on_443 = urls_of(&names(&["mw-1.iroh.example"]), 443).unwrap();
    assert_eq!(on_443.iter().count(), 1);
    assert!(urls_of(&names(&["*.iroh.example"]), 443).is_none() && urls_of(&[], 8443).is_none());
}
