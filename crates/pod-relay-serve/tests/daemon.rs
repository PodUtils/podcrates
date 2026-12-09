//! The daemon on the loopback with one certificate of two names: a client
//! of DERP (this workspace's) and two clients of iroh (iroh-relay's own,
//! each with a token) pass through the one TLS listener; `/health` names
//! each road and counts what each carried; the forward road of the ssh
//! contract mints a token and carries a target, its reverse road refuses a
//! node with no token; `/relays.json` and `/derpmap.json` have the shape of
//! the relay of each name; STUN answers on its socket; the cap closes a
//! connection past it; over the memory ceiling, a new session gets the close
//! 1013; a planned stop tells each road's client; two clients of iroh's
//! version 3 meet at a name of the certificate.

mod common;

use std::sync::Arc;
use std::sync::atomic::Ordering;

use common::{LIMIT, NAMES, Running, daemon, events, iroh_token};
use iroh::{EndpointId, RelayUrl, SecretKey};
use iroh_relay::client::{Client, ClientBuilder};
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::relay::{ClientToRelayMsg, Datagrams, RelayToClientMsg};
use n0_future::{SinkExt, StreamExt};
use pod_core::entropy::OsEntropy;
use pod_derp::conn::Setup;
use pod_derp::server::Admission;
use pod_derp::{Conn, Key, Names, Secret, Server};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn nodekey(key: &Key) -> String {
    format!("nodekey:{}\n", key.hex())
}

/// A file of the node keys of `secrets`, in a new directory of the test.
fn keys_file(tag: &str, secrets: &[&Secret]) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("pod-relay-serve-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("keys");
    std::fs::write(&file, secrets.iter().map(|s| nodekey(&s.public())).collect::<String>()).unwrap();
    file
}

/// A DERP client of `secret` through the daemon, with the server name
/// `derp.test`.
async fn derp_client(running: &Running, secret: Secret, serves: bool) -> Conn {
    let tls = running.connect(NAMES[0]).await;
    let setup = Setup { secret: Arc::new(secret), serves, events: events(), names: Names::default() };
    let server = Server::new(NAMES[0], running.at.port()).unwrap();
    tokio::time::timeout(LIMIT, Conn::start(server, Box::new(tls), setup)).await.unwrap().expect("a DERP login")
}

/// An iroh client of the key of `seed` through the daemon, with `token`.
async fn iroh_client(running: &Running, seed: u8, token: &str) -> Result<Client, String> {
    iroh_client_at(running, "127.0.0.1", seed, token, ProtocolVersion::OLDEST).await
}

/// An iroh client that dials `host` on the daemon's port, with the versions
/// from `min` on.
async fn iroh_client_at(
    running: &Running,
    host: &str,
    seed: u8,
    token: &str,
    min: ProtocolVersion,
) -> Result<Client, String> {
    let url: RelayUrl = format!("https://{host}:{}", running.at.port()).parse().unwrap();
    let dns = iroh_dns::dns::DnsResolver::custom(common::Loopback);
    let builder = ClientBuilder::new(url, SecretKey::from_bytes(&[seed; 32]), dns).min_protocol_version(min);
    let builder = builder.tls_client_config(running.client_config()).auth_token(token);
    tokio::time::timeout(LIMIT, builder.connect()).await.unwrap().map_err(|e| format!("{e:#}"))
}

/// Send from `from` to `to` each 50 ms until `to` reads a datagram of
/// `from`: a client may not be in the registry when its handshake ends.
async fn reach(from: &mut Client, to: &mut Client, to_id: EndpointId, from_id: EndpointId) {
    let deadline = tokio::time::Instant::now() + LIMIT;
    loop {
        let datagram = ClientToRelayMsg::Datagrams { dst_endpoint_id: to_id, datagrams: Datagrams::from(&b"hi"[..]) };
        from.send(datagram).await.expect("the relay takes a datagram");
        if let Ok(got) = tokio::time::timeout(std::time::Duration::from_millis(50), to.next()).await {
            match got {
                Some(Ok(RelayToClientMsg::Datagrams { remote_endpoint_id, .. })) if remote_endpoint_id == from_id => {
                    return;
                }
                Some(Ok(_)) => {}
                other => panic!("the relay ended the client: {other:?}"),
            }
        }
        assert!(tokio::time::Instant::now() < deadline, "the datagram never came through the daemon");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_derp_client_and_two_iroh_clients_pass_through_one_listener() {
    let (node, client) = (Secret::from_bytes([1; 32]), Secret::from_bytes([2; 32]));
    let running = daemon(Admission::File(keys_file("roads", &[&node, &client])), 64).await;

    let node_key = node.public();
    let node = derp_client(&running, node, true).await;
    let client = derp_client(&running, client, false).await;
    let mut link = client.open_link(node_key, &mut OsEntropy).unwrap();
    let accepting = async { tokio::time::timeout(LIMIT, node.accept()).await.unwrap().expect("a link") };
    let (mut far, opened) = tokio::join!(accepting, tokio::time::timeout(LIMIT, link.opened()));
    opened.unwrap().unwrap();
    link.write_all(b"through the daemon").await.unwrap();
    let mut got = [0u8; 18];
    tokio::time::timeout(LIMIT, far.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"through the daemon");

    let token = iroh_token();
    let mut a = iroh_client(&running, 7, &token).await.expect("a client with a token");
    let mut b = iroh_client(&running, 8, &token).await.expect("a client with a token");
    let (a_id, b_id) = (SecretKey::from_bytes(&[7; 32]).public(), SecretKey::from_bytes(&[8; 32]).public());
    reach(&mut a, &mut b, b_id, a_id).await;
    let Err(refused) = iroh_client(&running, 9, "ephm1.1.iroh.00").await else { panic!("no refusal") };
    assert!(refused.contains("401"), "{refused}");

    let health = running.get(NAMES[1], "/health").await;
    assert!(health.starts_with("HTTP/1.1 200 OK\r\n"), "{health}");
    let body = health.split("\r\n\r\n").nth(1).unwrap();
    let doc: serde_json::Value = serde_json::from_str(body).unwrap();
    let roads = serde_json::json!({"forward": true, "derp": true, "iroh": true, "reverse": true, "mailbox": true});
    assert_eq!(doc["roads"], roads, "{doc}");
    assert_eq!(doc["reverse"]["enabled"], true, "{doc}");
    assert_eq!(doc["ok"], true);
    assert_eq!(doc["derp_clients"], 2);
    // What each road carried and dropped since the start.
    let derp = &doc["derp"];
    assert_eq!((derp["links"].as_u64(), derp["accepted"].as_u64()), (Some(2), Some(2)), "{derp}");
    assert!(derp["forwarded"].as_u64().is_some_and(|n| n > 0) && derp["dropped"]["queue_full"].is_u64(), "{derp}");
    let iroh = &doc["iroh"];
    assert!(iroh["datagrams_received"].as_u64().is_some_and(|n| n > 0), "{iroh}");
    assert!(iroh["datagrams_dropped"].is_u64() && iroh["datagrams_sent"].as_u64().is_some_and(|n| n > 0), "{iroh}");
    for relay in pod_relay_core::middleware::Relay::ALL {
        let judged = pod_relay_core::middleware::judge(200, body.as_bytes(), relay);
        assert!(judged.is_ok(), "{relay:?}: {judged:?}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_name_serves_each_road_and_the_documents_of_its_relay() {
    let running = daemon(Admission::Open, 64).await;
    for name in NAMES {
        assert!(running.get(name, "/health").await.starts_with("HTTP/1.1 200 OK\r\n"), "{name}");
        assert!(running.get(name, "/derp/probe").await.starts_with("HTTP/1.1 200 OK\r\n"), "{name}");
        assert!(running.get(name, "/ping").await.starts_with("HTTP/1.1 200 OK\r\n"), "{name}");
        assert!(running.get(name, "/generate_204").await.starts_with("HTTP/1.1 204 No Content\r\n"), "{name}");
    }
    let trace = running.get(NAMES[0], "/trace").await;
    assert!(trace.starts_with("HTTP/1.1 200 OK\r\n") && trace.contains("\"relay\""), "{trace}");
    let relays = running.get(NAMES[0], "/relays.json").await;
    let doc: serde_json::Value = serde_json::from_str(relays.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!((doc["pool"][0]["host"].as_str(), doc["meet"]["derp"].as_str()), (Some(NAMES[0]), Some(NAMES[0])));
    // The caps of the daemon's budget: 64 in all, none of an address.
    let limits = &doc["limits"];
    assert_eq!((&limits["max_connections"], &limits["max_connections_per_address"]), (&64.into(), &0.into()));
    // The documents of the relay of each name: a label `iroh` names the
    // iroh relay, a name of no relay the first one on, the ssh relay.
    let iroh = running.get(NAMES[1], "/llms-full.txt").await;
    assert!(iroh.starts_with("HTTP/1.1 200 OK\r\n") && iroh.contains("# iroh.test: "), "{iroh}");
    assert!(iroh.contains("7842"), "the port of QUIC address discovery: {iroh}");
    let ssh = running.get(NAMES[0], "/llms.txt").await;
    assert!(ssh.contains("# derp.test documentation index") && ssh.contains("ssh relay"), "{ssh}");
    // `/relays.json` of the iroh relay at its name; `/derpmap.json` sends
    // a name of the ts relay to the Worker's map, and another name gets 404.
    let relays = running.get(NAMES[1], "/relays.json").await;
    let doc: serde_json::Value = serde_json::from_str(relays.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(
        (doc["service"].as_str(), doc["hosts"][0]["url"].as_str()),
        (Some("iroh-relay"), Some("https://iroh.test"))
    );
    assert_eq!(doc["token"]["mint"], "https://iroh.test/v1/mint", "the ssh road mints the iroh scope here");
    let ts = "mw-lax-1.ts.relay.ajam.dev";
    let asked = |path: &str| format!("GET {path} HTTP/1.1\r\nHost: {ts}\r\n\r\n");
    let relays = running.ask(NAMES[0], &asked("/relays.json")).await;
    let doc: serde_json::Value = serde_json::from_str(relays.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(doc["service"], "tailscale-relay", "{doc}");
    assert_eq!(doc["hosts"][0]["url"], format!("wss://{ts}/derp"));
    let map = running.ask(NAMES[0], &asked("/derpmap.json")).await;
    assert!(map.starts_with("HTTP/1.1 302 Found\r\n"), "{map}");
    assert!(map.contains("\r\nLocation: https://tcp.ts.relay.ajam.dev/derpmap.json\r\n"), "{map}");
    let map = running.get(NAMES[0], "/derpmap.json").await;
    assert!(map.starts_with("HTTP/1.1 404 ") && map.contains("the ts relay's"), "{map}");
    let node = running.get(NAMES[0], "/v1/node/p-a").await;
    assert!(node.starts_with("HTTP/1.1 403 ") && node.contains("reverse: forbidden"), "{node}");
    let health = running.get(NAMES[0], "/health").await;
    assert!(health.contains("\"forward\":true"), "{health}");
    assert!(running.get(NAMES[0], "/nothing").await.starts_with("HTTP/1.1 404 "));
}

#[tokio::test]
async fn stun_answers_on_the_caller_s_socket() {
    let socket = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    let at = socket.local_addr().unwrap();
    let task = pod_relay_serve::udp::stun(socket, pod_turn::stun::Rates::default()).unwrap();
    let client = tokio::net::UdpSocket::bind("127.0.0.1:0").await.unwrap();
    let id = [5u8; 12];
    client.send_to(&pod_turn::stun::binding_request(&id), at).await.unwrap();
    let mut buffer = [0u8; 256];
    let (n, _) = tokio::time::timeout(LIMIT, client.recv_from(&mut buffer)).await.unwrap().unwrap();
    let read = pod_turn::stun::decode(&buffer[..n]).unwrap();
    assert_eq!((read.kind, read.id), (pod_turn::stun::BINDING_SUCCESS, id));
    assert_eq!(read.mapped().unwrap().unwrap(), client.local_addr().unwrap());
    task.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_cap_closes_a_connection_past_it_before_its_tls() {
    let running = daemon(Admission::Open, 2).await;
    let first = tokio::net::TcpStream::connect(running.at).await.unwrap();
    let second = tokio::net::TcpStream::connect(running.at).await.unwrap();
    let wait = tokio::time::Instant::now() + LIMIT;
    while running.daemon.budget().open() < 2 {
        assert!(tokio::time::Instant::now() < wait, "the daemon never took two connections");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let mut third = tokio::net::TcpStream::connect(running.at).await.unwrap();
    let mut byte = [0u8; 1];
    let read = tokio::time::timeout(LIMIT, third.read(&mut byte)).await.expect("the daemon closes it at once");
    assert!(matches!(read, Ok(0) | Err(_)), "{read:?}");
    assert_eq!(running.daemon.budget().refused(), 1);
    drop((first, second));
    let wait = tokio::time::Instant::now() + LIMIT;
    while running.daemon.budget().open() > 0 {
        assert!(tokio::time::Instant::now() < wait, "the slots never came back");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    let health = running.get(NAMES[0], "/health").await;
    assert!(health.contains("\"refused\":1"), "{health}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn over_the_memory_ceiling_a_new_session_gets_1013_and_health_is_not_ok() {
    let running = daemon(Admission::Open, 64).await;
    running.memory.store(1000, Ordering::SeqCst);
    let upgrade = "GET /derp HTTP/1.1\r\nHost: derp.test\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\
                   Sec-WebSocket-Protocol: derp\r\n\r\n";
    let answer = running.ask_bytes(NAMES[0], upgrade).await;
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n").expect("a head") + 4;
    let (head, frame) = (String::from_utf8_lossy(&answer[..end]), &answer[end..]);
    assert!(head.starts_with("HTTP/1.1 101 ") && head.contains("Sec-WebSocket-Protocol: derp"), "{head}");
    assert_eq!(frame[0], 0x88, "a close frame: {frame:?}");
    assert_eq!(u16::from_be_bytes([frame[2], frame[3]]), pod_relay_serve::budget::OVER_CODE);
    let raw = running
        .ask(NAMES[0], "GET /derp HTTP/1.1\r\nHost: derp.test\r\nUpgrade: DERP\r\nConnection: Upgrade\r\n\r\n")
        .await;
    assert!(raw.starts_with("HTTP/1.1 503 "), "{raw}");
    let health = running.get(NAMES[0], "/health").await;
    assert!(health.contains("\"ok\":false"), "{health}");
    assert_eq!(running.daemon.budget().over_refused(), 2);
    running.memory.store(0, Ordering::SeqCst);
    assert!(running.get(NAMES[0], "/health").await.contains("\"ok\":true"));
}

/// The forward road through the TLS listener: a mint, then an upgrade of
/// `/connect/` with the minted token, and the target's first bytes in a
/// binary frame; a request with no token gets 403.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_forward_road_mints_a_token_and_carries_a_target() {
    let running = daemon(Admission::Open, 64).await;
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = target.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut tcp, _) = target.accept().await.unwrap();
        tcp.write_all(b"SSH-2.0-tls\r\n").await.unwrap();
        let mut sink = [0u8; 64];
        while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    let mint = "POST /v1/mint HTTP/1.1\r\nHost: derp.test\r\nContent-Length: 2\r\n\r\n{}";
    let minted = running.ask(NAMES[0], mint).await;
    let body = minted.split_once("\r\n\r\n").expect("a head").1;
    let doc: serde_json::Value = serde_json::from_str(body).expect("JSON");
    let token = doc["token"].as_str().expect("a token");
    let refused = running.get(NAMES[0], &format!("/connect/127.0.0.1/{port}")).await;
    assert!(refused.starts_with("HTTP/1.1 403 "), "{refused}");
    // The resumable layer is the same road's: a GET with a token and no
    // upgrade gets its `426`.
    let layer = format!("GET /v1/layer/127.0.0.1/{port} HTTP/1.1\r\nHost: derp.test\r\nX-Relay-Token: {token}\r\n\r\n");
    let asked = running.ask(NAMES[0], &layer).await;
    assert!(asked.starts_with("HTTP/1.1 426 "), "{asked}");
    let upgrade = format!(
        "GET /connect/127.0.0.1/{port} HTTP/1.1\r\nHost: derp.test\r\nX-Relay-Token: {token}\r\n\
         Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    let mut tls = running.connect(NAMES[0]).await;
    tls.write_all(upgrade.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut chunk = [0u8; 1024];
    while !got.ends_with(b"SSH-2.0-tls\r\n") {
        let n = tokio::time::timeout(LIMIT, tls.read(&mut chunk)).await.unwrap().unwrap();
        assert!(n > 0, "the end before the target's bytes: {}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&got);
    assert!(text.starts_with("HTTP/1.1 101 "), "{text}");
    let end = got.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    assert_eq!(got[end], 0x82, "a binary frame");
}

/// The head and the body of one answer of `tls`, by its `Content-Length`,
/// with the connection left open.
async fn one_answer<S: tokio::io::AsyncRead + Unpin>(tls: &mut S) -> (String, Vec<u8>) {
    let mut got = Vec::new();
    let mut byte = [0u8; 1];
    while !got.ends_with(b"\r\n\r\n") {
        let n = tokio::time::timeout(LIMIT, tls.read(&mut byte)).await.unwrap().unwrap();
        assert!(n > 0, "the end before a head: {}", String::from_utf8_lossy(&got));
        got.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&got).into_owned();
    let length = head.lines().find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:").map(str::to_string));
    let mut body = vec![0u8; length.and_then(|l| l.trim().parse().ok()).unwrap_or(0)];
    tokio::time::timeout(LIMIT, tls.read_exact(&mut body)).await.unwrap().unwrap();
    (head, body)
}

/// A request of another road that comes on a connection that the HTTP road
/// kept goes through the daemon's router: `GET /health` after an open of
/// the HTTP road gets the daemon's `200`, not the ssh road's `501`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_request_of_another_road_on_a_kept_connection_of_the_http_road_takes_its_own_road() {
    let running = daemon(Admission::Open, 64).await;
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = target.local_addr().unwrap().port();
    tokio::spawn(async move {
        let held = target.accept().await;
        std::future::pending::<()>().await;
        drop(held);
    });
    let now = pod_iroh::serve::now_ms();
    let token = pod_relay_core::token::mint(&common::secret(), pod_relay_core::token::Scope::Forward, now, 3_600_000);
    let token = token.unwrap();
    let mut tls = running.connect(NAMES[0]).await;
    let open = format!(
        "POST /v1/http/open/127.0.0.1/{port} HTTP/1.1\r\nHost: derp.test\r\nX-Relay-Token: {token}\r\n\
         Content-Length: 0\r\n\r\n"
    );
    tls.write_all(open.as_bytes()).await.unwrap();
    let (head, body) = one_answer(&mut tls).await;
    assert!(head.starts_with("HTTP/1.1 200 ") && !head.contains("Connection: close"), "{head}");
    let doc: serde_json::Value = serde_json::from_slice(&body).expect("the JSON of the open");
    let (id, key) = (doc["session"].as_str().expect("an id"), doc["key"].as_str().expect("a key"));
    for (request, want) in [
        ("GET /derp/probe HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 "),
        ("GET /health HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 "),
    ] {
        let mut tls = running.connect(NAMES[0]).await;
        tls.write_all(open.as_bytes()).await.unwrap();
        assert!(one_answer(&mut tls).await.0.starts_with("HTTP/1.1 200 "));
        tls.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let _ = tokio::time::timeout(LIMIT, tls.read_to_end(&mut answer)).await.unwrap();
        let answer = String::from_utf8_lossy(&answer);
        assert!(answer.starts_with(want), "{request}: {answer}");
        if request.contains("/health") {
            assert!(answer.contains("\"roads\"") && answer.contains("\"forward\":true"), "{answer}");
        }
    }
    // A request of the road itself goes on with the road on that connection.
    let close = format!(
        "POST /v1/http/s/{id}/close HTTP/1.1\r\nHost: derp.test\r\nX-Session-Key: {key}\r\nContent-Length: 0\r\n\r\n"
    );
    tls.write_all(close.as_bytes()).await.unwrap();
    let (head, _) = one_answer(&mut tls).await;
    assert!(head.starts_with("HTTP/1.1 204 "), "{head}");
}

/// A planned stop of the daemon (`Daemon::stop`, at SIGTERM) closes a
/// session of the forward road through the TLS listener with `1012 relay
/// restarting`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_stop_closes_a_forward_session_with_1012() {
    let running = daemon(Admission::Open, 64).await;
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = target.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (mut tcp, _) = target.accept().await.unwrap();
        tcp.write_all(b"SSH-2.0-stop\r\n").await.unwrap();
        let mut sink = [0u8; 64];
        while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
    });
    let now = pod_iroh::serve::now_ms();
    let token = pod_relay_core::token::mint(&common::secret(), pod_relay_core::token::Scope::Forward, now, 3_600_000);
    let upgrade = format!(
        "GET /connect/127.0.0.1/{port} HTTP/1.1\r\nHost: derp.test\r\nX-Relay-Token: {}\r\n\
         Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n",
        token.unwrap()
    );
    let mut tls = running.connect(NAMES[0]).await;
    tls.write_all(upgrade.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut chunk = [0u8; 1024];
    while !got.ends_with(b"SSH-2.0-stop\r\n") {
        let n = tokio::time::timeout(LIMIT, tls.read(&mut chunk)).await.unwrap().unwrap();
        assert!(n > 0, "the end before the target's bytes");
        got.extend_from_slice(&chunk[..n]);
    }
    // The frames of the road, unmasked and short: the first Close.
    let read_close = async {
        let mut frames = Vec::new();
        loop {
            while frames.len() >= 2 && frames.len() >= 2 + usize::from(frames[1] & 0x7f) {
                let end = 2 + usize::from(frames[1] & 0x7f);
                let frame: Vec<u8> = frames.drain(..end).collect();
                if frame[0] == 0x88 {
                    return frame;
                }
            }
            let n = tokio::time::timeout(LIMIT, tls.read(&mut chunk)).await.unwrap().unwrap();
            assert!(n > 0, "the end before a Close");
            frames.extend_from_slice(&chunk[..n]);
        }
    };
    let (stopped, frame) = tokio::join!(running.daemon.stop(std::time::Duration::from_secs(5)), read_close);
    assert!(stopped, "the session ended within the wait");
    assert_eq!(u16::from_be_bytes([frame[2], frame[3]]), 1012, "{frame:?}");
    assert_eq!(&frame[4..], b"relay restarting");
}

/// A planned stop of the daemon: a DERP client hears DERP's restart frame,
/// an iroh client's session ends, and the stop waits for each.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_stop_tells_a_derp_client_and_ends_an_iroh_client() {
    let running = daemon(Admission::Open, 64).await;
    let derp = derp_client(&running, Secret::from_bytes([3; 32]), false).await;
    let mut iroh = iroh_client(&running, 10, &iroh_token()).await.expect("a client with a token");
    let clients = async {
        let why = tokio::time::timeout(LIMIT, derp.ended()).await.expect("the DERP end in time");
        assert!(why.contains("restarts"), "{why}");
        derp.close();
        while let Some(Ok(_)) = tokio::time::timeout(LIMIT, iroh.next()).await.expect("the iroh end in time") {}
    };
    let (stopped, ()) = tokio::join!(running.daemon.stop(LIMIT), clients);
    assert!(stopped, "each session ended within the wait");
}

/// Two clients of iroh's version 3 dial a name of the certificate and sign
/// its URL, which the road holds as `podrelay serve` gives it, and meet.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clients_of_version_3_meet_at_a_name_of_the_certificate() {
    let running = daemon(Admission::Open, 64).await;
    let token = iroh_token();
    let v3 = ProtocolVersion::V3;
    let mut a = iroh_client_at(&running, NAMES[1], 11, &token, v3).await.expect("a client of v3 at the name");
    let mut b = iroh_client_at(&running, NAMES[1], 12, &token, v3).await.expect("a client of v3 at the name");
    let (a_id, b_id) = (SecretKey::from_bytes(&[11; 32]).public(), SecretKey::from_bytes(&[12; 32]).public());
    reach(&mut a, &mut b, b_id, a_id).await;
}
