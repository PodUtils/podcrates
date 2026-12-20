#![allow(dead_code)]
//! Integration tests for the Split-HTTP relay transport (`/s/<sid>`):
//! (a) full-duplex multi-chunk transfer (> 256 KiB), clean `X-Relay-Eof: 1`,
//!     and `DELETE /s/<sid>` teardown;
//! (b) automatic fallback from WebSocket-stripped responses (`426` / `200`) to
//!     Split-HTTP via `open_stream_on_loopback`;
//! (c) `X-Relay-Token` auth enforcement, `/relays.json` `transports: ["split"]`,
//!     `Limits::own` (`u64::MAX`), and forced `prefer_split`.

use super::support;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::split_http::MAX_CHUNK;
use pod_relay::{Context, Settings};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

pub const TOKEN: &str = "testonly-split-http-token";
pub const LIMIT: Duration = Duration::from_secs(10);

struct SessionState {
    rx: mpsc::Receiver<Vec<u8>>,
    tx: mpsc::Sender<Vec<u8>>,
}

pub struct MockRelay {
    pub port: u16,
    pub ws_status: u16,
    pub deletes: Arc<AtomicUsize>,
    pub posts: Arc<AtomicUsize>,
    pub gets: Arc<AtomicUsize>,
    pub ws_hits: Arc<AtomicUsize>,
}

/// Stand-in loopback server speaking both WS (refusing with `ws_status`, e.g.
/// 426 or 200 to simulate a WS-stripping MITM proxy) and Split-HTTP `/s/<sid>`
/// backed by an in-memory echo/EOF channel per session.
pub async fn start_mock(ws_status: u16, close_after_bytes: Option<usize>) -> MockRelay {
    start_mock_delayed(ws_status, close_after_bytes, Duration::ZERO).await
}

pub async fn start_mock_delayed(ws_status: u16, close_after_bytes: Option<usize>, reply_delay: Duration) -> MockRelay {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let sessions: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<SessionState>>>>> = Arc::default();
    let deletes = Arc::new(AtomicUsize::new(0));
    let posts = Arc::new(AtomicUsize::new(0));
    let gets = Arc::new(AtomicUsize::new(0));
    let ws_hits = Arc::new(AtomicUsize::new(0));

    let (s_map, d_cnt, p_cnt, g_cnt, w_cnt) =
        (sessions.clone(), deletes.clone(), posts.clone(), gets.clone(), ws_hits.clone());
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let (s_map, d_cnt, p_cnt, g_cnt, w_cnt) =
                (s_map.clone(), d_cnt.clone(), p_cnt.clone(), g_cnt.clone(), w_cnt.clone());
            tokio::spawn(async move {
                serve_conn(socket, ws_status, close_after_bytes, reply_delay, s_map, d_cnt, p_cnt, g_cnt, w_cnt).await;
            });
        }
    });
    MockRelay { port, ws_status, deletes, posts, gets, ws_hits }
}

async fn read_req(socket: &mut TcpStream) -> Option<(String, String, HashMap<String, String>, Vec<u8>)> {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read_exact(&mut byte).await.is_err() {
            return None;
        }
        head.push(byte[0]);
    }
    let text = String::from_utf8_lossy(&head);
    let mut lines = text.lines();
    let first = lines.next()?;
    let mut parts = first.split_whitespace();
    let method = parts.next()?.to_string();
    let target = parts.next()?.to_string();
    let mut headers = HashMap::new();
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            headers.insert(k.trim().to_ascii_lowercase(), v.trim().to_string());
        }
    }
    let len: usize = headers.get("content-length").and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut body = vec![0u8; len];
    if len > 0 && socket.read_exact(&mut body).await.is_err() {
        return None;
    }
    Some((method, target, headers, body))
}

#[allow(clippy::too_many_arguments)]
async fn serve_conn(
    mut socket: TcpStream,
    ws_status: u16,
    close_after_bytes: Option<usize>,
    reply_delay: Duration,
    sessions: Arc<Mutex<HashMap<String, Arc<tokio::sync::Mutex<SessionState>>>>>,
    deletes: Arc<AtomicUsize>,
    posts: Arc<AtomicUsize>,
    gets: Arc<AtomicUsize>,
    ws_hits: Arc<AtomicUsize>,
) {
    while let Some((method, target, headers, body)) = read_req(&mut socket).await {
        let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
        if path.starts_with("/connect/") {
            ws_hits.fetch_add(1, Ordering::SeqCst);
            let reason = if ws_status == 426 { "Upgrade Required" } else { "OK" };
            let msg = if ws_status == 426 { "Expected Upgrade: websocket" } else { "plain proxy page" };
            let resp = format!(
                "HTTP/1.1 {ws_status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{msg}",
                msg.len()
            );
            let _ = socket.write_all(resp.as_bytes()).await;
            return;
        }
        if headers.get("x-relay-token").map(String::as_str) != Some(TOKEN) {
            let msg = "forward: missing or wrong token";
            let resp = format!("HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\n\r\n{msg}", msg.len());
            let _ = socket.write_all(resp.as_bytes()).await;
            continue;
        }
        let Some(sid) = path.strip_prefix("/s/") else {
            let _ = socket.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await;
            continue;
        };
        if method == "DELETE" {
            deletes.fetch_add(1, Ordering::SeqCst);
            sessions.lock().unwrap().remove(sid);
            let _ = socket.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n").await;
            continue;
        }
        let session = {
            let mut map = sessions.lock().unwrap();
            map.entry(sid.to_string())
                .or_insert_with(|| {
                    let (in_tx, mut in_rx) = mpsc::channel::<Vec<u8>>(32);
                    let (out_tx, out_rx) = mpsc::channel::<Vec<u8>>(32);
                    tokio::spawn(async move {
                        let mut echoed = 0usize;
                        while let Some(chunk) = in_rx.recv().await {
                            if !reply_delay.is_zero() {
                                tokio::time::sleep(reply_delay).await;
                            }
                            echoed += chunk.len();
                            if out_tx.send(chunk).await.is_err() {
                                break;
                            }
                            if close_after_bytes.is_some_and(|lim| echoed >= lim) {
                                break;
                            }
                        }
                    });
                    Arc::new(tokio::sync::Mutex::new(SessionState { rx: out_rx, tx: in_tx }))
                })
                .clone()
        };
        if method == "POST" {
            posts.fetch_add(1, Ordering::SeqCst);
            if !body.is_empty() {
                let tx = session.lock().await.tx.clone();
                let _ = tx.send(body).await;
            }
            let _ = socket.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
        } else if method == "GET" {
            gets.fetch_add(1, Ordering::SeqCst);
            let max_bytes: usize =
                query.split('&').find_map(|p| p.strip_prefix("max=")).and_then(|v| v.parse().ok()).unwrap_or(MAX_CHUNK);
            let mut st = session.lock().await;
            let mut out = Vec::new();
            let mut eof = false;
            match tokio::time::timeout(Duration::from_millis(150), st.rx.recv()).await {
                Ok(Some(chunk)) => out.extend_from_slice(&chunk),
                Ok(None) => eof = true,
                Err(_) => {}
            }
            while out.len() < max_bytes {
                match st.rx.try_recv() {
                    Ok(chunk) => out.extend_from_slice(&chunk),
                    Err(mpsc::error::TryRecvError::Disconnected) => {
                        eof = true;
                        break;
                    }
                    Err(mpsc::error::TryRecvError::Empty) => break,
                }
            }
            let eof_hdr = if eof { "X-Relay-Eof: 1\r\n" } else { "" };
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n{eof_hdr}\r\n", out.len());
            if socket.write_all(resp.as_bytes()).await.is_err() || socket.write_all(&out).await.is_err() {
                return;
            }
        }
    }
}

pub fn cache_context(tag: &str, token: &str, prefer_split: bool) -> (Context, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("pod-relay-split-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::new(support::context().way, pod_relay::cache::Cache::in_dirs(vec![dir.clone()]))
        .with_settings(Settings { token: Some(token.into()), prefer_split, ..Settings::default() });
    (ctx, dir)
}
