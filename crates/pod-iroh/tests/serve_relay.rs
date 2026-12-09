//! The server road of `/relay` (feature `server`), against clients of n0's
//! own code (iroh-relay's `ClientBuilder`, the client that each iroh
//! endpoint runs), on the loopback over plain TCP, as a middleware serves
//! each request behind its TLS. Ported from podssh's
//! `crates/podssh-relay/tests/relay_meet.rs` and `relay_meet_v3.rs` at
//! `f88aedc9`, with the gate of an `iroh` token: a client with a live token
//! meets another; one with no token, an ended one or one of another scope
//! gets 401 before the upgrade. A planned stop ends each client.

use std::sync::Arc;
use std::time::Duration;

use iroh::{EndpointId, RelayUrl, SecretKey};
use iroh_dns::dns::DnsResolver;
use iroh_relay::client::{Client, ClientBuilder};
use iroh_relay::http::ProtocolVersion;
use iroh_relay::protos::relay::{ClientToRelayMsg, Datagrams, RelayToClientMsg};
use iroh_relay::server::RelayUrls;
use iroh_relay::tls::{CaTlsConfig, default_provider};
use n0_future::{SinkExt, StreamExt};
use pod_iroh::serve::{Gate, Relay, now_ms, ping};
use pod_relay_core::token::{self, Scope, Secret};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

const LIMIT: Duration = Duration::from_secs(20);
/// What a client sends until its peer is up: iroh-relay drops a datagram to
/// a key that is not registered yet.
const HELLO: &[u8] = b"hello";
const SECRET: &[u8] = b"test-mint-secret-0123456789abcdef";

fn secret() -> Secret {
    Secret::new(SECRET).unwrap()
}

/// A token of `scope` that lives one hour from `from_ms`.
fn mint(scope: Scope, from_ms: u64) -> String {
    token::mint(&secret(), scope, from_ms, 3_600_000).unwrap()
}

/// The road on a free port of the loopback: each request of `/relay` to
/// `relay`, of `/ping` to its answer, and 404 else. Its URL, as an iroh
/// endpoint names a relay.
async fn road(relay: Relay) -> RelayUrl {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let relay = relay.clone();
            tokio::spawn(async move {
                let Ok((head, pending)) = pod_proxy::http::request::read_request(&mut tcp, Vec::new()).await else {
                    return;
                };
                match head.target.split('?').next().unwrap_or_default() {
                    "/relay" => {
                        let outcome = relay.serve(tcp, &head, pending).await;
                        assert!(!format!("{outcome:?}").contains("ephm1."), "an outcome holds a token: {outcome:?}");
                    }
                    "/ping" => {
                        let _ = tcp.write_all(&ping()).await;
                    }
                    _ => {
                        let _ = tcp.write_all(&pod_core::http1::refusal(404, "", &[])).await;
                    }
                }
            });
        }
    });
    format!("http://127.0.0.1:{port}").parse().expect("the road's URL")
}

fn gate() -> Gate {
    Gate::tokens(vec![secret()])
}

/// A client of n0's code with the key of `seed`, the versions from `min`
/// on, and `token` as iroh's `auth_token` sends it (`Authorization:
/// Bearer`): `Err` with iroh's words when the relay refuses it.
async fn client(url: &RelayUrl, seed: u8, min: ProtocolVersion, token: Option<&str>) -> Result<Client, String> {
    let tls = CaTlsConfig::default().client_config(default_provider()).expect("a TLS configuration");
    let builder = ClientBuilder::new(url.clone(), SecretKey::from_bytes(&[seed; 32]), DnsResolver::new());
    let mut builder = builder.tls_client_config(tls).min_protocol_version(min);
    if let Some(token) = token {
        builder = builder.auth_token(token);
    }
    let connected = tokio::time::timeout(LIMIT, builder.connect()).await;
    connected.expect("a handshake in time").map_err(|e| format!("{e:#}"))
}

fn id(seed: u8) -> EndpointId {
    SecretKey::from_bytes(&[seed; 32]).public()
}

async fn send(from: &mut Client, to: EndpointId, payload: &[u8]) {
    let datagram = ClientToRelayMsg::Datagrams { dst_endpoint_id: to, datagrams: Datagrams::from(payload) };
    from.send(datagram).await.expect("the relay takes a datagram");
}

/// The next datagram of `client` past the hellos: its sender and its bytes.
async fn datagram(client: &mut Client) -> (EndpointId, Vec<u8>) {
    loop {
        match tokio::time::timeout(LIMIT, client.next()).await.expect("a datagram in time") {
            Some(Ok(RelayToClientMsg::Datagrams { remote_endpoint_id, datagrams })) => {
                if datagrams.contents.as_ref() != HELLO {
                    return (remote_endpoint_id, datagrams.contents.to_vec());
                }
            }
            Some(Ok(_)) => {}
            other => panic!("the relay ended the client: {other:?}"),
        }
    }
}

/// Until `to` hears `from`: a hello each 50 ms, as `to` may not be
/// registered when its handshake ends. One read of `to` stays pending
/// beside the hellos: a read dropped midway can lose its frame.
async fn meet(from: &mut Client, to: &mut Client, to_id: EndpointId) {
    let deadline = tokio::time::Instant::now() + LIMIT;
    let mut tick = tokio::time::interval(Duration::from_millis(50));
    loop {
        let next = to.next();
        tokio::pin!(next);
        let got = loop {
            tokio::select! {
                got = &mut next => break got,
                _ = tick.tick() => {
                    assert!(tokio::time::Instant::now() < deadline, "the two clients never met through the road");
                    send(from, to_id, HELLO).await;
                }
            }
        };
        match got {
            Some(Ok(RelayToClientMsg::Datagrams { .. })) => return,
            Some(Ok(_)) => {}
            other => panic!("the relay ended the client: {other:?}"),
        }
    }
}

/// The head of the answer to `request`, on the loopback.
async fn head_of(url: &RelayUrl, request: &str) -> String {
    let port = url.port().expect("a port");
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let mut chunk = [0u8; 1024];
    while !answer.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = tokio::time::timeout(LIMIT, tcp.read(&mut chunk)).await.expect("an answer in time").unwrap();
        if n == 0 {
            break;
        }
        answer.extend_from_slice(&chunk[..n]);
    }
    String::from_utf8_lossy(&answer).into_owned()
}

fn upgrade(target: &str, extra: &str) -> String {
    format!(
        "GET {target} HTTP/1.1\r\nHost: r\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
    )
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_clients_with_live_iroh_tokens_meet_through_the_road() {
    let relay = Relay::new(gate());
    let url = road(relay.clone()).await;
    let live = mint(Scope::Iroh, now_ms());
    let oldest = ProtocolVersion::OLDEST;
    let mut a = client(&url, 1, oldest, Some(&live)).await.expect("a client with a live token");
    let mut b = client(&url, 2, oldest, Some(&live)).await.expect("a client with a live token");
    meet(&mut a, &mut b, id(2)).await;
    meet(&mut b, &mut a, id(1)).await;
    for n in 0..4u8 {
        send(&mut a, id(2), &vec![n; 60_000]).await;
        let (sender, bytes) = datagram(&mut b).await;
        assert_eq!(sender, id(1), "the datagram names its sender");
        assert!(bytes.len() == 60_000 && bytes.iter().all(|b| *b == n), "datagram {n} came whole");
    }
}

/// A planned stop ends the session of n0's client, which answers the close,
/// and a client after it gets no session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_planned_stop_ends_each_client_and_waits_for_its_answer() {
    let relay = Relay::new(gate());
    let url = road(relay.clone()).await;
    let live = mint(Scope::Iroh, now_ms());
    let mut a = client(&url, 3, ProtocolVersion::OLDEST, Some(&live)).await.expect("a client with a live token");
    // n0's client answers the close as it reads it, or at its drop.
    let ends = async move {
        while let Some(Ok(_)) = tokio::time::timeout(LIMIT, a.next()).await.expect("the end in time") {}
        drop(a);
    };
    let (ended, ()) = tokio::join!(relay.stop(LIMIT), ends);
    assert!(ended, "the client answered the close within the wait");
    assert!(client(&url, 4, ProtocolVersion::OLDEST, Some(&live)).await.is_err(), "no session after the stop");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_with_no_token_or_a_refused_token_gets_401() {
    let url = road(Relay::new(gate())).await;
    let oldest = ProtocolVersion::OLDEST;
    let why = client(&url, 3, oldest, None).await.expect_err("no token");
    assert!(why.contains("401"), "{why}");
    let ended = mint(Scope::Iroh, now_ms() - 7_200_000);
    let why = client(&url, 4, oldest, Some(&ended)).await.expect_err("an ended token");
    assert!(why.contains("401"), "{why}");
    let forward = mint(Scope::Forward, now_ms());
    let why = client(&url, 5, oldest, Some(&forward)).await.expect_err("a token of the ssh relay");
    assert!(why.contains("401"), "{why}");
    let foreign = token::mint(&Secret::new(&[9; 32]).unwrap(), Scope::Iroh, now_ms(), 3_600_000).unwrap();
    let why = client(&url, 6, oldest, Some(&foreign)).await.expect_err("a token of another deployment");
    assert!(why.contains("401"), "{why}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_401_asks_for_a_bearer_and_never_echoes_the_token() {
    let url = road(Relay::new(gate())).await;
    let ended = mint(Scope::Iroh, now_ms() - 7_200_000);
    let protocol = "Sec-WebSocket-Protocol: iroh-relay-v2\r\n";
    let answer = head_of(&url, &upgrade(&format!("/relay?token={ended}"), protocol)).await;
    assert!(answer.starts_with("HTTP/1.1 401 ") && answer.contains("WWW-Authenticate: Bearer"), "{answer}");
    assert!(!answer.contains(&ended), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_live_token_in_the_query_opens_the_upgrade() {
    let url = road(Relay::new(gate())).await;
    let live = mint(Scope::Iroh, now_ms());
    let protocol = "Sec-WebSocket-Protocol: iroh-relay-v2\r\n";
    let answer = head_of(&url, &upgrade(&format!("/relay?token={live}"), protocol)).await;
    assert!(answer.starts_with("HTTP/1.1 101 ") && answer.contains("iroh-relay-v2"), "{answer}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn ping_and_a_bad_upgrade_answer_as_iroh_relay_s_server() {
    let url = road(Relay::new(Gate::anyone())).await;
    let pinged = head_of(&url, "GET /ping HTTP/1.1\r\nHost: r\r\n\r\n").await;
    assert!(pinged.starts_with("HTTP/1.1 200 ") && pinged.contains("Access-Control-Allow-Origin: *"), "{pinged}");
    // An upgrade with no version of the protocol: 400, as iroh-relay says.
    let refused = head_of(&url, &upgrade("/relay", "")).await;
    assert!(refused.starts_with("HTTP/1.1 400 ") && refused.contains("iroh-relay-v2"), "{refused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_v3_client_meets_where_the_road_holds_its_url_and_not_where_it_does_not() {
    let relay = Relay::new(gate());
    let url = road(relay.clone()).await;
    let port = url.port().expect("a port");
    let live = mint(Scope::Iroh, now_ms());
    let v3 = ProtocolVersion::V3;
    let other: RelayUrl = format!("http://relay.invalid:{port}").parse().unwrap();
    relay.set_urls(Some(RelayUrls::new([other]).unwrap()));
    let why = client(&url, 31, v3, Some(&live)).await.expect_err("a signature for another URL");
    assert!(why.contains("signature invalid"), "{why}");
    relay.set_urls(Some(RelayUrls::new([url.clone()]).unwrap()));
    let mut a = client(&url, 32, v3, Some(&live)).await.expect("a client of v3");
    let mut b = client(&url, 33, v3, Some(&live)).await.expect("a client of v3");
    meet(&mut a, &mut b, id(33)).await;
    // No URL: v2 and v1 alone, so a client of v3 alone finds no version.
    relay.set_urls(None);
    let refused = client(&url, 34, v3, Some(&live)).await.expect_err("no v3 with no URL");
    assert!(!refused.contains("signature invalid"), "{refused}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_gate_as_iroh_relay_s_hook_denies_a_client_with_no_token() {
    // The road with the gate open, and the gate again as the hook that sees
    // each proven key: iroh's denial after the handshake, not a 401.
    let relay = Relay::with(Gate::anyone(), None, Arc::new(gate()));
    let url = road(relay).await;
    let why = client(&url, 41, ProtocolVersion::OLDEST, None).await.expect_err("no token");
    assert!(why.contains("not authorized"), "{why}");
    let live = mint(Scope::Iroh, now_ms());
    client(&url, 42, ProtocolVersion::OLDEST, Some(&live)).await.expect("a live token");
}
