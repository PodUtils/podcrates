use super::*;

/// The target and the token header of a request after the path form, as
/// the role sets them: the header that came wins.
fn read(target: &str, header: Option<&str>) -> Result<Option<(String, Option<String>)>, &'static str> {
    Ok(path_token(target)?.map(|read| (read.target, Some(header.map_or(read.token, str::to_string)))))
}

/// The path form gives the target its rest and the token its header; a
/// header that came wins; a broken encoding is refused; any other target
/// stays.
#[test]
fn the_path_form_of_a_token_is_read_as_the_default_relay_reads_it() {
    let table = [
        ("/t/ephm1.9.forward.ab/connect/github.com/22", None, "/connect/github.com/22", "ephm1.9.forward.ab"),
        ("/t/a%2Eb/connect/h/22?dial=lazy", None, "/connect/h/22?dial=lazy", "a.b"),
        ("/t/tok", None, "/", "tok"),
        ("/t/tok?x=1", None, "/?x=1", "tok"),
        ("/t/tok/connect/h/22", Some("hdr"), "/connect/h/22", "hdr"),
    ];
    for (target, header, want, token) in table {
        let got = read(target, header);
        assert_eq!(got, Ok(Some((want.to_string(), Some(token.to_string())))), "{target}");
    }
    for target in ["/connect/h/22", "/t/", "/tea/x"] {
        assert_eq!(path_token(target), Ok(None), "{target}");
    }
    for bad in ["/t/a%zz/connect/h/22", "/t/a%2/connect/h/22", "/t/%0a/connect/h/22", "/t/%ff/x"] {
        assert_eq!(path_token(bad), Err(MALFORMED), "{bad}");
    }
}

/// The header wins; else a non-empty `token=` of the query.
#[test]
fn the_token_of_a_request_is_its_header_else_its_query() {
    assert_eq!(token_of(Some("h"), "/connect/a/22?token=q").as_deref(), Some("h"));
    assert_eq!(token_of(None, "/connect/a/22?dial=lazy&token=q").as_deref(), Some("q"));
    assert_eq!(token_of(None, "/connect/a/22?token="), None);
    assert_eq!(token_of(None, "/connect/a/22"), None);
    assert_eq!(token_of(None, "/connect/a/22?xtoken=q"), None);
}

/// The target and the one `Host` of a request after the absolute form.
fn routed(target: &str, host: Option<&str>) -> (String, Option<String>) {
    match origin_form(target) {
        Some(origin) => (origin.target, Some(origin.host)),
        None => (target.to_string(), host.map(str::to_string)),
    }
}

#[test]
fn an_absolute_target_is_routed_by_its_path_and_its_authority() {
    let table = [
        ("https://mw.ts.relay.test/derp/latency-check", Some("other"), "/derp/latency-check", Some("mw.ts.relay.test")),
        ("HTTP://relay.test:8080/generate_204?x=1", None, "/generate_204?x=1", Some("relay.test:8080")),
        ("https://relay.test", Some("relay.test"), "/", Some("relay.test")),
        ("https://relay.test?q", None, "/?q", Some("relay.test")),
        ("https://[::1]:443/health", None, "/health", Some("[::1]:443")),
        ("/derp/latency-check", Some("relay.test"), "/derp/latency-check", Some("relay.test")),
        ("https://u@relay.test/x", Some("relay.test"), "https://u@relay.test/x", Some("relay.test")),
        ("https:///x", Some("relay.test"), "https:///x", Some("relay.test")),
        ("*", Some("relay.test"), "*", Some("relay.test")),
    ];
    for (target, host, want, want_host) in table {
        let (got, got_host) = routed(target, host);
        assert_eq!((got.as_str(), got_host.as_deref()), (want, want_host), "{target}");
    }
}
