//! The forward road of the ssh contract, on raw clients of the contract, as
//! podssh's tests of its role run it (`relay_serve_contract.rs`,
//! `relay_serve_routes.rs`, `relay_serve_limits.rs`, `relay_serve_ipv6.rs`):
//! a bad target by its form is `400` before any resolver; a name that does
//! not resolve gets the one `403` of a refused name, and the line keeps the
//! cause; a private target that a range holds is dialed; the idle cut and
//! the byte cap close with the contract's words; the target's answer after
//! the client's Close reaches the client; with `?end=frame` it does so after
//! the end frame, with no limit but the idle cut; a frame past 262144 bytes gets
//! `1009`; an IPv6 target with no route out gets `502` before the upgrade,
//! and `/trace` and `/relays.json` say so; a target on `::1` is carried, by
//! `/trace` too, where the host has an IPv6 loopback; each refusal carries
//! the role's mark.

mod ssh_harness;

use std::time::Duration;

use pod_relay_core::ssh::asked::end_frame;
use pod_relay_core::ssh::ranges::Range;
use pod_relay_serve::ssh::{Ipv6Out, Limits};
use pod_ws::frame::{OPCODE_BINARY, OPCODE_TEXT};
use ssh_harness::{Role, greeting, next, refusal, relays, token, until_close};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;

const LINE: &str = "SSH-2.0-OpenSSH_9.6\r\n";

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_carries_its_bytes_both_ways_and_its_end() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let session = role.socket(&format!("/connect/127.0.0.1/{target}"), &token()).await.expect("a forward session");
    assert_eq!(next(&session).await, Some((OPCODE_BINARY, LINE.as_bytes().to_vec())));
    role.until_said("upgrade client=127.0.0.1").await;
    session.send_close(1000, "").await.unwrap();
    role.until_said("close 1000").await;
}

/// A page's WebSocket has an `Origin` and cannot set a header: the token of
/// the query opens the forward road and the layer, and only the token does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_of_each_origin_opens_the_road_with_its_token_and_not_without() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let good = token();
    for origin in ["https://pages.example", "http://localhost:8000", "null"] {
        let origin = format!("Origin: {origin}\r\n");
        for road in ["connect", "v1/layer"] {
            let path = format!("/{road}/127.0.0.1/{target}");
            let (status, text) = role.upgrade(&format!("{path}?token={good}"), &origin).await;
            assert_eq!(status, 101, "{path} {origin}: {text}");
            let (status, text) = role.upgrade(&path, &origin).await;
            assert_eq!(status, 403, "{path} with no token: {text}");
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_bad_target_by_its_form_is_400_before_any_resolver() {
    let role = Role::start(|_| {}).await;
    let (status, body) = role.http("GET", "/trace?target=target.invalid:25", Some(&token())).await;
    assert_eq!(status, 400, "{body}");
    assert_eq!(body.trim_end(), "trace: port 25 is blocked");
    let table = [
        ("/connect/10.255.255.1/22", "private, loopback and link-local addresses are refused"),
        ("/connect/127.0.0.1/22", "private, loopback and link-local addresses are refused"),
        ("/connect/140.82.112.3/25", "port 25 is blocked"),
        ("/connect/db.internal/22", "db.internal is an internal-only name and is refused"),
        ("/connect/localhost/22", "localhost is an internal-only name and is refused"),
    ];
    for (path, words) in table {
        let (status, body) = refusal(role.socket(path, &token()).await);
        assert_eq!(status, 400, "{path}: {body}");
        assert!(body.contains(words), "{path}: {body}");
    }
    // Digits and dots that are no IPv4 address of four parts, and `0x`.
    for path in ["/connect/127.1/22", "/connect/2130706433/22", "/connect/0x7f.0.0.1/22", "/connect/h/0"] {
        let (status, body) = refusal(role.socket(path, &token()).await);
        assert_eq!(status, 400, "{path}: {body}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_that_does_not_resolve_gets_the_one_answer_and_the_line_keeps_why() {
    let role = Role::start(|_| {}).await;
    let (status, body) = refusal(role.socket("/connect/no-such-name.invalid/22", &token()).await);
    assert_eq!(status, 403, "{body}");
    assert!(
        body.contains("no-such-name.invalid:22 not in the ALLOW list: this relay dials no address of it"),
        "{body}"
    );
    assert!(!body.contains("resolve"), "the client does not learn why: {body}");
    role.until_said("refused 403 forward: no-such-name.invalid:22 not in the ALLOW list").await;
    assert!(role.said("does not resolve on the relay's host"));
}

/// Each refusal of the role carries its mark, so that a client reads it as
/// the relay's own answer and never as a proxy's page on the way; its
/// policy stays its policy (PodUtils/podssh#438, ask 2).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_role_s_refusal_carries_the_mark_of_the_relay() {
    let role = Role::start(|_| {}).await;
    for (path, token) in [("/connect/no-such-name.invalid/22", token()), ("/connect/github.com/22", "wrong".into())] {
        let Err(refused) = role.socket(path, &token).await else { panic!("{path}: the upgrade was taken") };
        let pod_ws::ConnectError::Refused { status: 403, relay, ref body } = refused else { panic!("{refused}") };
        assert!(relay, "{path}: no mark: {body}");
        assert!(!pod_relay::way_refusal::upgrade_refused(&refused), "{path}: read as the way's");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_private_target_in_a_range_is_dialed_and_one_outside_gets_the_words_of_before() {
    let target = greeting(LINE).await;
    let ranged = Role::start(|ssh| ssh.policy.ranges = vec![Range::strict("127.0.0.1").unwrap()]).await;
    let inside = ranged.socket(&format!("/connect/127.0.0.1/{target}"), &token()).await.expect("inside a range");
    assert_eq!(next(&inside).await, Some((OPCODE_BINARY, LINE.as_bytes().to_vec())));
    let plain = Role::start(|_| {}).await;
    for host in ["127.0.0.2", "10.255.255.1"] {
        let path = format!("/connect/{host}/{target}");
        let (status, body) = refusal(ranged.socket(&path, &token()).await);
        assert_eq!((status, body), refusal(plain.socket(&path, &token()).await), "{host}");
    }
    let (status, body) = refusal(ranged.socket("/connect/127.0.0.1/25", &token()).await);
    assert_eq!(status, 400, "port 25 stays refused inside a range: {body}");
    // A name whose each address a range holds.
    let named = Role::start(|ssh| {
        ssh.policy.ranges = vec![Range::strict("127.0.0.0/8").unwrap(), Range::strict("::1").unwrap()]
    })
    .await;
    let session = named.socket(&format!("/connect/localhost/{target}"), &token()).await.expect("localhost");
    assert_eq!(next(&session).await, Some((OPCODE_BINARY, LINE.as_bytes().to_vec())));
}

/// A target that holds its one client, sends `bytes` at once, then says
/// nothing; it reads and drops what comes.
async fn holding(bytes: usize) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let Ok((mut tcp, _)) = listener.accept().await else { return };
        let _ = tcp.write_all(&vec![7u8; bytes]).await;
        let mut sink = [0u8; 4096];
        while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    port
}

async fn limited(port: u16, limits: Limits) -> (Role, pod_ws::RelaySession<tokio::net::TcpStream>) {
    let role = Role::start(move |ssh| {
        ssh.policy.private = true;
        ssh.limits = limits;
    })
    .await;
    let session = role.socket(&format!("/connect/127.0.0.1/{port}"), &token()).await.expect("a forward session");
    (role, session)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_idle_cut_closes_a_silent_session_with_1001() {
    let port = holding(0).await;
    let limits = Limits { idle: Duration::from_secs(2), keepalive: Duration::from_millis(500), ..Limits::default() };
    let (_role, client) = limited(port, limits).await;
    let opened = Instant::now();
    let (_, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(close, (Some(1001), "idle timeout".to_string()));
    assert!(opened.elapsed() >= Duration::from_millis(1800), "closed before the idle cut: {:?}", opened.elapsed());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_byte_cap_ends_a_session_that_carries_more_with_1009() {
    let port = holding(8 << 20).await;
    let (_role, client) = limited(port, Limits { bytes: 1 << 20, ..Limits::default() }).await;
    let (got, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(close, (Some(1009), "session byte cap".to_string()));
    assert_eq!(got.len(), 1 << 20, "the cap's bytes and not one more");
}

/// The default road has no cap of bytes, which `/relays.json` says for each
/// road: one session with no layer carries more than 64 MiB, to its target's
/// own end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_of_the_default_road_carries_more_than_64_mib() {
    const LONG: usize = 80 << 20;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let Ok((mut tcp, _)) = listener.accept().await else { return };
        let _ = tcp.write_all(&vec![7u8; LONG]).await;
        let _ = tcp.shutdown().await;
        let mut sink = [0u8; 4096];
        while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    let (role, client) = limited(port, Limits::default()).await;
    let doc = relays(&role).await;
    for member in ["max_session_bytes", "max_reverse_session_bytes"] {
        assert_eq!(doc["limits"][member], (1_u64 << 53) - 1, "{member}: {doc}");
    }
    let (got, close) = until_close(&client, Duration::from_secs(200)).await;
    assert_eq!(close, (Some(1000), "target closed".to_string()));
    assert_eq!(got.len(), LONG, "each byte of the target");
}

/// A target that reads its client's input to its end, then answers `delay`
/// later with the count; with `closes` it then closes, else it holds.
async fn late(delay: Duration, closes: bool) -> u16 {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let Ok((mut tcp, _)) = listener.accept().await else { return };
        let mut input = Vec::new();
        let _ = tcp.read_to_end(&mut input).await;
        tokio::time::sleep(delay).await;
        let _ = tcp.write_all(format!("took {} bytes", input.len()).as_bytes()).await;
        if closes {
            let _ = tcp.shutdown().await;
        } else {
            tokio::time::sleep(ssh_harness::LIMIT).await;
        }
    });
    port
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_targets_answer_after_the_clients_close_reaches_the_client() {
    let port = late(Duration::from_millis(500), true).await;
    let (_role, client) = limited(port, Limits::default()).await;
    client.send_binary(b"the question").await.unwrap();
    client.send_close(1000, "").await.unwrap();
    let (answer, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(String::from_utf8_lossy(&answer), "took 12 bytes");
    assert_eq!(close, (Some(1000), "target closed".to_string()));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_silent_target_after_the_clients_close_ends_the_session_in_the_contracts_words() {
    let port = late(Duration::from_millis(600), false).await;
    let (_role, client) = limited(port, Limits { half_closed: Duration::from_secs(1), ..Limits::default() }).await;
    client.send_binary(b"ask").await.unwrap();
    client.send_close(1000, "").await.unwrap();
    let sent = Instant::now();
    let (answer, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(String::from_utf8_lossy(&answer), "took 3 bytes");
    assert_eq!(close, (Some(1000), "client half-closed, target idle for 1s".to_string()));
    assert!(sent.elapsed() >= Duration::from_millis(1500), "silent since its last byte: {:?}", sent.elapsed());
}

/// `?end=frame`: a client that cannot read after its own Close (a web page)
/// says the end of its side in a frame. The target reads its end of file, and
/// its answer comes later than the drain after a Close would wait.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_frame_is_a_half_close_and_the_answer_has_the_time_of_the_session() {
    let port = late(Duration::from_millis(2500), true).await;
    let limits = Limits { half_closed: Duration::from_secs(1), ..Limits::default() };
    let role = Role::start(|ssh| {
        ssh.policy.private = true;
        ssh.limits = limits;
    })
    .await;
    let path = format!("/connect/127.0.0.1/{port}?end=frame");
    let client = role.socket(&path, &token()).await.expect("a forward session");
    assert_eq!(next(&client).await, Some((OPCODE_TEXT, end_frame::HELLO.as_bytes().to_vec())), "the hello comes first");
    for part in [&b"the "[..], b"question"] {
        client.send_binary(part).await.unwrap();
    }
    client.send_text(end_frame::END).await.unwrap();
    let (answer, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(String::from_utf8_lossy(&answer), "took 12 bytes");
    assert_eq!(close, (Some(1000), "target closed".to_string()));
    assert!(role.said("end frame"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_frame_before_the_first_byte_dials_a_lazy_target() {
    let port = late(Duration::ZERO, true).await;
    let role = Role::private().await;
    let path = format!("/connect/127.0.0.1/{port}?dial=lazy&end=frame");
    let client = role.socket(&path, &token()).await.expect("a lazy session");
    assert_eq!(next(&client).await.map(|f| f.0), Some(OPCODE_TEXT), "the hello comes before the dial");
    client.send_text(end_frame::END).await.unwrap();
    let (answer, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!((String::from_utf8_lossy(&answer).as_ref(), close.0), ("took 0 bytes", Some(1000)));
}

/// Without the option nothing changes: no hello, and the frame is refused. A
/// client that sends on after its end gets a Close that says so.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_end_frame_is_for_a_client_that_asked_and_for_the_end_alone() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let client = role.socket(&format!("/connect/127.0.0.1/{target}"), &token()).await.expect("a session");
    assert_eq!(next(&client).await.map(|f| f.0), Some(OPCODE_BINARY), "no hello");
    client.send_text(end_frame::END).await.unwrap();
    let (_, close) = until_close(&client, Duration::from_secs(15)).await;
    assert_eq!(close, (Some(1003), "text frames are not accepted".to_string()));
    for query in ["?end=frame", "?end=frame&dial=lazy"] {
        let port = late(Duration::from_secs(5), true).await;
        let client = role.socket(&format!("/connect/127.0.0.1/{port}{query}"), &token()).await.expect("a session");
        client.send_text(end_frame::END).await.unwrap();
        client.send_binary(b"more").await.unwrap();
        let (_, close) = until_close(&client, Duration::from_secs(15)).await;
        assert_eq!(close, (Some(1003), end_frame::AFTER_END.to_string()), "{query}");
    }
    let other = role.socket(&format!("/connect/127.0.0.1/{target}?end=frame"), &token()).await.expect("a session");
    other.send_text(r#"{"type":"other"}"#).await.unwrap();
    assert_eq!(until_close(&other, Duration::from_secs(15)).await.1.0, Some(1003), "another text frame");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_frame_past_262144_bytes_gets_1009_and_a_text_frame_1003() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let path = format!("/connect/127.0.0.1/{target}");
    let big = role.socket(&path, &token()).await.expect("a forward session");
    big.send_binary(&vec![1u8; 262_145]).await.unwrap();
    let (_, close) = until_close(&big, Duration::from_secs(15)).await;
    assert_eq!(close, (Some(1009), "frame larger than 262144 bytes".to_string()));
    let text = role.socket(&path, &token()).await.expect("a forward session");
    text.send_text("hello").await.unwrap();
    let (_, close) = until_close(&text, Duration::from_secs(15)).await;
    assert_eq!(close, (Some(1003), "text frames are not accepted".to_string()));
    // `?dial=lazy` reads the first frame before the dial: the same 1009.
    let lazy = role.socket(&format!("{path}?dial=lazy"), &token()).await.expect("a lazy session");
    lazy.send_binary(&vec![1u8; 262_145]).await.unwrap();
    assert_eq!(until_close(&lazy, Duration::from_secs(15)).await.1.0, Some(1009));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn without_a_route_out_an_ipv6_target_gets_the_502_before_the_upgrade() {
    let ipv4 = greeting("SSH-2.0-over-ipv4\r\n").await;
    let role = Role::start(|ssh| {
        ssh.policy.private = true;
        ssh.ipv6 = Ipv6Out::none();
    })
    .await;
    for path in ["/connect/2001:db8::7/22?dial=lazy", "/connect/2001:db8::7/22", "/connect/[2001:db8::7]/22?family=6"] {
        let (status, body) = refusal(role.socket(path, &token()).await);
        assert_eq!(status, 502, "{path}: {body}");
        assert!(body.contains("no IPv6 route out") && body.contains("[2001:db8::7]:22"), "{path}: {body}");
    }
    // An IPv4 address with `?family=6`: 502, also with no upgrade asked.
    let (status, body) = role.http("GET", "/connect/192.0.2.1/22?family=6", Some(&token())).await;
    assert_eq!(status, 502, "{body}");
    assert!(!role.said("upgrade"), "an upgrade with no route: {:?}", role.events.lock().unwrap());
    let v4 = role.socket(&format!("/connect/127.0.0.1/{ipv4}"), &token()).await.expect("an IPv4 target");
    assert_eq!(next(&v4).await, Some((OPCODE_BINARY, b"SSH-2.0-over-ipv4\r\n".to_vec())));
    // /trace says why, and /relays.json that the host has no IPv6 route out.
    let (status, body) = role.http("GET", "/trace?target=[2001:db8::7]:22", Some(&token())).await;
    assert_eq!(status, 200, "{body}");
    assert!(body.contains("no IPv6 route out"), "{body}");
    assert_eq!(relays(&role).await["egress"]["ipv6"], false);
    // The loopback's ::1 is this host's own, with a route out or none.
    if let Some(port) = banner_on_v6().await {
        let local = role.socket(&format!("/connect/::1/{port}"), &token()).await.expect("::1, with no route out");
        assert_eq!(next(&local).await, Some((OPCODE_BINARY, BANNER.as_bytes().to_vec())));
    }
}

/// OpenSSH's version line, in the form that its sshd sends it first.
const BANNER: &str = "SSH-2.0-OpenSSH_9.6p1 Ubuntu-3ubuntu13.5\r\n";

/// A target on `::1` that sends [`BANNER`] to each connection, then reads
/// until its end: its port, or `None`, with why, on a host with no IPv6
/// loopback.
async fn banner_on_v6() -> Option<u16> {
    let listener = match tokio::net::TcpListener::bind("[::1]:0").await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("did not run: this host has no IPv6 loopback ({e})");
            return None;
        }
    };
    let port = listener.local_addr().ok()?.port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(BANNER.as_bytes()).await;
                let mut sink = vec![0u8; 4096];
                while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
            });
        }
    });
    Some(port)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn on_a_host_with_ipv6_the_role_carries_a_target_on_the_ipv6_loopback() {
    let Some(port) = banner_on_v6().await else { return };
    // The host's own probes: the loopback is this host's on each host.
    let role = Role::private().await;
    let token = token();
    let bare = role.socket(&format!("/connect/::1/{port}"), &token).await.expect("the road dials ::1");
    assert_eq!(next(&bare).await, Some((OPCODE_BINARY, BANNER.as_bytes().to_vec())));
    let bracketed = role.socket(&format!("/connect/[::1]/{port}?family=6"), &token).await.expect("in brackets");
    assert_eq!(next(&bracketed).await, Some((OPCODE_BINARY, BANNER.as_bytes().to_vec())));
    let (status, body) = role.http("GET", &format!("/trace?target=[::1]:{port}"), Some(token.as_str())).await;
    assert_eq!(status, 200, "{body}");
    let traced: serde_json::Value = serde_json::from_str(&body).unwrap();
    let leg = &traced["target"];
    assert_eq!((leg["dialed"].as_str(), leg["address_family"].as_str()), (Some("::1"), Some("6")), "{body}");
    assert_eq!(leg["banner"].as_str(), Some(BANNER.trim_end()), "{body}");
    // A name with ?family=6, by its IPv6 address alone, where it has one.
    let named = std::net::ToSocketAddrs::to_socket_addrs(&("localhost", port)).map(|mut a| a.any(|a| a.is_ipv6()));
    if named.unwrap_or(false) {
        let six = role.socket(&format!("/connect/localhost/{port}?family=6"), &token).await.expect("its IPv6");
        assert_eq!(next(&six).await, Some((OPCODE_BINARY, BANNER.as_bytes().to_vec())));
    } else {
        eprintln!("did not run: localhost has no IPv6 address here, for ?family=6");
    }
    // What the host's own probes found: a word, or null where none tells.
    let doc = relays(&role).await;
    let egress = &doc["egress"];
    assert!(egress["ipv6"].is_boolean() || egress["ipv6"].is_null(), "{egress}");
    assert!(egress["known_by"].is_string(), "{egress}");
}
