//! Integration tests for `pod-relay-serve`'s Split-HTTP transport
//! (`POST`/`GET`/`DELETE /s/<sid>`): full-duplex `pod-relay` client round-trip,
//! strict `<sid>` validation, SHA-256(token) ownership binding, bounded body
//! (`413`), unknown `<sid>` (`404`), idle timeout reset on RX activity,
//! `DELETE` cleanup, planned-stop teardown (`Ssh::restart`), and brake strikes
//! on unauthenticated `/s/*`.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_relay::failover::Mode;
use pod_relay::relay::{Relay, RelayList, forward_path};
use pod_relay::split_http::{Transport, open_stream_on_loopback};
use pod_relay::{Context, Request, Settings};
use pod_relay_core::token::{Scope, Secret, mint};
use pod_relay_serve::ssh::{Ssh, now_ms, request::serve_connection};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

const LIMIT: Duration = Duration::from_secs(10);

fn test_way() -> pod_ws::Way {
    let settings = pod_proxy::Settings::new("pod-relay-serve", pod_proxy::ProxyChoice::Direct);
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(Vec::new()));
    let dialer = Arc::new(pod_proxy::Dialer::new(settings, resolve));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    pod_ws::Way::new(tls, dialer, "pod-relay-serve/test")
}

fn test_ssh() -> (Arc<Ssh>, String, String) {
    let secret = Secret::new(b"testonly-split-http-secret-32byt").unwrap();
    let mut ssh = Ssh::new(vec![secret.clone()], Arc::new(pod_core::NoEvents)).unwrap();
    ssh.policy.private = true;
    let tok1 = mint(&secret, Scope::Forward, now_ms(), 3_600_000).unwrap();
    let tok2 = mint(&secret, Scope::Forward, now_ms(), 7_200_000).unwrap();
    (Arc::new(ssh), tok1, tok2)
}

async fn start_relay(ssh: Arc<Ssh>) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((socket, peer)) = listener.accept().await {
            let ssh = ssh.clone();
            tokio::spawn(serve_connection(socket, ssh, None, Some(peer.ip())));
        }
    });
    port
}

async fn start_echo_target() -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut buf = [0u8; 16 * 1024];
                while let Ok(n) = s.read(&mut buf).await {
                    if n == 0 {
                        break;
                    }
                    if s.write_all(&buf[..n]).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
    addr
}

async fn raw_http(port: u16, req: &[u8]) -> (u16, String, Vec<u8>) {
    let mut tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
    tcp.write_all(req).await.unwrap();
    let mut raw = Vec::new();
    tokio::time::timeout(LIMIT, tcp.read_to_end(&mut raw)).await.unwrap().unwrap();
    let split = raw.windows(4).position(|w| w == b"\r\n\r\n").expect("HTTP head");
    let head = String::from_utf8_lossy(&raw[..split]).to_string();
    let status = head.lines().next().unwrap().split_whitespace().nth(1).unwrap().parse::<u16>().unwrap();
    (status, head, raw[split + 4..].to_vec())
}

#[tokio::test]
async fn split_http_end_to_end_with_pod_relay_client_and_eof() {
    let (ssh, tok, _) = test_ssh();
    let relay_port = start_relay(ssh.clone()).await;
    let target = start_echo_target().await;

    let ctx = Context::new(test_way(), pod_relay::cache::Cache::none()).with_settings(Settings {
        token: Some(tok),
        prefer_split: true,
        ..Settings::default()
    });
    let relays = RelayList { hosts: vec![Relay { host: "127.0.0.1".into(), port: relay_port }], explicit: true };
    let path = forward_path("127.0.0.1", target.port()).unwrap();
    let trust = Trust::Default;
    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: &format!("127.0.0.1:{}", target.port()),
        rounds: 1,
        failover: Mode::default(),
    };
    let opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(opened.transport, Transport::SplitHttp);

    // Send 300 KiB (> 256 KiB single POST chunk) to verify multi-chunk TX/RX + exact Content-Length.
    let payload: Vec<u8> = (0..300 * 1024).map(|i| (i % 251) as u8).collect();
    let (mut r, mut w) = tokio::io::split(opened.io);
    let expected = payload.clone();
    let writer = tokio::spawn(async move {
        w.write_all(&payload).await.unwrap();
        w.shutdown().await.unwrap();
    });
    let mut got = vec![0u8; expected.len()];
    tokio::time::timeout(LIMIT, r.read_exact(&mut got)).await.unwrap().unwrap();
    writer.await.unwrap();
    assert_eq!(got, expected);

    // Dropping the stream triggers DELETE /s/<sid> and clears the live session table.
    drop(r);
    tokio::time::timeout(Duration::from_secs(3), async {
        while ssh.split.live() > 0 {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .expect("DELETE cleans up live Split-HTTP session");
}

#[tokio::test]
async fn split_http_validates_sid_token_binding_bounds_and_unknown_sid() {
    let (ssh, tok1, tok2) = test_ssh();
    let port = start_relay(ssh.clone()).await;
    let target = start_echo_target().await;
    let sid = "0123456789abcdef0123456789abcdef";

    // Bad sid -> 400.
    let req = format!(
        "POST /s/NOT-A-VALID-SID?host=127.0.0.1&port={} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok1}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        target.port()
    );
    assert_eq!(raw_http(port, req.as_bytes()).await.0, 400);

    // Missing token -> 403 with X-Relay-Answer header.
    let req = format!("GET /s/{sid} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n");
    let (status, head, _) = raw_http(port, req.as_bytes()).await;
    assert_eq!(status, 403);
    assert!(head.contains(pod_ws::client::ANSWER_HEADER), "{head}");

    // Unknown sid on GET and DELETE -> 404.
    let req = format!("GET /s/{sid} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok1}\r\nConnection: close\r\n\r\n");
    assert_eq!(raw_http(port, req.as_bytes()).await.0, 404);
    let req =
        format!("DELETE /s/{sid} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok1}\r\nConnection: close\r\n\r\n");
    assert_eq!(raw_http(port, req.as_bytes()).await.0, 404);

    // Body > 256 KiB -> 413.
    let req = format!(
        "POST /s/{sid}?host=127.0.0.1&port={} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok1}\r\nContent-Length: 262145\r\nConnection: close\r\n\r\n",
        target.port()
    );
    assert_eq!(raw_http(port, req.as_bytes()).await.0, 413);

    // Create session with tok1.
    let req = format!(
        "POST /s/{sid}?host=127.0.0.1&port={}&piggyback=1&wait=500 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok1}\r\nContent-Length: 4\r\nConnection: close\r\n\r\nping",
        target.port()
    );
    let (status, head, body) = raw_http(port, req.as_bytes()).await;
    assert_eq!(status, 200, "{head}");
    assert!(head.contains("Content-Length: 4"), "{head}");
    assert_eq!(body, b"ping");

    // Different valid token (tok2) cannot hijack sid -> 403 on GET, POST, DELETE.
    for method in ["GET", "POST", "DELETE"] {
        let cl = if method == "POST" { "Content-Length: 0\r\n" } else { "" };
        let req = format!(
            "{method} /s/{sid} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok2}\r\n{cl}Connection: close\r\n\r\n"
        );
        assert_eq!(raw_http(port, req.as_bytes()).await.0, 403, "{method} with wrong token must be 403");
    }

    // Planned stop tears down live Split-HTTP session cleanly.
    assert_eq!(ssh.split.live(), 1);
    assert!(ssh.restart(Duration::from_secs(2)).await);
    assert_eq!(ssh.split.live(), 0);
}

#[tokio::test]
async fn split_http_idle_timeout_resets_on_rx_and_fires_when_idle() {
    let secret = Secret::new(b"testonly-split-idle-secret-32byt").unwrap();
    let mut ssh = Ssh::new(vec![secret.clone()], Arc::new(pod_core::NoEvents)).unwrap();
    ssh.policy.private = true;
    ssh.limits.idle = Duration::from_millis(250);
    let ssh = Arc::new(ssh);
    let tok = mint(&secret, Scope::Forward, now_ms(), 3_600_000).unwrap();
    let port = start_relay(ssh.clone()).await;

    // Target drips 1 byte every 100 ms (4 times = 400 ms > 250 ms idle), then goes silent.
    let target_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target_port = target_listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut s, _)) = target_listener.accept().await {
            for _ in 0..4 {
                tokio::time::sleep(Duration::from_millis(100)).await;
                if s.write_all(b"x").await.is_err() {
                    return;
                }
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
    });

    let sid = "abcdef0123456789abcdef0123456789";
    let req = format!(
        "POST /s/{sid}?host=127.0.0.1&port={target_port}&piggyback=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
    );
    assert_eq!(raw_http(port, req.as_bytes()).await.0, 200);

    // RX activity keeps the session alive past 250 ms with zero TX!
    let mut total_rx = 0;
    for _ in 0..4 {
        let req = format!(
            "GET /s/{sid}?max=16&wait=500 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok}\r\nConnection: close\r\n\r\n"
        );
        let (status, _, body) = raw_http(port, req.as_bytes()).await;
        assert_eq!(status, 200);
        total_rx += body.len();
    }
    assert_eq!(total_rx, 4, "RX activity kept half-closed-TX session alive");

    // Once silent for > 250 ms, reaper tears down the session.
    tokio::time::timeout(Duration::from_secs(2), async {
        while ssh.split.live() > 0 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("idle reaper tears down silent Split-HTTP session");
}

/// The caps of a session hold on this transport too: a body past the cap of
/// bytes gets `413`, and a session past its age ends, with its words.
#[tokio::test]
async fn split_http_ends_a_session_at_the_caps_of_the_road() {
    let secret = Secret::new(b"testonly-split-caps-secret-32byt").unwrap();
    let lines = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let said = lines.clone();
    let sink = Arc::new(move |event: pod_core::Event| said.lock().unwrap().push(event.text));
    let mut ssh = Ssh::new(vec![secret.clone()], sink).unwrap();
    ssh.policy.private = true;
    ssh.limits.bytes = 8;
    ssh.limits.session = Duration::from_millis(500);
    let ssh = Arc::new(ssh);
    let tok = mint(&secret, Scope::Forward, now_ms(), 3_600_000).unwrap();
    let port = start_relay(ssh.clone()).await;
    let target = start_echo_target().await.port();
    let post = |sid: &str, body: &str| {
        format!(
            "POST /s/{sid}?host=127.0.0.1&port={target}&piggyback=0 HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {tok}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
    };
    let (status, _, body) = raw_http(port, post("0123456789abcdef0123456789abcdef", "nine byte").as_bytes()).await;
    assert_eq!(status, 413, "{}", String::from_utf8_lossy(&body));
    assert_eq!(ssh.split.live(), 0, "the session ended at its cap of bytes");

    let (status, _, _) = raw_http(port, post("abcdef0123456789abcdef0123456789", "8 bytes!").as_bytes()).await;
    assert_eq!(status, 200, "the cap's bytes and not one more");
    let ended = async {
        while ssh.split.live() > 0 {
            tokio::time::sleep(Duration::from_millis(25)).await;
        }
    };
    tokio::time::timeout(LIMIT, ended).await.expect("the session ends at its age");
    assert!(lines.lock().unwrap().iter().any(|l| l.starts_with("split session time cap")), "{lines:?}");
}
