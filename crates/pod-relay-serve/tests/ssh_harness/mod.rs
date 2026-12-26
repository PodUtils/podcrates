//! The forward road of the ssh contract on the loopback, over plain TCP:
//! `ssh::request::serve_connection` for each connection, which the daemon
//! runs behind TLS. The clients reach it with the plain `ws://` of
//! `pod-ws`'s feature `plain-ws`, as a client of the contract that the
//! daemon did not shape; each line of the road is kept for a test to read.

// Each test binary uses a part of it.
#![allow(dead_code)]

pub mod proxy;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pod_core::Event;
use pod_relay_core::token::{self, Scope, Secret};
use pod_relay_serve::ssh::{self, Ssh};
use pod_ws::client::ConnectError;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

pub const LIMIT: Duration = Duration::from_secs(20);
const SECRET: &[u8] = b"test-forward-secret-0123456789abcdef";

/// The secret of the `forward` scope of the road.
pub fn secret() -> Secret {
    Secret::new(SECRET).unwrap()
}

/// A `forward` token of [`secret`] that lives one hour.
pub fn token() -> String {
    token::mint(&secret(), Scope::Forward, ssh::now_ms(), 3_600_000).unwrap()
}

/// The road, where it listens, and what it said.
pub struct Role {
    pub port: u16,
    pub ssh: Arc<Ssh>,
    pub events: Arc<Mutex<Vec<String>>>,
}

impl Role {
    /// The road with the defaults of [`Ssh::new`], as `shape` changes them.
    pub async fn start(shape: impl FnOnce(&mut Ssh)) -> Role {
        let events = Arc::new(Mutex::new(Vec::new()));
        let said = events.clone();
        let sink = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
        let mut road = Ssh::new(vec![secret()], sink).expect("random bytes");
        shape(&mut road);
        let ssh = Arc::new(road);
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
        let port = listener.local_addr().unwrap().port();
        let served = ssh.clone();
        tokio::spawn(async move {
            while let Ok((tcp, peer)) = listener.accept().await {
                let _ = tcp.set_nodelay(true);
                tokio::spawn(ssh::request::serve_connection(tcp, served.clone(), None, Some(peer.ip())));
            }
        });
        Role { port, ssh, events }
    }

    /// The road that dials private targets, as the test's are on the
    /// loopback.
    pub async fn private() -> Role {
        Role::start(|ssh| ssh.policy.private = true).await
    }

    /// Whether the road said a line that holds `text`.
    pub fn said(&self, text: &str) -> bool {
        self.events.lock().unwrap().iter().any(|line| line.contains(text))
    }

    /// Until the road says `text`, `LIMIT` at most.
    pub async fn until_said(&self, text: &str) {
        until_said(&self.events, text).await
    }

    /// A WebSocket to `path` with `token` in its header.
    pub async fn socket(&self, path: &str, token: &str) -> Result<RelaySession<TcpStream>, ConnectError> {
        pod_ws::plain::connect_loopback("127.0.0.1", self.port, path, token, LIMIT, None).await
    }

    /// One HTTP request with `body` and its own `headers` lines: its status
    /// and the whole answer.
    pub async fn raw(&self, method: &str, path: &str, headers: &str, body: &str) -> (u16, String) {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let length = if method == "POST" || !body.is_empty() {
            format!("Content-Length: {}\r\n", body.len())
        } else {
            String::new()
        };
        // The lines of `headers` may name the request's own `Host`.
        let host = if headers.contains("Host: ") { "" } else { "Host: 127.0.0.1\r\n" };
        let request = format!("{method} {path} HTTP/1.1\r\n{host}Connection: close\r\n{headers}{length}\r\n{body}");
        tcp.write_all(request.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        tokio::time::timeout(LIMIT, tcp.read_to_end(&mut answer)).await.expect("an answer in time").unwrap();
        let text = String::from_utf8_lossy(&answer).into_owned();
        let status = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
        (status, text)
    }

    /// An upgrade of `path` with the lines of `headers`: its status and
    /// the answer, read to its end, or its head alone for a `101`.
    pub async fn upgrade(&self, path: &str, headers: &str) -> (u16, String) {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.port)).await.unwrap();
        let head = format!(
            "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n{headers}Upgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        tcp.write_all(head.as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let n = tokio::time::timeout(LIMIT, tcp.read(&mut chunk)).await.expect("an answer in time").unwrap();
            answer.extend_from_slice(&chunk[..n]);
            let text = String::from_utf8_lossy(&answer).into_owned();
            if n == 0 || (text.starts_with("HTTP/1.1 101 ") && text.contains("\r\n\r\n")) {
                let status = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
                return (status, text);
            }
        }
    }

    /// One HTTP request, its status and its body.
    pub async fn http(&self, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
        let header = token.map(|t| format!("X-Relay-Token: {t}\r\n")).unwrap_or_default();
        let body = if method == "POST" { "{}" } else { "" };
        let (status, text) = self.raw(method, path, &header, body).await;
        (status, text.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default())
    }
}

/// `/relays.json` of `role`, as JSON.
pub async fn relays(role: &Role) -> serde_json::Value {
    let (status, body) = role.http("GET", "/relays.json", None).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).expect("JSON")
}

/// Until a line of `events` holds `text`, `LIMIT` at most: the bound guards a
/// hang, and an emulator gets more.
pub async fn until_said(events: &Mutex<Vec<String>>, text: &str) {
    let deadline = Instant::now() + pod_testkit::host::scaled(LIMIT);
    while !events.lock().unwrap().iter().any(|line| line.contains(text)) {
        assert!(Instant::now() < deadline, "the road never said {text:?}: {:?}", events.lock().unwrap());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

/// The answer of a refused upgrade: its status and body.
pub fn refusal(r: Result<RelaySession<TcpStream>, ConnectError>) -> (u16, String) {
    match r {
        Err(ConnectError::Refused { status, body, .. }) => (status, body),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("the upgrade was taken"),
    }
}

/// The next message of `socket`: its opcode and payload, or `None` at its
/// end or after `LIMIT`.
pub async fn next(socket: &RelaySession<TcpStream>) -> Option<(u8, Vec<u8>)> {
    match tokio::time::timeout(LIMIT, socket.read_frame()).await {
        Ok(Ok(f)) => Some((f.opcode, f.payload)),
        _ => None,
    }
}

/// The payload until the peer's Close, and the Close; none within `wait`.
pub async fn until_close(socket: &RelaySession<TcpStream>, wait: Duration) -> (Vec<u8>, (Option<u16>, String)) {
    let mut payload = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    loop {
        match tokio::time::timeout_at(deadline, next(socket)).await {
            Ok(Some((pod_ws::frame::OPCODE_BINARY, bytes))) => payload.extend_from_slice(&bytes),
            Ok(Some((pod_ws::frame::OPCODE_CLOSE, close))) => {
                return (payload, pod_ws::close::close_code_and_reason(&close));
            }
            Ok(Some(_)) => {}
            Ok(None) => return (payload, (None, "the socket ended with no Close".into())),
            Err(_) => return (payload, (None, format!("no Close within {wait:?}"))),
        }
    }
}

/// A target on the loopback that sends `line` to each connection, then
/// reads until its end.
pub async fn greeting(line: &'static str) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(line.as_bytes()).await;
                let mut sink = vec![0u8; 4096];
                while matches!(tcp.read(&mut sink).await, Ok(n) if n > 0) {}
            });
        }
    });
    port
}
