//! The reverse road carries concurrent sessions through backpressure, pair
//! renewals and planned stops. These tests run both the node and the operator.

mod reverse_harness;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_relay::pair::Pair;
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, OperatorConfig, OperatorLimits, operator};
use pod_relay::reverse::{Outcome, SessionId, Settings, Wire};
use pod_tls::Trust;
use reverse_harness::{LIMIT, Role, context, next_text, pattern};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::sync::oneshot;

const MIB: usize = 1 << 20;
/// The most bytes of an echoed session in flight at once: under each bound
/// of the road (the operator's 1 MiB before the node is ready, the node's
/// queue for its local side, the role's backpressure), as the layer's window
/// keeps a session under them, so that a slow host meets none of them; each
/// bound has its own test.
const WINDOW: usize = 256 * 1024;

/// Each session echoes what it takes; with `flood`, the first one opened
/// sends `flood` bytes as fast as the node takes them, and reads nothing.
struct Local {
    opened: AtomicUsize,
    flood: Option<usize>,
}

impl Handler for Local {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        let first = self.opened.fetch_add(1, Ordering::SeqCst) == 0;
        let flood = self.flood.filter(|_| first);
        Box::pin(async move {
            let (ours, theirs) = tokio::io::duplex(256 * 1024);
            tokio::spawn(async move {
                let (mut r, mut w) = tokio::io::split(theirs);
                match flood {
                    // One chunk, repeated: a pattern of `len` bytes costs
                    // more than the bound of the test under an emulator.
                    Some(len) => {
                        let chunk = pattern(64 * 1024, 9);
                        for _ in 0..len / chunk.len() {
                            if w.write_all(&chunk).await.is_err() {
                                return;
                            }
                        }
                    }
                    None => {
                        let _ = tokio::io::copy(&mut r, &mut w).await;
                    }
                }
            });
            Ok(ours)
        })
    }
}

/// `pod-relay`'s node for `pair`, on the plain wire, until `stop`. It does
/// not renew its pair.
async fn node(pair: Pair, handler: Local, stop: oneshot::Receiver<()>) -> (Exit, Pair) {
    node_with(pair, handler, Settings { renew: false, ..Settings::default() }, stop).await
}

/// [`node`] with `settings`.
async fn node_with(pair: Pair, handler: Local, settings: Settings, stop: oneshot::Receiver<()>) -> (Exit, Pair) {
    let (trust, ctx) = (Trust::Default, context());
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings,
        repair: None,
        wire: Wire::PlainLoopback,
        say: None,
    };
    let exit = reverse::run(&mut config, Arc::new(handler), async {
        let _ = stop.await;
    })
    .await;
    (exit, config.pair)
}

/// `pod-relay`'s operator on `name`. With no `pace`, `sent` goes up and the
/// same count comes back, then the input ends; with a `pace`, nothing goes
/// up, the input stays open, and 16 KiB is read at a time with a pause after
/// each read, until the relay says the backpressure. Its outcome, and what came back.
async fn operate(role: &Role, name: &str, token: &str, sent: Vec<u8>, pace: Option<Duration>) -> (Outcome, Vec<u8>) {
    let ctx = context();
    let config = OperatorConfig {
        relay: &role.relay,
        name,
        connect_token: token,
        trust: &Trust::Default,
        ctx: &ctx,
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::PlainLoopback,
    };
    let (app, leg) = tokio::io::duplex(64 * 1024);
    let (mut r, mut w) = tokio::io::split(app);
    let carry = async {
        let mut got = Vec::new();
        let mut buf = vec![0u8; 16 * 1024];
        match pace {
            // The slow reader keeps a count, not the bytes.
            Some(pause) => loop {
                match r.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.resize(got.len() + n, 0),
                }
                // Once the relay ended the session, its Close waits behind
                // the bytes: the relay lets the connection go after 5 s.
                if !role.said("reverse backpressure") {
                    tokio::time::sleep(pause).await;
                }
            },
            // An echoed session keeps WINDOW at most in flight.
            None => {
                let mut at = 0;
                while got.len() < sent.len() {
                    let room = at < sent.len() && at - got.len() < WINDOW;
                    let piece = &sent[at..(at + 16 * 1024).min(sent.len())];
                    tokio::select! {
                        written = w.write(piece), if room => match written {
                            Ok(n) => at += n,
                            Err(_) => break,
                        },
                        read = r.read(&mut buf) => match read {
                            Ok(0) | Err(_) => break,
                            Ok(n) => got.extend_from_slice(&buf[..n]),
                        },
                    }
                }
            }
        }
        // The end of the input ends an echoed session.
        let _ = w.shutdown().await;
        got
    };
    let (outcome, got) = tokio::join!(operator::run(&config, leg), carry);
    (outcome.expect("the operator's socket"), got)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_carry_their_bytes_whole_through_the_role() {
    let role = Role::start().await;
    let pair = role.pair();
    let (name, token) = (pair.name.clone(), pair.connect_token().to_string());
    let (stop, stopped) = oneshot::channel();
    let test = async {
        role.until_said("reverse node").await;
        let (a, b) = tokio::join!(
            operate(&role, &name, &token, pattern(2 * MIB, 1), None),
            operate(&role, &name, &token, pattern(2 * MIB, 2), None),
        );
        let _ = stop.send(());
        (a, b)
    };
    let (((a, got_a), (b, got_b)), (exit, _)) = tokio::time::timeout(4 * LIMIT, async {
        tokio::join!(test, node(pair, Local { opened: 0.into(), flood: None }, stopped))
    })
    .await
    .expect("in time");
    assert_eq!(Sha256::digest(&got_a), Sha256::digest(pattern(2 * MIB, 1)), "session a: {a:?}");
    assert_eq!(Sha256::digest(&got_b), Sha256::digest(pattern(2 * MIB, 2)), "session b: {b:?}");
    assert!(a.is_success() && b.is_success(), "{a:?} {b:?}");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    assert!(!role.said("reverse node closed"), "{:?}", role.events.lock().unwrap());
    // Each line of the node and of the two sessions names its client and
    // its pair.
    let named = [("client", "127.0.0.1"), ("pair", name.as_str())];
    role.assert_named("reverse node", &named);
    role.assert_named("reverse open", &named);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_slow_operator_meets_the_bound_and_the_nodes_other_session_goes_on() {
    let role = Role::start().await;
    let pair = role.pair();
    let (name, token) = (pair.name.clone(), pair.connect_token().to_string());
    let (stop, stopped) = oneshot::channel();
    let test = async {
        role.until_said("reverse node").await;
        // The first session floods 48 MiB to an operator that reads 16 KiB
        // each 5 ms, about 3 MiB/s: more than 8 MiB wait at the role.
        // In an emulator the flood is slower than that: the operator reads
        // ten times slower there, so that the bytes still wait.
        let pause = Duration::from_millis(if pod_testkit::host::emulated() { 50 } else { 5 });
        let slow = operate(&role, &name, &token, Vec::new(), Some(pause));
        let slow = tokio::time::timeout(pod_testkit::host::scaled(2 * LIMIT), slow);
        let (slow, ()) = tokio::join!(slow, role.until_said("reverse backpressure"));
        // The node's socket carried it all: a second session goes through.
        let other = operate(&role, &name, &token, pattern(MIB, 3), None).await;
        let _ = stop.send(());
        (slow, other)
    };
    let local = Local { opened: 0.into(), flood: Some(48 * MIB) };
    let ((slow, (other, got)), (exit, _)) = tokio::time::timeout(pod_testkit::host::scaled(4 * LIMIT), async {
        tokio::join!(test, node(pair, local, stopped))
    })
    .await
    .expect("in time");
    let (slow, _) = slow.expect("the slow session ends, as the contract's bound ends it");
    assert!(
        matches!(&slow, Outcome::Ended { code: 1011, reason } if reason == "relay backpressure"),
        "the slow operator: {slow:?}"
    );
    assert_eq!(Sha256::digest(&got), Sha256::digest(pattern(MIB, 3)), "the other session: {other:?}");
    assert!(other.is_success(), "{other:?}");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    assert!(!role.said("reverse node closed"), "no 1003 for the node: {:?}", role.events.lock().unwrap());
}

/// PodUtils/podssh@T-592: the pair's owner renews it by its stop token, or its
/// node by the node token, and each token
/// holds past the end that it had, on the role's wall clock, which a paused
/// clock of tokio does not move: so the pair is one made 72 h less 3 s
/// before. The node's socket and a stream that runs hear nothing of the
/// renewal and are not ended at the
/// old end; the status names the new one; an operator's session opens after
/// it. The connect token gets the 403 of each failed authentication, and a GET
/// the 405 of a POST.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_renewal_by_the_stop_or_the_node_token_extends_the_pair_and_keeps_its_tokens() {
    let role = Role::start().await;
    let (lifetime, now) = (pod_relay_core::ssh::pairs::LIFETIME_MS, pod_relay_serve::ssh::now_ms());
    let pair = role.pair_made_at(now + 3_000 - lifetime);
    let (name, connect) = (pair.name.clone(), pair.connect_token().to_string());
    let (node_token, stop_token) = (pair.node_token().to_string(), pair.stop_token().to_string());
    let path = format!("/v1/renew/{name}");
    let (stop, stopped) = oneshot::channel();
    let test = async {
        role.until_said("reverse node").await;
        let (status, body) = role.http("POST", &path, Some(&connect)).await;
        assert_eq!((status, body.trim_end()), (403, "reverse: forbidden"), "the connect token renews nothing");
        assert_eq!(role.http("GET", &path, Some(stop_token.as_str())).await.0, 405, "a renewal is a POST");
        let renewals = async {
            role.until_said("reverse open").await;
            let by_node = role.http("POST", &path, Some(node_token.as_str())).await;
            let by_stop = role.http("POST", &path, Some(stop_token.as_str())).await;
            for (token, (status, body)) in [("node", &by_node), ("stop", &by_stop)] {
                assert_eq!(*status, 200, "the {token} token: {body}");
                let answer: serde_json::Value = serde_json::from_str(body).unwrap();
                assert_eq!(answer["name"], name.as_str(), "the {token} token: {body}");
            }
            assert!(expires(&by_stop.1) >= expires(&by_node.1), "never earlier: {by_node:?} {by_stop:?}");
            // Past the old end.
            tokio::time::sleep(Duration::from_secs(4)).await;
            // The node can renew again before the status request.
            let (status, body) = role.http("POST", &path, Some(node_token.as_str())).await;
            assert_eq!(status, 200);
            assert!(expires(&body) > expires(&by_stop.1));
            (status, body)
        };
        let (held, held_end) = tokio::io::duplex(64 * 1024);
        let (renewed, stream) = tokio::join!(renewals, across(&role, &name, &connect, held, held_end));
        assert_eq!(stream, "a stream that runs", "the stream across the renewals");
        let status = role.http("GET", &format!("/v1/status/{name}"), Some(connect.as_str())).await;
        let session = operate(&role, &name, &connect, pattern(64 * 1024, 5), None).await;
        let _ = stop.send(());
        (renewed, status, session)
    };
    let ((renewed, (status, body), (outcome, got)), (exit, _)) = tokio::time::timeout(2 * LIMIT, async {
        tokio::join!(test, node(pair, Local { opened: 0.into(), flood: None }, stopped))
    })
    .await
    .expect("in time");
    assert_eq!(renewed.0, 200, "{}", renewed.1);
    let until = expires(&renewed.1);
    assert!(until >= now + lifetime, "72 h from the renewal: {}", renewed.1);
    role.assert_named("reverse renew", &[("client", "127.0.0.1"), ("pair", name.as_str())]);
    assert!(!role.said("reverse expired"), "the role ended the renewed pair at its old end");
    assert_eq!(status, 200, "the connect token past the old end: {body}");
    let presence: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(presence["online"].as_bool(), Some(true), "{body}");
    assert!(presence["expires"].as_u64().is_some_and(|end| end >= until), "{body}");
    assert_eq!(Sha256::digest(&got), Sha256::digest(pattern(64 * 1024, 5)), "{outcome:?}");
    assert!(outcome.is_success(), "{outcome:?}");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// The `expires` of an answer of the road.
fn expires(body: &str) -> u64 {
    let answer: serde_json::Value = serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"));
    answer["expires"].as_u64().unwrap_or_else(|| panic!("no end: {body}"))
}

/// One session that is open for 5 s: the first half of its text goes at its
/// start, and the second half at its end. The echo of the whole.
async fn across(role: &Role, name: &str, token: &str, app: DuplexStream, leg: DuplexStream) -> String {
    let ctx = context();
    let config = OperatorConfig {
        relay: &role.relay,
        name,
        connect_token: token,
        trust: &Trust::Default,
        ctx: &ctx,
        timeout: LIMIT,
        limits: OperatorLimits::default(),
        wire: Wire::PlainLoopback,
    };
    let (mut r, mut w) = tokio::io::split(app);
    let carry = async {
        let mut got = [0u8; 18];
        w.write_all(b"a stream ").await.unwrap();
        r.read_exact(&mut got[..9]).await.unwrap();
        tokio::time::sleep(Duration::from_secs(5)).await;
        w.write_all(b"that runs").await.unwrap();
        r.read_exact(&mut got[9..]).await.unwrap();
        w.shutdown().await.unwrap();
        String::from_utf8_lossy(&got).into_owned()
    };
    let (outcome, got) = tokio::join!(operator::run(&config, leg), carry);
    assert!(outcome.expect("the operator's socket").is_success());
    got
}

/// A pair that ended is renewed by none of its tokens: a stopped one, whose
/// node token hears of the stop, and one whose time passed.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_pair_that_ended_is_renewed_by_no_token() {
    let role = Role::start().await;
    let (lifetime, now) = (pod_relay_core::ssh::pairs::LIFETIME_MS, pod_relay_serve::ssh::now_ms());
    let stopped = role.pair();
    let stop = format!("/v1/stop/{}", stopped.name);
    assert_eq!(role.http("POST", &stop, Some(stopped.stop_token())).await.0, 200);
    for (pair, to_node) in [(stopped, "pair stopped"), (role.pair_made_at(now - lifetime), "forbidden")] {
        let path = format!("/v1/renew/{}", pair.name);
        for token in [pair.node_token(), pair.stop_token(), pair.connect_token()] {
            let said = if token == pair.node_token() { to_node } else { "forbidden" };
            let (status, body) = role.http("POST", &path, Some(token)).await;
            assert_eq!((status, body.trim_end()), (403, format!("reverse: {said}").as_str()));
        }
    }
    assert!(!role.said("reverse renew"), "{:?}", role.events.lock().unwrap());
}

/// A node whose pair is past the half of its life renews it by itself while
/// it runs, and writes the new end into the file of the pair, whose tokens
/// stay; its caller gets the pair with the new end.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_renews_its_pair_by_itself_and_keeps_the_new_end_in_its_file() {
    let role = Role::start().await;
    let (lifetime, now) = (pod_relay_core::ssh::pairs::LIFETIME_MS, pod_relay_serve::ssh::now_ms());
    // 20 s left: the random wait is 2 s at most.
    let pair = role.pair_made_at(now + 20_000 - lifetime);
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-renew-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    pod_relay::cache::private_dir(&dir).unwrap();
    let file = pod_relay::pair::store_in_first(std::slice::from_ref(&dir), "lab", &pair).unwrap();
    let (stop, stopped) = oneshot::channel();
    let test = async {
        role.until_said("reverse renew").await;
        // The node writes the file once it read the answer.
        let deadline = std::time::Instant::now() + LIMIT;
        let kept = loop {
            let kept = pod_relay::pair::read_file(&file).unwrap();
            if kept.expires_ms > pair.expires_ms {
                break kept;
            }
            assert!(std::time::Instant::now() < deadline, "the file has the old end");
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let _ = stop.send(());
        kept
    };
    let settings = Settings { pair_file: Some(file.clone()), ..Settings::default() };
    let own = pair.with_expiry(pair.expires_ms);
    let node = node_with(own, Local { opened: 0.into(), flood: None }, settings, stopped);
    let (kept, (exit, ended)) =
        tokio::time::timeout(2 * LIMIT, async { tokio::join!(test, node) }).await.expect("in time");
    assert!(kept.expires_ms as u64 >= now + lifetime, "72 h from the renewal");
    assert_eq!(kept.node_token(), pair.node_token());
    assert_eq!(kept.connect_token(), pair.connect_token());
    assert_eq!(kept.stop_token(), pair.stop_token());
    assert_eq!(ended.expires_ms, kept.expires_ms, "the pair that the caller gets back");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn after_a_planned_stops_1012_the_node_joins_its_pair_again() {
    let role = Role::start().await;
    let pair = role.pair();
    let (stop, stopped) = oneshot::channel();
    let test = async {
        role.until_said("reverse node").await;
        assert!(role.ssh.pairs.restart(Duration::from_secs(5)).await, "each Close went out, and was answered");
        // The node connects again to the pair it holds: at once, or after
        // its backoff when the stop's `503` met it .
        let deadline = std::time::Instant::now() + LIMIT;
        while role.lines("reverse node").len() < 2 {
            assert!(std::time::Instant::now() < deadline, "{:?}", role.events.lock().unwrap());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let _ = stop.send(());
    };
    let ((), (exit, _)) = tokio::time::timeout(2 * LIMIT, async {
        tokio::join!(test, node(pair, Local { opened: 0.into(), flood: None }, stopped))
    })
    .await
    .expect("in time");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// PodUtils/podssh@T-1140: a node's `close {id}` closes the operator's leg
/// (1000), and the node hears `close {id}` back, as from the default relay
/// once the leg closed; a conformance waits for it.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_nodes_close_of_a_session_comes_back_to_it() {
    let role = Role::start().await;
    let pair = role.pair();
    let node = role.socket(&format!("/v1/node/{}", pair.name), pair.node_token()).await.expect("the node's socket");
    assert_eq!(next_text(&node).await["type"], "hello");
    for (kind, reason, code) in [
        ("close", None, 1000),
        ("close", Some("the node is upgrading"), 1011),
        ("reject", Some("the node's local side does not read"), 1011),
    ] {
        let leg = role.socket(&format!("/v1/connect/{}", pair.name), pair.connect_token()).await.expect("a leg");
        let open = next_text(&node).await;
        assert_eq!(open["type"], "open", "{open}");
        let id = open["id"].as_str().expect("an open with its id").to_string();
        node.send_text(&format!(r#"{{"type":"ready","id":"{id}"}}"#)).await.unwrap();
        let ready = reverse_harness::next(&leg).await.expect("ready in time");
        assert_eq!(ready.0, pod_ws::frame::OPCODE_TEXT, "the operator's ready");
        node.send_text(&serde_json::json!({"type": kind, "id": id, "reason": reason}).to_string()).await.unwrap();
        assert_eq!(reverse_harness::closed(&leg).await, (Some(code), reason.unwrap_or(kind).into()));
        let told = next_text(&node).await;
        assert_eq!((told["type"].as_str(), told["id"].as_str()), (Some("close"), Some(id.as_str())), "{told}");
    }
}

/// Longer than the 2 s for which the relay once knew a closed session.
#[tokio::test]
async fn a_frame_that_comes_late_for_a_closed_session_ends_no_other_one() {
    pod_testkit::need_loopback!();
    let role = Role::start().await;
    let pair = role.pair();
    let node = role.socket(&format!("/v1/node/{}", pair.name), pair.node_token()).await.expect("the node's socket");
    assert_eq!(next_text(&node).await["type"], "hello");
    let (mut legs, mut ids) = (Vec::new(), Vec::new());
    for _ in 0..2 {
        let leg = role.socket(&format!("/v1/connect/{}", pair.name), pair.connect_token()).await.expect("a leg");
        let id = next_text(&node).await["id"].as_str().expect("an open with its id").to_string();
        node.send_text(&format!(r#"{{"type":"ready","id":"{id}"}}"#)).await.unwrap();
        assert_eq!(next_text(&leg).await["type"], "ready");
        legs.push(leg);
        ids.push(id);
    }
    legs[0].send_close(1000, "").await.unwrap();
    assert_eq!(next_text(&node).await["type"], "close");
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    for id in &ids {
        node.send_binary(format!("{id}late").as_bytes()).await.unwrap();
    }
    assert_eq!(reverse_harness::next(&legs[1]).await, Some((pod_ws::frame::OPCODE_BINARY, b"late".to_vec())));
}
#[tokio::test]
async fn renewal_help_and_refusals() {
    pod_testkit::need_loopback!();
    let role = Role::start().await;
    let pair = role.pair();
    for name in [&*pair.name, "absent"] {
        let path = format!("/v1/renew/{name}");
        let (status, body) = role.http_body("POST", &path, None, pair.node_token()).await;
        assert_eq!(status, 403);
        assert!(body.contains("no token") && body.contains("X-Relay-Token") && body.contains("?token="), "{body}");
        let (status, body) = role.http("POST", &path, Some(pair.connect_token())).await;
        assert_eq!((status, body.trim_end()), (403, "reverse: forbidden"));
    }
    let query = format!("/v1/renew/{}?token={}", pair.name, pair.stop_token());
    assert_eq!(role.http("POST", &query, None).await.0, 200);
    let doc = include_str!("../../pod-relay-core/vectors/docs/ssh-worker.llms.txt");
    let line =
        doc.lines().find(|line| line.starts_with("curl ") && line.contains("/v1/renew/")).expect("renewal example");
    let args = line.strip_prefix("curl -X ").unwrap();
    let (method, args) = args.split_once(" -H \"").unwrap();
    let (header, url) = args.split_once("\" \"").unwrap();
    let header = header.strip_suffix(": $TOKEN").unwrap();
    let path = url.strip_prefix("$RELAY").unwrap().strip_suffix('"').unwrap().replace("$NAME", &pair.name);
    let mut tcp = tokio::net::TcpStream::connect(("127.0.0.1", role.relay.port)).await.unwrap();
    let request = format!(
        "{method} {path} HTTP/1.1\r\nHost: localhost\r\n{header}: {}\r\nConnection: close\r\n\r\n",
        pair.node_token()
    );
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut reply = String::new();
    tokio::time::timeout(LIMIT, tcp.read_to_string(&mut reply)).await.expect("renewal reply in time").unwrap();
    assert!(reply.starts_with("HTTP/1.1 200 "), "renewal failed");
}
