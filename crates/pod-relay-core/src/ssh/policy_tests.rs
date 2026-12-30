use super::*;

/// A resolver of the tests: `localhost` gives both loopbacks, an IP literal
/// gives itself, and each other name gives nothing.
fn resolved(host: &str, port: u16) -> Option<Vec<SocketAddr>> {
    if let Some(at) = Policy::literal(host, port) {
        return Some(vec![at]);
    }
    (host == "localhost").then(|| vec![at("127.0.0.1", port), at("::1", port)])
}

fn addresses(policy: &Policy, host: &str, port: u16, family: Option<u8>) -> Result<Vec<SocketAddr>, Refused> {
    policy.checked(host, port, family, resolved(host, port))
}

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap()
}

fn at(text: &str, port: u16) -> SocketAddr {
    SocketAddr::new(ip(text), port)
}

fn with(words: &[&str]) -> Policy {
    let ranges = words.iter().map(|w| Range::strict(w).unwrap()).collect();
    Policy { ranges, ..Policy::default() }
}

/// The note of `/relays.json` says what the role dials.
#[test]
fn the_note_says_what_the_role_dials() {
    let program = "podssh relay serve";
    assert_eq!(Policy::default().note(program), "podssh relay serve: public TCP targets, port 25 is blocked");
    let private = Policy { private: true, ..Policy::default() };
    assert!(private.note(program).contains("private addresses too"), "{}", private.note(program));
    let routed = with(&["10.0.0.0/8"]);
    assert!(routed.note(program).contains("1 range(s) of --routes"), "{}", routed.note(program));
    let open = Policy { denied_ports: Vec::new(), ..Policy::default() };
    assert_eq!(open.note("podrelay serve"), "podrelay serve: public TCP targets");
}

#[test]
fn private_and_special_addresses_are_not_public() {
    for text in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.1.1",
        "100.64.0.1",
        "0.0.0.0",
        "255.255.255.255",
        "192.0.2.1",
        "198.18.0.1",
        "224.0.0.1",
        "240.0.0.1",
        "::1",
        "::",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "2001:db8::1",
        "64:ff9b::a00:1",
        "2002:a00:1::1",
        "::ffff:10.0.0.1",
        "ff02::1",
        "2001::1",
        "168.63.129.16",
        "::ffff:168.63.129.16",
        "100.100.100.200",
        "fd00:ec2::254",
    ] {
        assert!(!public(ip(text)), "{text} is not public");
    }
    let public_ones = ["140.82.112.3", "1.1.1.1", "2606:4700::1111", "::ffff:140.82.112.3", "100.128.0.1"];
    for text in public_ones.into_iter().chain(["168.63.129.17"]) {
        assert!(public(ip(text)), "{text} is public");
    }
}

#[test]
fn port_25_and_a_private_literal_are_refused_as_policy() {
    let policy = Policy::default();
    let port25 = addresses(&policy, "140.82.112.3", 25, None).unwrap_err();
    assert!(matches!(&port25, Refused::Policy(w) if w.contains("ALLOW list")), "{port25:?}");
    let inside = addresses(&policy, "10.0.0.1", 22, None).unwrap_err();
    assert_eq!(inside.status(), 403, "{inside:?}");
    assert!(inside.logged().is_some_and(|l| l.contains("10.0.0.1, which is not a public address")), "{inside:?}");
    let allowed = Policy { private: true, ..Policy::default() };
    assert_eq!(addresses(&allowed, "127.0.0.1", 22, None).unwrap().len(), 1);
    let family = addresses(&allowed, "127.0.0.1", 22, Some(6)).unwrap_err();
    assert!(matches!(family, Refused::NotDialed { .. }), "{family:?}");
}

/// A name that does not resolve, one that resolves to a private address,
/// and one of no address of the family asked for get the same words, which
/// name no address; the operator's line keeps it.
#[test]
fn a_private_target_and_a_missing_name_are_both_not_dialed() {
    let policy = Policy::default();
    let private = addresses(&policy, "localhost", 22, None).unwrap_err();
    let missing = addresses(&policy, "no-such-name.invalid", 22, None).unwrap_err();
    let family = addresses(&policy, "140.82.112.3", 22, Some(6)).unwrap_err();
    for (refused, target) in
        [(&private, "localhost:22"), (&missing, "no-such-name.invalid:22"), (&family, "140.82.112.3:22")]
    {
        assert_eq!(refused.status(), 403, "{refused:?}");
        let words = format!("forward: {target} not in the ALLOW list: this relay dials no address of it");
        assert_eq!(refused.answer(), words);
        assert!(!refused.answer().contains("127.0.0.1") && !refused.answer().contains("public"), "{refused:?}");
    }
    assert!(private.logged().is_some_and(|l| l.contains("which is not a public address")), "{private:?}");
    // In the owner's words, not the resolver library's, after the status and
    // the words that the client got.
    let line = missing.logged().unwrap_or_default();
    let answer = "forward: no-such-name.invalid:22 not in the ALLOW list: this relay dials no address of it";
    assert_eq!(line, format!("refused 403 {answer} ({NO_NAME})"));
}

#[test]
fn the_roles_own_fault_stays_a_502_with_its_words() {
    let fault = Refused::Unreachable("cannot reach a.example:22: no route out to IPv6".into());
    let words = "relay: cannot reach a.example:22: no route out to IPv6";
    assert_eq!((fault.status(), fault.answer()), (502, words.into()));
    assert!(fault.logged().is_none());
    let port = Refused::Policy("a.example:25 not in the ALLOW list: port 25 is refused".into());
    let words = "forward: a.example:25 not in the ALLOW list: port 25 is refused";
    assert_eq!((port.status(), port.answer()), (403, words.into()));
    assert_eq!(shown("2001:db8::1", 22), "[2001:db8::1]:22");
}

/// A bad target by its form is a `400` before any resolver, in the words of
/// the default relay.
#[test]
fn a_bad_target_by_its_form_is_refused_before_any_resolver() {
    let policy = Policy::default();
    let private = "private, loopback and link-local addresses are refused";
    for (host, port, words) in [
        ("10.255.255.1", 22, Some(private.to_string())),
        ("127.0.0.1", 22, Some(private.to_string())),
        ("140.82.112.3", 25, Some("port 25 is blocked".to_string())),
        ("db.internal", 22, Some("db.internal is an internal-only name and is refused".to_string())),
        ("localhost", 22, Some("localhost is an internal-only name and is refused".to_string())),
        ("Printer.LAN.", 22, Some("Printer.LAN. is an internal-only name and is refused".to_string())),
        ("home.arpa", 22, Some("home.arpa is an internal-only name and is refused".to_string())),
        ("140.82.112.3", 22, None),
        ("github.com", 22, None),
        ("notinternal", 22, None),
    ] {
        assert_eq!(policy.bad_target(host, port), words, "{host}:{port}");
    }
    // With `--allow-private`, only the port; with ranges, no suffix, and an
    // address in a range is no bad target.
    let allowed = Policy { private: true, ..Policy::default() };
    assert_eq!(allowed.bad_target("127.0.0.1", 22), None);
    assert_eq!(allowed.bad_target("db.internal", 25).as_deref(), Some("port 25 is blocked"));
    let routed = with(&["127.0.0.0/8"]);
    assert_eq!(routed.bad_target("localhost", 22), None);
    assert_eq!(routed.bad_target("127.0.0.5", 22), None);
    assert_eq!(routed.bad_target("10.0.0.1", 22).as_deref(), Some(private));
    assert_eq!(routed.bad_target("127.0.0.1", 25).as_deref(), Some("port 25 is blocked"));
}

/// The ranges of `--routes`: a private target inside one is dialed, each
/// address of a name is checked, and a target outside each gets the refusal
/// of a policy with no range, in its words.
#[test]
fn a_listed_range_admits_one_private_target_and_refuses_the_next() {
    let policy = with(&["10.4.0.9"]);
    assert_eq!(addresses(&policy, "10.4.0.9", 22, None).unwrap(), [at("10.4.0.9", 22)]);
    let next = addresses(&policy, "10.4.0.10", 22, None).unwrap_err();
    let before = addresses(&Policy::default(), "10.4.0.10", 22, None).unwrap_err();
    assert_eq!((next.status(), next.answer()), (before.status(), before.answer()), "the words of before");
    assert!(next.logged().is_some_and(|l| l.contains("nor in a range of --routes")), "{next:?}");
    let policy = with(&["10.4.1.0/24", "fd00::/8"]);
    assert!(addresses(&policy, "10.4.1.200", 22, None).is_ok());
    assert!(addresses(&policy, "fd12::7", 22, None).is_ok());
    assert!(addresses(&policy, "10.4.2.1", 22, None).is_err());
}

#[test]
fn each_address_of_a_name_is_checked_not_any_one() {
    let policy = with(&["10.4.0.0/24"]);
    let ip_of = |policy: &Policy, addresses: &[&str]| {
        let wanted: Vec<SocketAddr> = addresses.iter().map(|a| at(a, 22)).collect();
        policy.unlisted(&wanted)
    };
    assert_eq!(ip_of(&policy, &["10.4.0.9", "10.4.0.10"]), None, "each address in the range");
    assert_eq!(ip_of(&policy, &["10.4.0.9", "10.9.9.9"]), Some(ip("10.9.9.9")), "one outside");
    assert_eq!(ip_of(&policy, &["10.9.9.9", "10.4.0.9"]), Some(ip("10.9.9.9")), "in either order");
    assert_eq!(ip_of(&policy, &["10.4.0.9", "140.82.112.3"]), None, "a public address beside one in the range");
    assert_eq!(ip_of(&Policy::default(), &["10.4.0.9"]), Some(ip("10.4.0.9")), "no range");
}

#[test]
fn a_name_whose_each_address_a_range_holds_is_dialed() {
    let policy = with(&["127.0.0.0/8", "::1"]);
    let found = addresses(&policy, "localhost", 22, None).expect("each address of localhost is in a range");
    assert!(!found.is_empty() && found.iter().all(|a| a.ip().is_loopback()), "{found:?}");
    assert!(addresses(&Policy::default(), "localhost", 22, None).is_err());
}

#[test]
fn port_25_stays_refused_inside_a_range_and_an_empty_list_is_no_list() {
    let policy = with(&["10.0.0.0/8"]);
    let port = addresses(&policy, "10.0.0.1", 25, None).unwrap_err();
    assert!(matches!(&port, Refused::Policy(w) if w.contains("port 25 is refused")), "{port:?}");
    let empty = Policy { ranges: Vec::new(), ..Policy::default() };
    let refused = addresses(&empty, "10.0.0.1", 22, None).unwrap_err();
    assert_eq!(refused, addresses(&Policy::default(), "10.0.0.1", 22, None).unwrap_err());
}
