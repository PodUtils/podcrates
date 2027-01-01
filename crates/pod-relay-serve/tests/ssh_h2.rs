//! The WebSocket over HTTP/2's extended CONNECT at the daemon (RFC 8441;
//! podssh's `relay_serve_h2.rs`), on the loopback. The daemon takes each
//! connection as `podrelay serve` takes it, its TLS offering `h2` then
//! `http/1.1`, as podrelay does without `--no-http2`. The client of
//! `pod-ws` (`pod_ws::h2_road`) opens eight sessions at once on one TLS
//! connection, 4 MiB each way to an echo with equal digests; OpenSSH's
//! sshd, where this host has one, says its version line through a session
//! on the road; a wrong token gets the road's refusal; `pod_relay::open`
//! takes the road to a host that the user named; the documents and the
//! mint answer over HTTP/2, and a request of a probe is asked for again
//! over HTTP/1.1. With `h2` not offered, as `--no-http2`, the upgrade goes
//! on the one connection. The HTTP road's one-POST form runs on one
//! stream: the mark and the echo of the first chunk come while the stream
//! is open, then 4 MiB each way with equal digests. A refused CONNECT with
//! a key is a reset, and one with no key says its status.
//!
//!     cargo test -p pod-relay-serve --all-features --test ssh_h2

mod common;
mod http_road_harness;
#[path = "ssh_h2/rig.rs"]
mod rig;
mod ssh_harness;

use std::sync::atomic::Ordering;

use bytes::Bytes;
use http_road_harness::{MIB, bytes, echo_target, sshd};
use pod_relay::failover::Mode;
use pod_relay::open::Request;
use pod_relay::relay::{Relay, RelayList};
use pod_relay_core::ssh::said;
use pod_ws::ConnectError;
use pod_ws::h2_road::{Fallback, Road};
use rig::{GREETING, H2, HTTP1, LIMIT, NAME, Tls, ask, each_way, h2_client};

/// Eight sessions of one process at once are eight streams of one TLS
/// connection to the daemon, each with its own 4 MiB each way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn eight_sessions_of_one_process_share_one_connection_to_the_daemon() {
    let tls = Tls::start(&[H2, HTTP1], "eight").await;
    let target = echo_target(GREETING).await;
    let mut tasks = Vec::new();
    // The bytes start once each session is open. In an emulator the bytes of
    // the first ones hold a later CONNECT for more than the 2 s after which
    // the pool takes the connection for a silent one, and opens another.
    let all_open = std::sync::Arc::new(tokio::sync::Barrier::new(8));
    for seed in 1..=8u64 {
        let (config, token, all_open) = (tls.config(target), tls.token(), all_open.clone());
        tasks.push(tokio::spawn(async move {
            let (session, road) = rig::connect(&config, &token).await.expect("a session on the road");
            // Before a frame was read: the window came in the head of the 200.
            assert_eq!(session.taken(), Some(0), "the head of HTTP/2 lost the window of an upload");
            all_open.wait().await;
            each_way(session, 4 * MIB, seed).await;
            road
        }));
    }
    let mut roads = Vec::new();
    for task in tasks {
        roads.push(task.await.unwrap());
    }
    let offered = roads.iter().all(|r| matches!(r, Road::Stream { .. }));
    assert!(offered, "the daemon offered no extended CONNECT: {roads:?}");
    assert_eq!(tls.accepted.load(Ordering::SeqCst), 1, "one TLS connection for the eight sessions");
    assert_eq!(roads.iter().filter(|r| **r == Road::Stream { shared: false }).count(), 1, "{roads:?}");
    assert_eq!(tls.said("h2"), 1, "{:?}", tls.events());
    assert_eq!(tls.said("upgrade"), 8, "each session is the road's upgrade of its path");
    // Each line names the client and the target; the connection's, the
    // client alone.
    let at = format!("127.0.0.1:{target}");
    for line in tls.lines("upgrade") {
        assert_eq!((said::field(&line, "client"), said::field(&line, "target")), (Some("127.0.0.1"), Some(&*at)));
    }
    assert_eq!(tls.lines("h2").iter().map(|l| said::field(l, "client")).collect::<Vec<_>>(), [Some("127.0.0.1")]);
    // How each one ended is a line of its own.
    let ended = || tls.events().iter().filter(|l| l.starts_with("end ")).count();
    let deadline = std::time::Instant::now() + LIMIT;
    while ended() < 8 && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert_eq!(ended(), 8, "{:?}", tls.events());
    let events = tls.events();
    let ends = events.iter().filter(|l| l.starts_with("end ") && said::field(l, "target") == Some(&*at)).count();
    assert_eq!(ends, 8, "each end names its target: {events:?}");
}

/// A target that refuses: the road's 502, and its cause a line.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_target_that_refuses_is_a_502_and_a_line_of_its_cause() {
    let tls = Tls::start(&[H2, HTTP1], "refused-target").await;
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let refused = rig::connect(&tls.config(closed), &tls.token()).await;
    assert!(refused.is_err(), "a session to a closed port");
    let line = || tls.events().into_iter().find(|l| l.starts_with("refused 502 cannot reach 127.0.0.1:"));
    let deadline = std::time::Instant::now() + LIMIT;
    while line().is_none() && std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    assert!(line().is_some_and(|l| l.contains("refused")), "{:?}", tls.events());
    let to = format!("127.0.0.1:{closed}");
    let named = line()
        .is_some_and(|l| said::field(&l, "client") == Some("127.0.0.1") && said::field(&l, "target") == Some(&*to));
    assert!(named, "the line names the client and the target: {:?}", line());
}

/// Each refusal of a session is a line of its own, `refused STATUS WHY`
/// with its client, and its target once the path named it: a token that
/// is wrong, and a port that the policy refuses.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_refusal_is_a_line_with_its_client() {
    let tls = Tls::start(&[H2, HTTP1], "refusals").await;
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let cases = [
        ("wrong", closed, "refused 403 forward: missing or wrong token", None),
        // A port never dialed is a bad target by its form: 400.
        ("good", 25, "refused 400 forward: port 25 is blocked", Some("127.0.0.1:25".to_string())),
    ];
    for (token, port, words, target) in cases {
        let token = if token == "good" { tls.token() } else { token.to_string() };
        assert!(rig::connect(&tls.config(port), &token).await.is_err(), "{words}");
        // The line of this case: its words, and a target where it has one.
        let line = || {
            let events = tls.events();
            events.into_iter().find(|l| l.starts_with(words) && said::field(l, "target").is_some() == target.is_some())
        };
        let deadline = std::time::Instant::now() + LIMIT;
        while line().is_none() && std::time::Instant::now() < deadline {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        let line = line().unwrap_or_else(|| panic!("{words}: {:?}", tls.events()));
        assert_eq!(said::field(&line, "client"), Some("127.0.0.1"), "{line}");
        assert_eq!(said::field(&line, "target"), target.as_deref(), "{line}");
    }
}

/// OpenSSH's sshd, software that PodUtils did not write, says its version
/// line first through a session on the road.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openssh_s_sshd_says_its_version_line_through_a_session_on_the_road() {
    let server = match sshd("h2") {
        Ok(server) => server,
        Err(why) => return eprintln!("did not run: {why}"),
    };
    let tls = Tls::start(&[H2, HTTP1], "sshd").await;
    let (session, road) = rig::connect(&tls.config(server.port), &tls.token()).await.expect("a session");
    assert_eq!(road, Road::Stream { shared: false });
    let mut line = Vec::new();
    while !line.ends_with(b"\n") {
        let frame = tokio::time::timeout(LIMIT, session.read_frame()).await.expect("in time").expect("a frame");
        line.extend_from_slice(&frame.payload);
    }
    assert!(line.starts_with(b"SSH-2.0-OpenSSH"), "{:?}", String::from_utf8_lossy(&line));
}

/// A wrong token is the road's refusal, with its words, and no upgrade
/// follows it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wrong_token_gets_the_road_s_refusal() {
    let tls = Tls::start(&[H2, HTTP1], "wrong-token").await;
    let target = echo_target(GREETING).await;
    let Err(refused) = rig::connect(&tls.config(target), "not-a-token-of-the-road").await else { panic!("a refusal") };
    let words = "forward: missing or wrong token";
    assert!(matches!(&refused, ConnectError::Refused { status: 403, body, .. } if body == words), "{refused:?}");
    // The h2 road falls back to HTTP/1.1 on a refused CONNECT (pod-ws): the
    // daemon sees the h2 connection and the HTTP/1.1 one, each refused. No
    // upgrade follows either.
    assert_eq!(tls.accepted.load(Ordering::SeqCst), 2);
    assert_eq!(tls.said("upgrade"), 0);
}

/// Over HTTP/2: `/health` and the mint answer, a CONNECT of another
/// protocol is refused, and a request of a probe is asked for again over
/// HTTP/1.1, which the HTTP road and the probes keep.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_documents_and_the_mint_answer_over_http2_and_another_request_asks_for_http1() {
    let tls = Tls::start(&[H2, HTTP1], "documents").await;
    let sender = h2_client(&tls).await;
    let at = |path: &str| format!("https://{NAME}:{}{path}", tls.port);
    let get = |path: &str| http::Request::builder().method("GET").uri(at(path)).body(()).unwrap();
    let (status, body) = ask(&sender, get("/health"), b"").await.expect("an answer");
    assert!(status == 200 && body.contains("tcp-ssh-relay"), "{status}: {body}");
    let mint = http::Request::builder().method("POST").uri(at("/v1/mint")).header("content-type", "application/json");
    let (status, body) = ask(&sender, mint.body(()).unwrap(), b"{}").await.expect("an answer");
    let minted: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    assert!(status == 200 && minted["token"].is_string() && minted["scope"] == "forward", "{status}: {body}");
    let mut other = http::Request::builder().method("CONNECT").uri(at("/connect/127.0.0.1/22")).body(()).unwrap();
    other.extensions_mut().insert(h2::ext::Protocol::from_static("connect-udp"));
    let (status, _) = ask(&sender, other, b"").await.expect("an answer");
    assert_eq!(status, 501, "an extended CONNECT of another protocol");
    let Err(reset) = ask(&sender, get("/v1/probe/drip?duration=1&numbytes=1"), b"").await else { panic!("a reset") };
    assert_eq!(reset.reason(), Some(h2::Reason::HTTP_1_1_REQUIRED), "{reset}");
    assert_eq!(tls.accepted.load(Ordering::SeqCst), 1);
}

/// A list past the bound of a request, over HTTP/2: the refusal has its code,
/// as over HTTP/1.1.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_list_that_is_too_large_gets_its_code_over_h2() {
    let tls = Tls::start(&[H2, HTTP1], "nets").await;
    let sender = h2_client(&tls).await;
    let uri = format!("https://{NAME}:{}/v1/net/{}/put", tls.port, "0".repeat(64));
    let put = http::Request::builder().method("POST").uri(uri).body(()).unwrap();
    let (status, body) = ask(&sender, put, &vec![b' '; 100_000]).await.expect("an answer");
    let answer: serde_json::Value = serde_json::from_str(&body).unwrap_or_default();
    assert!(status == 413 && answer["code"] == "too_large" && answer["retry"] == false, "{status}: {body}");
}

/// With `h2` not offered, as `--no-http2`, the road's TLS chooses
/// HTTP/1.1, and the upgrade goes on that one connection.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn with_h2_not_offered_the_upgrade_goes_on_the_one_connection() {
    let tls = Tls::start(&[HTTP1], "http1").await;
    let target = echo_target(GREETING).await;
    let (session, road) = rig::connect(&tls.config(target), &tls.token()).await.expect("a session");
    assert_eq!(road, Road::Http1(Fallback::NotChosen));
    assert_eq!(tls.accepted.load(Ordering::SeqCst), 1);
    each_way(session, MIB, 21).await;
    assert_eq!((tls.said("h2"), tls.said("upgrade")), (0, 1));
}

/// With the HTTP/2 setting unset, `pod_relay::open` takes the road to a
/// host that the user named, and its words say so.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_opener_takes_the_road_to_a_host_that_the_user_named() {
    let tls = Tls::start(&[H2, HTTP1], "opener").await;
    let target = echo_target(GREETING).await;
    let ctx = pod_relay::Context::new(rig::way(), pod_relay::cache::Cache::none());
    let relays = RelayList { hosts: vec![Relay { host: NAME.into(), port: tls.port }], explicit: true };
    let path = pod_relay::relay::forward_path("127.0.0.1", target).unwrap();
    let (shown, trust) = (format!("127.0.0.1:{target}"), tls.trust());
    let request = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: &shown,
        rounds: 1,
        failover: Mode::Staggered,
    };
    let mut notes: Vec<String> = Vec::new();
    let opened = pod_relay::open(&request, &mut |note: &str| notes.push(note.to_string())).await;
    let opened = opened.unwrap_or_else(|failure| panic!("{:?}; notes {notes:?}", failure.lines(&shown)));
    assert!(opened.road().starts_with(", over HTTP/2 (RFC 8441)"), "{:?}", opened.road());
    assert_eq!(tls.said("h2"), 1);
    each_way(opened.session, MIB, 22).await;
}

/// Each link of the layer keeps the road that carried it, and the dialer
/// names the road of the last link: HTTP/2 where the host offers it, the
/// upgrade of HTTP/1.1 where it does not.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_link_of_the_layer_names_its_road() {
    for (alpn, tag, words) in [(&[H2, HTTP1][..], "link-h2", ", over HTTP/2 (RFC 8441)"), (&[HTTP1][..], "link-h1", "")]
    {
        let tls = Tls::start(alpn, tag).await;
        let target = echo_target(GREETING).await;
        let ctx = pod_relay::Context::new(rig::way(), pod_relay::cache::Cache::none());
        let relay = Relay { host: NAME.into(), port: tls.port };
        let dialer = pod_relay::forward_layer::Dialer::new(&ctx, relay, "127.0.0.1", target, tls.trust()).unwrap();
        assert_eq!(dialer.last_road(), None, "{tag}: no link yet");
        for n in 0..2 {
            let missed = |m: pod_relay::forward_layer::Missed| panic!("{tag}: {:?}", m.lines("echo"));
            let link = dialer.link_or_road(&mut |_| {}).await.unwrap_or_else(missed);
            let road = link.road();
            assert!(road.starts_with(words) && (!words.is_empty() || road.is_empty()), "{tag}: link {n}: {road:?}");
            assert_eq!(dialer.last_road(), Some(road), "{tag}: link {n}");
        }
    }
}

/// The HTTP road's one-POST form on one stream of HTTP/2: the road's mark
/// at once, the echo of the first chunk while the stream is open, then 4
/// MiB up while the echo is read, with equal digests, and the target's end
/// as the stream's.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_one_post_form_carries_4_mib_each_way_on_one_stream() {
    let tls = Tls::start(&[H2, HTTP1], "one").await;
    let target = echo_target(b"").await;
    let sender = h2_client(&tls).await;
    let uri = format!("https://{NAME}:{}/v1/http/one/127.0.0.1/{target}", tls.port);
    let request =
        http::Request::builder().method("POST").uri(uri).header("x-relay-token", tls.token()).body(()).unwrap();
    let mut sender = sender.ready().await.unwrap();
    let (response, mut send) = sender.send_request(request, false).unwrap();
    send.send_data(Bytes::from_static(b"first"), false).unwrap();
    let response = tokio::time::timeout(std::time::Duration::from_secs(5), response).await.expect("the head").unwrap();
    assert_eq!(response.status().as_u16(), 200);
    let mut recv = response.into_body();
    let mut got = Vec::new();
    let mark = pod_relay_serve::ssh::http_road::one::MARK;
    while got.len() < mark.len() + 5 {
        let chunk = tokio::time::timeout(std::time::Duration::from_secs(5), recv.data()).await.expect("in time");
        let chunk = chunk.expect("data").unwrap();
        let _ = recv.flow_control().release_capacity(chunk.len());
        got.extend_from_slice(&chunk);
    }
    assert_eq!(&got[..mark.len()], mark, "the mark first");
    assert_eq!(&got[mark.len()..], b"first", "the echo while the stream is open");
    let data = bytes(4 * MIB, 11);
    let want = rig::digest(&data);
    let writer = tokio::spawn(async move {
        for part in data.chunks(64 * 1024) {
            send.reserve_capacity(part.len());
            let _ = std::future::poll_fn(|cx| send.poll_capacity(cx)).await;
            send.send_data(Bytes::copy_from_slice(part), false).unwrap();
        }
        send.send_data(Bytes::new(), true).unwrap();
    });
    let mut back = Vec::new();
    let read = async {
        while let Some(chunk) = recv.data().await {
            let chunk = chunk.unwrap();
            let _ = recv.flow_control().release_capacity(chunk.len());
            back.extend_from_slice(&chunk);
        }
    };
    tokio::time::timeout(pod_testkit::host::scaled(LIMIT), read).await.expect("the stream's end in time");
    writer.await.unwrap();
    assert_eq!(back.len(), 4 * MIB);
    assert_eq!(rig::digest(&back), want, "the echo's digest is the body's");
    assert!(tls.said("http one open") >= 1, "{:?}", tls.events());
    // The stream's line names the connection's client and its target.
    let at = format!("127.0.0.1:{target}");
    for line in tls.lines("http one open") {
        assert_eq!((said::field(&line, "client"), said::field(&line, "target")), (Some("127.0.0.1"), Some(&*at)));
    }
}

/// A refusal of an extended CONNECT is a reset before any header where the
/// client sent `Sec-WebSocket-Key`, as undici does, and its status and
/// words where it sent none, as a client of RFC 8441 does.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_connect_with_a_key_is_reset_and_without_one_says_its_status() {
    let tls = Tls::start(&[H2, HTTP1], "refused").await;
    let sender = h2_client(&tls).await;
    let at = |path: &str| format!("https://{NAME}:{}{path}", tls.port);
    let health = http::Request::builder().method("GET").uri(at("/health")).body(()).unwrap();
    assert_eq!(ask(&sender, health, b"").await.expect("an answer").0, 200);
    let token = tls.token();
    for (path, status) in [
        ("/connect/127.0.0.1/22?token=wrong".to_string(), 403),
        (format!("/connect/127.1/22?token={token}"), 400),
        (format!("/nonexistent?token={token}"), 404),
    ] {
        for keyed in [true, false] {
            let mut request =
                http::Request::builder().method("CONNECT").uri(at(&path)).header("sec-websocket-version", "13");
            if keyed {
                request = request.header("sec-websocket-key", "dGhlIHNhbXBsZSBub25jZQ==");
            }
            let mut request = request.body(()).unwrap();
            request.extensions_mut().insert(h2::ext::Protocol::from_static("websocket"));
            match (keyed, ask(&sender, request, b"").await) {
                (true, Err(reset)) => assert_eq!(reset.reason(), Some(h2::Reason::CANCEL), "{path}: {reset}"),
                (false, Ok((said, _))) => assert_eq!(said, status, "{path}"),
                (keyed, other) => panic!("{path} keyed={keyed}: {other:?}"),
            }
        }
    }
}

/// Each road that takes a WebSocket over HTTP/1.1 takes it over HTTP/2:
/// the mailbox and the resumable layer answer an extended CONNECT with
/// their `200`, and the layer refuses one with no token in its own words.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_mailbox_and_the_layer_take_an_extended_connect() {
    let tls = Tls::start(&[H2, HTTP1], "roads").await;
    let target = echo_target(GREETING).await;
    let sender = h2_client(&tls).await;
    let at = |path: &str| format!("https://{NAME}:{}{path}", tls.port);
    let layer = format!("/v1/layer/127.0.0.1/{target}");
    for (path, token, status) in [("/v1/mailbox", None, 200), (&*layer, Some(tls.token()), 200), (&*layer, None, 403)] {
        let mut request =
            http::Request::builder().method("CONNECT").uri(at(path)).header("sec-websocket-version", "13");
        if let Some(token) = token {
            request = request.header("x-relay-token", token);
        }
        let mut request = request.body(()).unwrap();
        request.extensions_mut().insert(h2::ext::Protocol::from_static("websocket"));
        let mut ready = sender.clone().ready().await.unwrap();
        let (response, _send) = ready.send_request(request, false).unwrap();
        let response = tokio::time::timeout(LIMIT, response).await.expect("an answer in time").unwrap();
        assert_eq!(response.status().as_u16(), status, "{path}");
    }
    assert!(tls.said("upgrade layer") >= 1, "{:?}", tls.events());
}
