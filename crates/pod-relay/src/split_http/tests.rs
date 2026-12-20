use super::*;

#[test]
fn parses_split_transport_schemes_and_queries() {
    let (r, split) = parse_relay_with_transport("https://w.example.dev?transport=split").unwrap();
    assert_eq!((r, split), (Relay { host: "w.example.dev".into(), port: 443 }, true));
    let (r, split) = parse_relay_with_transport("split+https://w.example.dev:8443/").unwrap();
    assert_eq!((r, split), (Relay { host: "w.example.dev".into(), port: 8443 }, true));
    let (r, split) = parse_relay_with_transport("https://w.example.dev").unwrap();
    assert_eq!((r.clone(), split), (Relay { host: "w.example.dev".into(), port: 443 }, false));
    assert_eq!(r.prefer_split(), "https://w.example.dev?transport=split");
    let (r, split) = parse_relay_with_transport("https://w.example.dev/?transport=ws").unwrap();
    assert_eq!((r, split), (Relay { host: "w.example.dev".into(), port: 443 }, false));
    assert!(parse_relay_with_transport("https://w.example.dev?transport=other").is_err());
    assert!(parse_relay_with_transport("https://w.example.dev?transport=split&extra=1").is_err());
}

#[test]
fn detects_ws_stripped_statuses() {
    let err = |status, body: &str, relay| OpenError::Connect {
        error: ConnectError::Refused { status, body: body.into(), relay },
        origin: Origin::Environment,
    };
    assert!(is_ws_stripped(&err(426, "Expected Upgrade: websocket", false)));
    assert!(is_ws_stripped(&err(426, "Expected Upgrade: websocket", true)));
    assert!(is_ws_stripped(&err(200, "OK", false)));
    assert!(is_ws_stripped(&err(403, "WebSockets blocked by proxy", false)));
    assert!(!is_ws_stripped(&err(403, "forward: missing or wrong token", false)));
    assert!(!is_ws_stripped(&err(403, "blocked", true)));
}

#[test]
fn split_order_places_advertised_split_hosts_first() {
    let dir = std::env::temp_dir().join(format!("pod-relay-split-order-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let cache = crate::cache::Cache::in_dirs(vec![dir.clone()]);
    let mw = Relay { host: "mw-lax-1.ssh.relay.ajam.dev".into(), port: 443 };
    let regional = Relay { host: "tcp-us-east-1.ssh.relay.ajam.dev".into(), port: 443 };
    let control = Relay { host: crate::relay::default_relay_host().into(), port: 443 };
    let custom = Relay { host: "split.example.org".into(), port: 443 };

    crate::forward_layer::kept::keep_now(
        &cache,
        &control,
        &crate::forward_layer::offer::of(br#"{"split":true,"transports":["ws","split"]}"#, &control),
    );
    crate::forward_layer::kept::keep_now(
        &cache,
        &custom,
        &crate::forward_layer::offer::of(br#"{"transports":["split"]}"#, &custom),
    );
    crate::forward_layer::kept::keep_now(
        &cache,
        &regional,
        &crate::forward_layer::offer::of(br#"{"transports":["ws"]}"#, &regional),
    );

    let ordered = split_order(&cache, &[mw.clone(), regional.clone(), control.clone(), custom.clone()]);
    assert_eq!(ordered, vec![control, custom, mw, regional]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn cap_hit_detection_matches_session_byte_cap_only() {
    assert!(pump::is_cap_hit(413, "Payload Too Large", "split: session byte cap"));
    assert!(pump::is_cap_hit(410, "Gone", "session byte cap reached"));
    assert!(!pump::is_cap_hit(413, "Payload Too Large", "split: body too large"));
    assert!(!pump::is_cap_hit(404, "Not Found", "session byte cap"));
    assert!(!pump::is_cap_hit(200, "OK", "session byte cap"));
}
