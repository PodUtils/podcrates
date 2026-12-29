use pod_portal::Code;

use super::*;

fn url() -> WsUrl {
    WsUrl::parse("wss://portal.example/ws/vm").unwrap()
}

fn refused(status: u16, body: &str) -> Error {
    Error::dial(&url(), &ConnectError::Refused { status, body: body.into(), relay: false })
}

/// The table has each code of `podportal`, in the class that the server gives
/// it, or as "nobody is there" where the server has a class of its own.
#[test]
fn each_code_of_podportal_has_its_exit_code() {
    assert_eq!(CODES.len(), Code::ALL.len());
    for of_server in Code::ALL {
        let (word, class) = code(of_server.name()).unwrap_or_else(|| panic!("{of_server} is not in the table"));
        assert_eq!(word, of_server.name());
        let want = match of_server.class() {
            class @ (Class::Refused | Class::Usage | Class::TempFail) => class,
            _ => Class::Unavailable,
        };
        assert_eq!(class, want, "{of_server}");
        let body = format!(r#"{{"error":"{word}","message":"{}"}}"#, of_server.sentence());
        let e = refused(of_server.status(), &body);
        assert_eq!((e.word(), e.class()), (word, class), "{e}");
        assert!(e.to_string().ends_with(of_server.sentence()), "{e}");
        let closed = Error::closed(Some(1011), word);
        assert_eq!((closed.word(), closed.class()), (word, class), "{closed}");
    }
}

/// Each way ends at the same target, so another one does not help where the
/// server found the target itself not there.
#[test]
fn another_way_helps_unless_the_target_is_not_there() {
    for of_server in Code::ALL {
        let e = refused(of_server.status(), &format!(r#"{{"error":"{}"}}"#, of_server.name()));
        let target = [Code::NoListener, Code::Refused, Code::ForeignListener, Code::BeyondLoopback];
        assert_eq!(e.other_way(), !target.contains(&of_server), "{of_server}");
        assert_eq!(e.sent().known(), Some(false), "no dial has a byte of the caller");
    }
    assert!(Error::config("x").other_way() && Error::lost("x").other_way());
}

/// The body of a full server has more fields, and the client puts the wait of
/// `Retry-After` behind it.
#[test]
fn a_full_server_says_when_to_come_back() {
    let e = refused(429, r#"{"error":"busy","message":"Full.","open":32,"limit":32} (Retry-After: 5 s)"#);
    assert_eq!((e.word(), e.exit_code(), e.wait()), ("busy", 75, Some(Duration::from_secs(5))));
}

#[test]
fn the_answer_of_a_gate_in_front_has_a_class_too() {
    for (status, word, exit) in [
        (302, "sign_in", 77),
        (401, "forbidden", 77),
        (403, "forbidden", 77),
        (404, "http", 69),
        (429, "http", 75),
        (502, "http", 75),
        (503, "http", 75),
    ] {
        let e = refused(status, "<html><title>Sign in</title></html>");
        assert_eq!((e.word(), e.exit_code()), (word, exit), "{status}: {e}");
    }
    assert!(refused(302, "x").of_credentials() && !refused(404, "x").of_credentials());
}

/// A failure of the road is worth a second try. A certificate that is not
/// trusted is a wrong config.
#[test]
fn the_failures_of_a_road_have_the_five_classes() {
    let of = |e: ConnectError| {
        let e = Error::dial(&url(), &e);
        (e.word(), e.exit_code(), e.again())
    };
    let tls = |cut| ConnectError::Tls(pod_ws::TlsFailure { why: "x".into(), cut });
    assert_eq!(of(ConnectError::Timeout { step: "the TLS handshake", after: Duration::ZERO }), ("network", 75, true));
    assert_eq!(of(tls(Some(pod_ws::Cut::Reset))), ("network", 75, true));
    assert_eq!(of(tls(None)), ("tls", 78, false));
    assert_eq!(of(ConnectError::Config("x".into())), ("config", 78, false));
    assert_eq!(of(ConnectError::Upgrade("x".into())), ("http", 69, true));
    let proxy = |status| {
        let (proxy, target, reason) = ("http://p:1".to_string(), "h:443".to_string(), String::new());
        ConnectError::Dial(pod_ws::DialError::ProxyRefused { proxy, target, status, reason })
    };
    assert_eq!(of(proxy(407)), ("proxy_refused", 77, false));
    assert_eq!(of(proxy(502)), ("network", 75, true));
}

/// An error goes through a stream of the standard library and comes out whole.
#[test]
fn an_error_of_a_stream_is_the_error_of_the_crate() {
    let e = Error::lost("x\u{1b}[2J\ny");
    assert_eq!(e.to_string(), "x y");
    let io = std::io::Error::from(e.clone());
    assert_eq!(Error::of(&io), Some(&e));
    assert_eq!(Failure::from(e).class, Class::TempFail);
}
