//! A client of the tests, which writes its request byte by byte as a test
//! wants it, and the targets behind a server.

#![allow(dead_code)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_portal::{Form, Note, Portal, Settings, Target, Token};
use pod_ws::{Limits, RelaySession};
use serde_json::Value;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// A made-up token.
pub const TOKEN: &str = "a-made-up-token-of-a-test";

/// The fields of a good upgrade, with no token.
pub const UPGRADE: &str = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
                           Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";

/// The longest wait of a test for one event.
pub fn limit() -> Duration {
    pod_testkit::host::scaled(Duration::from_secs(20))
}

/// `future`, which must end within [`limit`].
pub async fn soon<T>(what: &str, future: impl Future<Output = T>) -> T {
    match tokio::time::timeout(limit(), future).await {
        Ok(done) => done,
        Err(_) => panic!("{what}: not in time"),
    }
}

/// An answer that opened nothing.
#[derive(Debug)]
pub struct Answer {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Value,
    /// Each byte of the answer.
    pub text: String,
}

impl Answer {
    pub fn code(&self) -> &str {
        self.body["error"].as_str().unwrap_or_default()
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.iter().find(|(n, _)| n == name).map(|(_, value)| value.as_str())
    }
}

/// The fields of a good request.
pub fn good() -> String {
    format!("Authorization: Bearer {TOKEN}\r\n{UPGRADE}")
}

/// Ask the server at `at` for `path` with the header lines `fields`.
pub async fn ask(at: SocketAddr, path: &str, fields: &str) -> Result<RelaySession<TcpStream>, Answer> {
    ask_ahead(at, path, fields).await.map(|(session, _)| session)
}

/// [`ask`], and whether the server says that it dials at the first data.
pub async fn ask_ahead(at: SocketAddr, path: &str, fields: &str) -> Result<(RelaySession<TcpStream>, bool), Answer> {
    soon("the answer of the server", asked(at, path, fields)).await
}

async fn asked(at: SocketAddr, path: &str, fields: &str) -> Result<(RelaySession<TcpStream>, bool), Answer> {
    let mut tcp = TcpStream::connect(at).await.expect("a connection to the server");
    tcp.set_nodelay(true).unwrap();
    tcp.write_all(format!("GET {path} HTTP/1.1\r\nHost: portal.test\r\n{fields}\r\n").as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let mut chunk = [0u8; 4096];
    let end = loop {
        if let Some(end) = pod_core::http1::crlf_head_end(&got) {
            break end;
        }
        let n = tcp.read(&mut chunk).await.expect("the answer");
        assert!(n > 0, "the server closed with no answer: {:?}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8(got[..end].to_vec()).unwrap();
    let (status, _, headers) = pod_core::http1::parse_head(&head).expect("a head");
    if status == 101 {
        assert!(head.contains("\r\nSec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"), "{head}");
        let limits = Limits { message: 1 << 20, frame: 1 << 20 };
        let waits = headers.iter().any(|(name, value)| name == "x-podportal-dial" && value == "lazy");
        return Ok((RelaySession::new(tcp, got.split_off(end), None, limit()).with_limits(limits), waits));
    }
    tcp.read_to_end(&mut got).await.expect("the body");
    let text = String::from_utf8(got).unwrap();
    let body = serde_json::from_str(&text[end..]).expect("a JSON body");
    Err(Answer { status, headers, body, text })
}

/// A server on a free port of the loopback, with the lines of its log.
pub struct Served {
    pub at: SocketAddr,
    pub portal: Arc<Portal>,
    pub notes: Arc<Mutex<Vec<Note>>>,
    pub accepts: JoinHandle<()>,
}

impl Served {
    pub async fn new(settings: Settings) -> Served {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let at = listener.local_addr().unwrap();
        let notes = Arc::new(Mutex::new(Vec::new()));
        let sink = notes.clone();
        let portal = Portal::new(settings, Arc::new(move |note: &Note| sink.lock().unwrap().push(note.clone())));
        let portal = portal.expect("good settings");
        let accepts = tokio::spawn(portal.clone().serve(listener));
        Served { at, portal, notes, accepts }
    }

    /// Each line of the log as text.
    pub fn log(&self) -> String {
        self.notes.lock().unwrap().iter().map(|note| format!("{note}\n")).collect()
    }

    /// Wait until `done` holds for the status.
    pub async fn until(&self, what: &str, done: impl Fn(&pod_portal::Status) -> bool) {
        soon(what, async {
            while !done(&self.portal.status()) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    }
}

/// The settings of a server with [`TOKEN`] and `targets`.
pub fn settings(targets: &[String]) -> Settings {
    let targets = targets.iter().map(|text| Target::parse(text, false).unwrap()).collect();
    Settings::new(Token::new("Authorization", Form::Text, TOKEN).unwrap(), targets)
}

/// A target that writes `banner`, then each byte back.
pub async fn echo(banner: &'static str) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let _ = tcp.write_all(banner.as_bytes()).await;
                let (mut read, mut write) = tcp.split();
                let _ = tokio::io::copy(&mut read, &mut write).await;
                let _ = write.shutdown().await;
            });
        }
    });
    at
}
