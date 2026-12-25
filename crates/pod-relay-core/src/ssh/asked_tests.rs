use super::*;
use crate::contract::ssh::flow::HALF_CLOSE_IDLE_MS;

#[test]
fn the_target_and_options_of_a_connect_path_are_read() {
    let a = asked("/connect/github.com/22").unwrap();
    assert_eq!((a.host.as_str(), a.port, a.lazy, a.family), ("github.com", 22, false, None));
    let b = asked("/connect/2001:db8::1/22?family=6&dial=lazy&precheck=9999").unwrap();
    assert_eq!((b.host.as_str(), b.family, b.lazy, b.precheck), ("2001:db8::1", Some(6), true, PRECHECK_CAP));
    assert_eq!(asked("/connect/[::1]/443").unwrap().host, "::1");
    assert_eq!(asked("/connect/h/22?precheck=soon").unwrap().precheck, Duration::ZERO);
    // Digits and dots that are no IPv4 address of four parts are a bad target.
    for bad in [
        "/connect/h",
        "/connect//22",
        "/connect/h/0",
        "/connect/h/x",
        "/health",
        "/connect/a/b/22",
        "/connect/127.1/22",
        "/connect/1.2.3.4.5/22",
        "/connect/999.1.1.1/22",
    ] {
        assert!(asked(bad).is_none(), "{bad}");
    }
    assert_eq!(asked("/connect/127.0.0.1/22").unwrap().host, "127.0.0.1");
    // One segment, `[v6]:PORT` or `HOST:PORT`.
    let one = asked("/connect/[2606:4700:4700::1111]:22").unwrap();
    assert_eq!((one.host.as_str(), one.port), ("2606:4700:4700::1111", 22));
    let named = asked("/connect/github.com:22?dial=lazy").unwrap();
    assert_eq!((named.host.as_str(), named.port, named.lazy), ("github.com", 22, true));
    for bad in ["/connect/2606:4700::1111", "/connect/[::1]", "/connect/github.com"] {
        assert!(asked(bad).is_none(), "{bad}");
    }
    // A literal that is no IPv6 address, a zone, `0x`, and a name of other
    // characters are bad targets, as the default relay refuses them.
    for bad in [
        "/connect/[not-an-ip]/22",
        "/connect/[fe80::1%eth0]/22",
        "/connect/1::2::3/22",
        "/connect/[::1/22",
        "/connect/0x7f.0.0.1/22",
        "/connect/0X7F000001/22",
        "/connect/2130706433/22",
        "/connect/0177.0.0.1/22",
        "/connect/a_b.example/22",
        "/connect/-a.example/22",
        "/connect/example.com./22",
        "/connect/0xdead.example/22",
    ] {
        assert!(asked(bad).is_none(), "{bad}");
    }
    for (good, host) in [("/connect/[FE80::1]/22", "fe80::1"), ("/connect/x0.example-1/22", "x0.example-1")] {
        assert_eq!(asked(good).map(|a| a.host).as_deref(), Some(host), "{good}");
    }
    assert_eq!(oversize(), "frame larger than 262144 bytes");
}

#[test]
fn a_half_closed_session_ends_in_the_contracts_words() {
    let idle = Duration::from_millis(HALF_CLOSE_IDLE_MS);
    assert_eq!(half_closed(idle), "client half-closed, target idle for 15s");
}

/// The vectors of `?taken=frame`: the hello of each query, and each count as
/// a relay writes it.
#[test]
fn each_vector_of_the_count_is_what_the_relay_says() {
    let doc: serde_json::Value = serde_json::from_str(include_str!("../../vectors/taken.json")).expect("JSON");
    let vectors = doc["vectors"].as_array().expect("vectors");
    for v in vectors.iter().filter(|v| v["kind"] == "hello") {
        let query = v["query"].as_str().expect("a query");
        let read = asked(&format!("/connect/h.test/22{query}")).expect("a target");
        assert_eq!(read.taken_frame, v["counts"] == true, "{query}");
        let hello = read.hello(v["window"].as_u64().expect("a window"));
        assert_eq!(hello.as_deref(), v["text"].as_str(), "{query}");
    }
    for v in vectors.iter().filter(|v| v["kind"] == "count" && v["written"] == true) {
        assert_eq!(taken::text(v["taken"].as_u64().expect("a count")), v["text"].as_str().expect("a text"));
    }
    assert_eq!((taken::step(taken::WINDOW), taken::step(1)), (taken::WINDOW / 8, taken::LEAST));
}

/// `?end=frame` alone asks for the end frame. A text frame is the end by its
/// `type`, with members that are not known, and nothing else is.
#[test]
fn the_end_frame_is_asked_for_by_its_value_and_read_by_its_type() {
    for (query, wanted) in [("?end=frame", true), ("?dial=lazy&end=frame", true), ("?end=1", false), ("", false)] {
        let read = asked(&format!("/connect/h.test/22{query}")).expect("a target");
        assert_eq!(read.end_frame, wanted, "{query}");
    }
    for good in [end_frame::END, r#"{ "type": "end", "later": 1 }"#] {
        assert!(end_frame::is_end(good.as_bytes()), "{good}");
    }
    for bad in
        ["end", "", "[]", r#"{"type":"END"}"#, end_frame::HELLO, &format!("{}{}", " ".repeat(2000), end_frame::END)]
    {
        assert!(!end_frame::is_end(bad.as_bytes()), "{bad}");
    }
    let hello: serde_json::Value = serde_json::from_str(end_frame::HELLO).expect("JSON");
    assert_eq!((hello["type"].as_str(), hello["end"].as_str()), (Some("hello"), Some("frame")));
}
