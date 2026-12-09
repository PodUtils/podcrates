use super::*;

const BASE: &str = "https://box.example.net";

fn put(found: &str, base: &str) -> String {
    rewrite_loopback(found, base).unwrap().into_owned()
}

#[test]
fn a_jupyter_line_keeps_its_path_and_its_token() {
    let line = "    http://127.0.0.1:8888/lab?token=abc123def";
    assert_eq!(from_output(line, BASE).unwrap().as_deref(), Some("https://box.example.net/lab?token=abc123def"));
}

#[test]
fn an_ipv6_loopback_with_a_port() {
    assert_eq!(put("http://[::1]:8888/tree?token=t", BASE), "https://box.example.net/tree?token=t");
    assert_eq!(put("http://[::1]/", BASE), "https://box.example.net/");
}

#[test]
fn localhost_and_the_whole_127_net() {
    for host in ["localhost", "LOCALHOST", "localhost.", "127.0.0.1", "127.9.8.7"] {
        let found = format!("http://{host}:3000/a/b?x=1");
        assert_eq!(put(&found, BASE), "https://box.example.net/a/b?x=1", "{host}");
    }
}

#[test]
fn a_url_that_is_not_loopback_is_not_changed() {
    for url in [
        "http://example.com:8888/lab?token=t",
        "https://10.0.0.1/x",
        "http://localhost.example.com/",
        "http://127.0.0.1.example.com/",
        "http://notlocalhost/",
        "http://[::2]/",
        "http://[::ffff:8.8.8.8]/",
        "http://localhost@evil.example/",
        "http://127.0.0.1@evil.example/",
        "http://127.0.0.1:99999x/",
        "http://127.1/",
    ] {
        assert_eq!(rewrite_loopback(url, BASE).unwrap(), url);
        assert!(matches!(rewrite_loopback(url, BASE).unwrap(), Cow::Borrowed(_)));
    }
}

#[test]
fn a_text_with_no_url_gives_none() {
    assert_eq!(from_output("Server started. Press Ctrl-C.\n", BASE).unwrap(), None);
    assert_eq!(from_output("", BASE).unwrap(), None);
    assert_eq!(from_output("ftp://127.0.0.1/x and www.example.com", BASE).unwrap(), None);
    assert_eq!(from_output("see http://", BASE).unwrap(), None);
}

#[test]
fn a_path_prefix_of_the_base_stays_and_a_trailing_slash_goes() {
    assert_eq!(put("http://127.0.0.1:8080/lab", "https://h.example/box/7"), "https://h.example/box/7/lab");
    assert_eq!(put("http://127.0.0.1:8080/lab", "https://h.example/box/7/"), "https://h.example/box/7/lab");
    assert_eq!(put("http://127.0.0.1:8080/lab", "https://h.example/"), "https://h.example/lab");
    assert_eq!(put("http://127.0.0.1:8080", "https://h.example/box/"), "https://h.example/box");
    assert_eq!(put("http://127.0.0.1:8080/", "https://h.example/box/"), "https://h.example/box/");
}

#[test]
fn the_port_and_the_scheme_come_from_the_base() {
    assert_eq!(put("https://127.0.0.1:8443/x", "http://h.example:9000"), "http://h.example:9000/x");
    assert_eq!(put("http://localhost/x", "HTTPS://H.example:1/p"), "https://H.example:1/p/x");
    assert_eq!(put("http://[::1]:1/x", "https://[2001:db8::1]:8443"), "https://[2001:db8::1]:8443/x");
}

#[test]
fn the_queries_of_both_are_joined_with_an_ampersand() {
    assert_eq!(put("http://127.0.0.1:1/p?token=t", "https://h/b?key=k"), "https://h/b/p?key=k&token=t");
    assert_eq!(put("http://127.0.0.1:1/p", "https://h/b?key=k"), "https://h/b/p?key=k");
    assert_eq!(put("http://127.0.0.1:1/p?token=t", "https://h/b?"), "https://h/b/p?token=t");
    assert_eq!(put("http://127.0.0.1:1/p?", "https://h/b"), "https://h/b/p");
    assert_eq!(put("http://127.0.0.1:1?token=t", "https://h"), "https://h?token=t");
}

#[test]
fn the_fragment_of_the_found_url_stays_and_the_one_of_the_base_goes() {
    assert_eq!(put("http://127.0.0.1:1/p?a=b#frag", "https://h/b#x"), "https://h/b/p?a=b#frag");
    assert_eq!(put("http://127.0.0.1:1/p#frag", "https://h"), "https://h/p#frag");
    assert_eq!(put("http://127.0.0.1:1/p", "https://h#x"), "https://h/p");
}

#[test]
fn the_query_bytes_stay_as_they_are() {
    let q = "token=a%2Fb+c=d&x=%7E";
    assert_eq!(put(&format!("http://127.0.0.1:1/p?{q}"), "https://h"), format!("https://h/p?{q}"));
}

#[test]
fn the_url_ends_by_rfc_3986() {
    let url = |t| first_url(t).unwrap();
    assert_eq!(url("open http://127.0.0.1:1/a?t=1 now"), "http://127.0.0.1:1/a?t=1");
    assert_eq!(url("<http://127.0.0.1:1/a>"), "http://127.0.0.1:1/a");
    assert_eq!(url("\"http://127.0.0.1:1/a\""), "http://127.0.0.1:1/a");
    assert_eq!(url("(http://127.0.0.1:1/a)."), "http://127.0.0.1:1/a");
    assert_eq!(url("http://h/wiki/A_(b)"), "http://h/wiki/A_(b)");
    assert_eq!(url("go to http://127.0.0.1:1/a, then"), "http://127.0.0.1:1/a");
    assert_eq!(url("http://127.0.0.1:1/a\u{1b}[0m"), "http://127.0.0.1:1/a");
    assert_eq!(url("URL=HTTP://Localhost:1/A"), "HTTP://Localhost:1/A");
    assert_eq!(url("http://127.0.0.1:1/caf\u{e9}"), "http://127.0.0.1:1/caf");
}

#[test]
fn the_first_url_wins_and_a_word_before_the_scheme_is_no_url() {
    assert_eq!(first_url("a http://one/ b http://two/"), Some("http://one/"));
    assert_eq!(first_url("xhttp://one/ http://two/"), Some("http://two/"));
    assert_eq!(first_url("one\nhttp://[::1]:8/x?t=1\n"), Some("http://[::1]:8/x?t=1"));
}

#[test]
fn a_bad_base_is_refused_even_for_a_url_that_is_not_loopback() {
    for base in ["", "box.example.net", "ftp://h/", "ws://h/"] {
        assert_eq!(rewrite_loopback("http://example.com/", base), Err(BaseError::Scheme), "{base:?}");
    }
    for base in ["http://", "https:///p", "https://h/a b", "https://h/p?x=\n", "https://@h"] {
        assert_eq!(rewrite_loopback("http://example.com/", base), Err(BaseError::Authority), "{base:?}");
    }
    assert_eq!(from_output("no url", "nope"), Err(BaseError::Scheme));
}

#[test]
fn an_error_line_holds_no_url() {
    let line =
        format!("{}", rewrite_loopback("http://127.0.0.1/p?token=SECRET", "https://h/b c?key=SECRET2").unwrap_err());
    assert!(!line.contains("SECRET") && !line.contains("h/b"), "{line}");
}
