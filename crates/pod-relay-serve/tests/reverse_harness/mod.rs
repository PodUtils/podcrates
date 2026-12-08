//! The reverse road of the ssh contract on the loopback, over plain TCP, as
//! podssh's tests of its relay role run it: `ssh::request::serve_connection`
//! for each connection, which the daemon runs behind TLS, and a pair of the
//! road's as `pod-relay`'s client reads one. The clients reach it with the
//! plain `ws://` of `pod-ws`'s feature `plain-ws`; each line of the road is
//! kept for a test to read.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use pod_core::Event;
use pod_relay::Context;
use pod_relay::cache::Cache;
use pod_relay::pair::{self, Pair};
use pod_relay::relay::Relay;
use pod_relay_core::ssh::said;
use pod_relay_serve::ssh::{self, Ssh, reverse};
use pod_ws::client::ConnectError;
use pod_ws::session::RelaySession;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

pub const LIMIT: Duration = Duration::from_secs(20);

/// The road, where it listens, and what it said.
pub struct Role {
    pub relay: Relay,
    pub ssh: Arc<Ssh>,
    pub events: Arc<Mutex<Vec<String>>>,
}

impl Role {
    /// The road on a free port of the loopback, minting for anyone.
    pub async fn start() -> Role {
        Role::shaped(|_| {}).await
    }

    /// The road with `pairs`: the times of a test's spares.
    pub async fn with_pairs(pairs: reverse::Pairs) -> Role {
        Role::shaped(|ssh| ssh.pairs = Arc::new(pairs)).await
    }

    /// The road with the defaults of [`Ssh::new`], as `shape` changes them.
    pub async fn shaped(shape: impl FnOnce(&mut Ssh)) -> Role {
        let events = Arc::new(Mutex::new(Vec::new()));
        let said = events.clone();
        let sink = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
        let mut road = Ssh::new(Vec::new(), sink).expect("random bytes");
        shape(&mut road);
        let ssh = Arc::new(road);
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.expect("a port on the loopback");
        let port = listener.local_addr().unwrap().port();
        let served = ssh.clone();
        tokio::spawn(async move {
            while let Ok((tcp, peer)) = listener.accept().await {
                // Its unsent bytes bounded, as the daemon bounds them.
                ssh::dial::bound(&tcp);
                tokio::spawn(ssh::request::serve_connection(tcp, served.clone(), None, Some(peer.ip())));
            }
        });
        Role { relay: Relay { host: "127.0.0.1".into(), port }, ssh, events }
    }

    /// A new pair of the road's, as `pod-relay`'s client reads the answer of
    /// `/v1/pair`.
    pub fn pair(&self) -> Pair {
        self.pair_made_at(ssh::now_ms())
    }

    /// A pair of the road's as if made at `made_ms`, which ends 72 h after
    /// it: one made `72 h - 3 s` before ends in 3 s. The client reads it as
    /// at that time, as it refuses a pair with less than 10 minutes left.
    pub fn pair_made_at(&self, made_ms: u64) -> Pair {
        let made = self.ssh.pairs.make(made_ms).expect("a pair");
        let body = serde_json::json!({
            "name": made.name, "node_token": made.node, "connect_token": made.connect,
            "stop_token": made.stop, "expires": made.expires_ms,
        });
        let read = pair::parse(&self.relay, body.to_string().as_bytes(), made_ms as i64);
        read.expect("the road's pair, as the client reads it")
    }

    /// Whether the road said a line that holds `text`.
    pub fn said(&self, text: &str) -> bool {
        self.events.lock().unwrap().iter().any(|line| line.contains(text))
    }

    /// The road's lines whose words are `words`, before their fields.
    pub fn lines(&self, words: &str) -> Vec<String> {
        self.events.lock().unwrap().iter().filter(|l| said::words(l) == words).cloned().collect()
    }

    /// The road said `words` at least once, and each such line holds each
    /// of `fields` as `KEY=VALUE` (a value of `*` is any value). The count
    /// of the lines.
    pub fn assert_named(&self, words: &str, fields: &[(&str, &str)]) -> usize {
        let lines = self.lines(words);
        assert!(!lines.is_empty(), "the road said no {words:?}: {:?}", self.events.lock().unwrap());
        for line in &lines {
            for (key, want) in fields {
                let got = said::field(line, key);
                let ok = if *want == "*" { got.is_some() } else { got == Some(*want) };
                assert!(ok, "{line:?} names {key}={got:?}, not {want:?}");
            }
        }
        lines.len()
    }

    /// Until the road says `text`, `LIMIT` at most.
    pub async fn until_said(&self, text: &str) {
        let deadline = Instant::now() + LIMIT;
        while !self.said(text) {
            assert!(Instant::now() < deadline, "the road never said {text:?}: {:?}", self.events.lock().unwrap());
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    /// A WebSocket to `path` with `token`, plain, as a client of the
    /// contract that `pod-relay` did not shape opens one.
    pub async fn socket(&self, path: &str, token: &str) -> Result<RelaySession<TcpStream>, ConnectError> {
        pod_ws::plain::connect_loopback("127.0.0.1", self.relay.port, path, token, LIMIT, None).await
    }

    /// One HTTP request, its status and its body.
    pub async fn http(&self, method: &str, path: &str, token: Option<&str>) -> (u16, String) {
        let body = if method == "POST" { "{}" } else { "" };
        self.http_body(method, path, token, body).await
    }

    /// One HTTP request with `body`, its status and its body.
    pub async fn http_body(&self, method: &str, path: &str, token: Option<&str>, body: &str) -> (u16, String) {
        let mut tcp = TcpStream::connect(("127.0.0.1", self.relay.port)).await.unwrap();
        let header = token.map(|t| format!("X-Relay-Token: {t}\r\n")).unwrap_or_default();
        let head = format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n{header}");
        let length = if method == "POST" || !body.is_empty() {
            format!("Content-Length: {}\r\n", body.len())
        } else {
            String::new()
        };
        tcp.write_all(format!("{head}{length}\r\n{body}").as_bytes()).await.unwrap();
        let mut answer = Vec::new();
        tokio::time::timeout(LIMIT, tcp.read_to_end(&mut answer)).await.expect("an answer in time").unwrap();
        let text = String::from_utf8_lossy(&answer).into_owned();
        let status = text.get(9..12).and_then(|s| s.parse().ok()).unwrap_or(0);
        let body = text.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
        (status, body)
    }
}

/// The context of the client in the tests: a direct dial, TLS on ring, no
/// cache.
pub fn context() -> Context {
    let settings = pod_proxy::Settings::new("pod-relay-serve", pod_proxy::ProxyChoice::Direct);
    let dialer = Arc::new(pod_proxy::Dialer::new(settings, Arc::new(pod_proxy::resolve::System::new())));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    Context::new(pod_ws::Way::new(tls, dialer, "pod-relay-serve/test"), Cache::none())
}

/// The next message of `socket`: its opcode and payload, or `None` at its end
/// or after `LIMIT`.
pub async fn next(socket: &RelaySession<TcpStream>) -> Option<(u8, Vec<u8>)> {
    match tokio::time::timeout(LIMIT, socket.read_frame()).await {
        Ok(Ok(f)) => Some((f.opcode, f.payload)),
        _ => None,
    }
}

/// The next text frame of `socket`, as JSON.
pub async fn next_text(socket: &RelaySession<TcpStream>) -> serde_json::Value {
    let (opcode, payload) = next(socket).await.expect("a frame");
    assert_eq!(opcode, pod_ws::frame::OPCODE_TEXT, "{:?}", String::from_utf8_lossy(&payload));
    serde_json::from_slice(&payload).expect("JSON")
}

/// The Close that ends `socket`: its code and reason, after any other frames.
pub async fn closed(socket: &RelaySession<TcpStream>) -> (Option<u16>, String) {
    loop {
        match next(socket).await {
            Some((pod_ws::frame::OPCODE_CLOSE, payload)) => {
                return pod_ws::close::close_code_and_reason(&payload);
            }
            Some(_) => {}
            None => return (None, "no Close".into()),
        }
    }
}
