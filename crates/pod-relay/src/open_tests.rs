//! The tests of the opener, apart from `open.rs` for its length: which
//! errors end the failover and which move to the next host, a failure after
//! the connection, the backoff, and the lines of a failure over several hosts.

use super::*;

fn refused(status: u16, body: &str) -> OpenError {
    OpenError::Connect {
        error: ConnectError::Refused { status, body: body.into(), relay: false },
        origin: Origin::Minted,
    }
}

#[test]
fn errors_every_host_would_repeat_stop_the_failover() {
    assert!(!OpenError::Offline.another_host_may_help());
    assert!(!OpenError::Token(TokenError::BadEnvironment).another_host_may_help());
    assert!(!refused(403, "forward: github.com:25 not in the ALLOW list").another_host_may_help());
    assert!(!refused(400, "blocked address range").another_host_may_help());
    assert!(!refused(502, "relay: cannot reach x:22 — no AAAA address for x").another_host_may_help());
    assert!(!refused(502, "relay: nope.invalid does not resolve").another_host_may_help());
}

/// A stream that ended for good ends the failover with its own line, where
/// a dial that failed moves to the next host (PodUtils/podssh#359).
#[test]
fn an_ended_stream_stops_the_failover() {
    let connect = |error| OpenError::Connect { error, origin: Origin::Minted };
    let ended = connect(ConnectError::Ended("the carrier dns:FILE ended".into()));
    assert!(!ended.another_host_may_help());
    assert!(failures::reason(&ended).is_none());
    let unreachable =
        DialError::Connect { target: "relay:443".into(), detail: "refused".into(), cut: None, kind: None };
    assert!(connect(ConnectError::Dial(unreachable)).another_host_may_help(), "a dial tries the next host");
}

#[test]
fn errors_of_one_host_move_to_the_next() {
    assert!(OpenError::Deadline.another_host_may_help());
    assert!(refused(503, "paused").another_host_may_help());
    assert!(refused(429, "slow down").another_host_may_help());
    assert!(refused(502, "relay: connect failed: timed out").another_host_may_help());
    let proxy_504 = OpenError::Connect {
        error: ConnectError::Dial(DialError::ProxyRefused {
            proxy: "proxy:3128".into(),
            target: "relay:443".into(),
            status: 504,
            reason: "Gateway Timeout".into(),
            body: None,
        }),
        origin: Origin::Cache,
    };
    assert!(proxy_504.another_host_may_help());
    assert!(proxy_504.lines("h:22").iter().any(|l| l.contains("another relay host")));
}

/// A host that failed once its connection opened, as no relay would, is
/// told from one whose connection never opened, and from the relay's own
/// refusals, which keep the address of the cache (podssh T-344).
#[test]
fn a_failure_after_the_connection_is_told_from_the_others() {
    let connect = |error| OpenError::Connect { error, origin: Origin::Minted };
    assert!(after_connection(&connect(ConnectError::Tls("NotValidForName".into()))));
    assert!(after_connection(&refused(530, "error code: 1034")));
    assert!(after_connection(&OpenError::Token(TokenError::Failed { status: 409, detail: String::new() })));
    let unreachable =
        DialError::Connect { target: "relay:443".into(), detail: "refused".into(), cut: None, kind: None };
    assert!(!after_connection(&connect(ConnectError::Dial(unreachable.clone()))));
    assert!(!after_connection(&OpenError::Token(TokenError::Connect(ConnectError::Dial(unreachable)))));
    assert!(!after_connection(&OpenError::Token(TokenError::RateLimited { retry_after: None })));
    assert!(!after_connection(&OpenError::Deadline));
    assert!(failures::reason(&refused(403, "not in the ALLOW list")).is_none());
    assert!(failures::reason(&refused(502, "connect failed")).is_none());
}

#[test]
fn backoff_grows_is_capped_and_jittered() {
    for _ in 0..50 {
        let first = backoff(1).as_millis();
        assert!((500..1500).contains(&first), "{first}");
        let late = backoff(20).as_millis();
        assert!((15_000..45_000).contains(&late), "{late}");
    }
}

#[test]
fn a_failure_over_several_hosts_names_each_and_keeps_the_hints() {
    let f = Failure {
        attempts: vec![
            Tried::unnoted("a.example", OpenError::Deadline),
            Tried::unnoted("b.example", refused(403, "forward: x:25 not in the ALLOW list")),
        ],
    };
    let lines = f.lines("x:25");
    assert!(lines[0].starts_with("a.example: "), "{lines:?}");
    assert!(lines[1].starts_with("b.example: "), "{lines:?}");
    assert!(lines.iter().any(|l| l.contains("policy does not allow x:25")), "{lines:?}");
}

/// The one attempt of a run that a note said keeps the hints of its error
/// in `lines_unsaid`, and loses its first line, which the note said
/// (PodUtils/podssh#389).
#[test]
fn a_noted_attempt_keeps_its_hints() {
    let proxy = ConnectError::Dial(DialError::ProxyRefused {
        proxy: "proxy:3128".into(),
        target: "relay.example:443".into(),
        status: 502,
        reason: "Bad Gateway".into(),
        body: None,
    });
    let error = OpenError::Connect { error: proxy, origin: Origin::Minted };
    let f = Failure { attempts: vec![Tried { host: "relay.example".into(), road: Road::Tls, error, noted: true }] };
    let lines = f.lines("x:22");
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert_eq!(f.lines_unsaid("x:22"), lines[1..], "the hint stays");
}

/// The lines of a failure name an IPv6 relay host in brackets, as its URL
/// does (T-234), so that its last group is not read as a port.
#[test]
fn a_failure_names_an_ipv6_host_in_brackets() {
    let f = Failure {
        attempts: vec![
            Tried::unnoted("2001:db8::1", OpenError::Deadline),
            Tried::unnoted("b.example", OpenError::Deadline),
        ],
    };
    let lines = f.lines("x:22");
    assert!(lines[0].starts_with("[2001:db8::1]: "), "{lines:?}");
    assert!(lines[1].starts_with("b.example: "), "{lines:?}");
}

/// A host that this process's gate holds goes on to the next host, records
/// nothing against it and is no answer of the relay's; its line says the
/// wait (podssh T-637).
#[test]
fn a_held_host_moves_to_the_next_and_records_nothing() {
    let held = OpenError::Held { left: Some(Duration::from_millis(2500)) };
    assert!(held.another_host_may_help());
    assert!(failures::reason(&held).is_none());
    assert!(!after_connection(&held));
    assert_eq!(held.lines("x:22"), ["waits 3 s after a failure of this process; trying the next host"]);
    let probing = OpenError::Held { left: None };
    assert_eq!(probing.lines("x:22"), ["waits for the probe of this process after a failure; trying the next host"]);
}

/// A forward session opens in a task of a runtime of more than one thread
/// (podnet's edge leg and its dialers spawn it): the future of the opener,
/// with the notes of its caller, is `Send`.
#[test]
fn the_open_of_a_session_can_run_in_a_spawned_task() {
    fn spawnable<F: std::future::Future + Send>(_: &F) {}
    let ctx = crate::testing::context();
    let relays = RelayList { hosts: vec![Relay { host: "relay.example".into(), port: 443 }], explicit: true };
    let trust = Trust::Default;
    let request = Request {
        ctx: &ctx,
        relays: &relays,
        path: "/connect/192.0.2.1/22",
        trust: &trust,
        target: "192.0.2.1:22",
        rounds: 1,
        failover: Mode::default(),
    };
    let mut said = Vec::new();
    let mut notes = |note: &str| said.push(note.to_string());
    spawnable(&open(&request, &mut notes));
    #[cfg(feature = "plain-ws")]
    spawnable(&open_on_loopback(&request, &mut notes));
}

/// A refusal of the policy and a `502` are one line each, which names the
/// target once with the relay's cause (PodUtils/podssh#309); a refusal
/// whose hint adds a fact keeps two lines.
#[test]
fn a_refusal_says_its_cause_once() {
    let policy =
        refused(403, "forward: no-such-host.invalid:2222 not in the ALLOW list: this relay dials no address of it");
    assert_eq!(
        policy.lines("no-such-host.invalid:2222"),
        ["the relay's policy does not allow no-such-host.invalid:2222: this relay dials no address of it (HTTP 403)"]
    );
    // The rule that refused stays (PodUtils/podssh#318); a refusal with no
    // words past the echo keeps the short line.
    let port = refused(403, "forward: 140.82.112.3:25 is blocked: port 25 is refused");
    assert_eq!(
        port.lines("140.82.112.3:25"),
        ["the relay's policy does not allow 140.82.112.3:25: port 25 is refused (HTTP 403)"]
    );
    assert_eq!(
        refused(403, "forward: x:25 not in the ALLOW list").lines("x:25"),
        ["the relay's policy does not allow x:25 (HTTP 403)"]
    );
    let far = refused(502, "relay: cannot reach 127.0.0.1:2299: 127.0.0.1:2299: Connection refused (os error 111)");
    assert_eq!(
        far.lines("127.0.0.1:2299"),
        ["the relay could not reach 127.0.0.1:2299: Connection refused (os error 111)"]
    );
    assert_eq!(refused(502, "").lines("x:22"), ["the relay could not reach x:22 (HTTP 502)"]);
    let token = OpenError::Connect {
        error: pod_ws::ConnectError::Refused { status: 403, body: "missing or wrong token".into(), relay: false },
        origin: Origin::Environment,
    };
    assert_eq!(token.lines("x:22").len(), 2, "the hint names the token that was given");
}

/// A corporate proxy's page of HTML that refuses the upgrade.
const PROXY_PAGE: &str = "<!DOCTYPE html><html><head><title>Blocked by corporate proxy</title></head>\
                          <body><p>This site is not allowed.</p></body></html>";

/// A proxy's page, or its plain words that name a proxy, is the way's
/// refusal: said in the way's words with no markup, and another host may
/// pass. The relay's own refusal of its policy stays its policy
/// (PodUtils/podssh#438, ask 2).
#[test]
fn a_proxy_s_page_is_the_way_s_refusal_and_not_the_relay_s_policy() {
    let way = format!("{} (HTTP 403): Blocked by corporate proxy", lines::WAY_REFUSED);
    for body in [PROXY_PAGE, "Blocked by corporate proxy"] {
        let page = refused(403, body);
        assert_eq!(page.lines("github.com:22"), vec![way.clone()], "{body}");
        assert!(page.another_host_may_help(), "{body}");
    }
    let said = refused(403, "<html><body>denied</body></html>").lines("github.com:22");
    assert_eq!(said, vec![format!("{} (HTTP 403)", lines::WAY_REFUSED)], "no markup in a line");
    let words = "forward: github.com:25 not in the ALLOW list: port 25 is refused";
    for relay in [true, false] {
        let error = ConnectError::Refused { status: 403, body: words.into(), relay };
        let policy = OpenError::Connect { error, origin: Origin::Minted };
        let line = "the relay's policy does not allow github.com:25: port 25 is refused (HTTP 403)";
        assert_eq!(policy.lines("github.com:25"), vec![line.to_string()], "relay: {relay}");
        assert!(!policy.another_host_may_help());
    }
}
