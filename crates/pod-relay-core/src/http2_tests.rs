use super::*;

/// RFC 8441 sends no key: the upgrade gets the key that the caller gives,
/// the client's fields but those of one hop, and the path with its query.
#[test]
fn the_upgrade_of_a_connect_holds_its_path_its_name_its_token_and_a_key() {
    let sent = [("x-relay-token", "t0ken"), ("sec-websocket-version", "13"), ("te", "trailers")];
    let head = upgrade_head(
        Some("relay.example:443"),
        Some("/connect/github.com/22?dial=lazy"),
        "dGhlIHNhbXBsZSBub25jZQ==",
        sent,
    )
    .unwrap();
    assert!(head.starts_with("GET /connect/github.com/22?dial=lazy HTTP/1.1\r\nHost: relay.example:443\r\n"), "{head}");
    assert!(head.contains("\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n"), "{head}");
    assert!(head.contains("\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n"), "{head}");
    assert!(head.contains("\r\nx-relay-token: t0ken\r\n") && head.contains("\r\nsec-websocket-version: 13\r\n"));
    assert!(!head.contains("te: trailers"), "{head}");
    assert!(head.ends_with("\r\n\r\n"));
    assert_eq!(upgrade_head(None, Some("/"), "k", []), Err((400, "an extended CONNECT names its :authority")));
    assert_eq!(upgrade_head(Some("a"), None, "k", []), Err((400, "an extended CONNECT names its :path")));
}

/// A field whose name or value breaks a line is left out: no request
/// smuggles a second head into the router.
#[test]
fn a_field_that_breaks_a_line_is_left_out() {
    let mut head = String::new();
    fields(&mut head, [("x-a", "1\r\nx-b: 2"), ("x-c", "3"), ("host", "h")], &["host"]);
    assert_eq!(head, "x-c: 3\r\n");
}

/// Each document, the mint and the reverse road's calls are answered
/// whole; the HTTP road and the probes are asked for again over HTTP/1.1,
/// but the one-POST form, which runs on its stream.
#[test]
fn each_stream_asks_for_its_road() {
    for path in ["/health", "/v1/mint", "/llms.txt", "/v1/pair", "/v1/status/p-a", "/nonexistent", "/derp/probe"] {
        assert!(whole(path), "{path}");
        assert_eq!(asked("GET", None, path), Asked::Whole, "{path}");
    }
    assert!(!whole("/v1/http/open/h/22") && !whole("/v1/probe/drip") && !whole("/v1/probe/drip?duration=1"));
    assert_eq!(asked("GET", None, "/v1/probe/drip"), Asked::Http1);
    assert_eq!(asked("POST", None, "/v1/http/open/h/22"), Asked::Http1);
    assert_eq!(asked("POST", None, "/v1/http/one/h/22"), Asked::OnePost);
    assert_eq!(asked("POST", None, "/v1/http/one-layer/h/22"), Asked::OnePost);
    assert_eq!(asked("CONNECT", Some("WebSocket"), "/connect/h/22"), Asked::WebSocket);
    assert_eq!(asked("CONNECT", Some("connect-udp"), "/connect/h/22"), asked("GET", Some("x"), "/"));
    assert!(matches!(asked("CONNECT", Some("connect-udp"), "/"), Asked::Refused(501, _)));
    assert!(matches!(asked("CONNECT", None, "/"), Asked::Refused(405, _)));
}

/// A key of the client's gets its accept; an empty or a long one does not.
#[test]
fn a_connect_with_a_key_gets_its_accept() {
    assert_eq!(client_key(None), None);
    assert_eq!(client_key(Some("  ")), None);
    assert_eq!(client_key(Some(&"k".repeat(65))), None);
    assert_eq!(client_key(Some(" dGhlIHNhbXBsZSBub25jZQ== ")), Some("dGhlIHNhbXBsZSBub25jZQ=="));
}

#[test]
fn the_heads_of_a_whole_request_and_of_the_one_post_form() {
    let head = whole_head("POST", "relay.test", "/v1/mint", [("content-type", "application/json")], 2);
    assert_eq!(
        head,
        "POST /v1/mint HTTP/1.1\r\nHost: relay.test\r\ncontent-type: application/json\r\nContent-Length: 2\r\n\r\n"
    );
    assert_eq!(whole_head("GET", "relay.test", "", [], 0), "GET / HTTP/1.1\r\nHost: relay.test\r\n\r\n");
    let one = one_post_head("relay.test", "/v1/http/one/h/22", [("content-length", "9"), ("x-relay-token", "t")]);
    assert_eq!(
        one,
        "POST /v1/http/one/h/22 HTTP/1.1\r\nHost: relay.test\r\nTransfer-Encoding: chunked\r\nx-relay-token: t\r\n\r\n"
    );
    assert_eq!((chunk_size("1a;x=y\r\n"), chunk_size("0\r\n"), chunk_size("zz\r\n")), (Some(26), Some(0), None));
    assert_eq!(head_end(b"HTTP/1.1 200 OK\r\n\r\nbody"), Some(19));
    assert_eq!(head_end(b"HTTP/1.1 200 OK\r\n"), None);
}

#[test]
fn the_connection_s_window_is_each_stream_s_together() {
    assert_eq!(CONNECTION_WINDOW, STREAM_WINDOW * STREAMS);
    assert_eq!(ALPN, b"h2");
}
