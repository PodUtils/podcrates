//! Integration tests for the Split-HTTP relay transport (`/s/<sid>`):
//! (a) full-duplex multi-chunk transfer (> 256 KiB), clean `X-Relay-Eof: 1`,
//!     and `DELETE /s/<sid>` teardown;
//! (b) automatic fallback from WebSocket-stripped responses (`426` / `200`) to
//!     Split-HTTP via `open_stream_on_loopback`;
//! (c) `X-Relay-Token` auth enforcement, `/relays.json` `transports: ["split"]`,
//!     `Limits::own` (`u64::MAX`), and forced `prefer_split`.
#![cfg(feature = "plain-ws")]

mod support;

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_relay::budget::RelayBudget;
use pod_relay::failover::Mode;
use pod_relay::forward_layer::{kept, offer};
use pod_relay::relay::{Relay, RelayList, UNLIMITED, byte_budget, forward_path};
use pod_relay::split_http::{MAX_CHUNK, Transport, open_stream_on_loopback};
use pod_relay::{Context, Request, Settings};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const TOKEN: &str = "testonly-split-http-token";
const LIMIT: Duration = Duration::from_secs(10);

struct SessionState {
    rx: mpsc::Receiver<Vec<u8>>,
    tx: mpsc::Sender<Vec<u8>>,
}

struct MockRelay {
    port: u16,
    ws_status: u16,
    deletes: Arc<AtomicUsize>,
    posts: Arc<AtomicUsize>,
    gets: Arc<AtomicUsize>,
    ws_hits: Arc<AtomicUsize>,
}

/// Stand-in loopback server speaking both WS (refusing with `ws_status`, e.g.
/// 426 or 200 to simulate a WS-stripping MITM proxy) and Split-HTTP `/s/<sid>`
/// backed by an in-memory echo/EOF channel per session.
async fn start_mock(ws_status: u16, close_after_bytes: Option<usize>) -> MockRelay {
    start_mock_delayed(ws_status, close_after_bytes, Duration::ZERO).await
}

async fn start_mock_delayed(ws_status: u16, close_after_bytes: Option<usize>, reply_delay: Duration) -> MockRelay {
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

fn cache_context(tag: &str, token: &str, prefer_split: bool) -> (Context, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("pod-relay-split-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::new(support::context().way, pod_relay::cache::Cache::in_dirs(vec![dir.clone()]))
        .with_settings(Settings { token: Some(token.into()), prefer_split, ..Settings::default() });
    (ctx, dir)
}

/// (a) Bidirectional multi-chunk transfer (> 256 KiB) over Split-HTTP, clean
/// EOF via `X-Relay-Eof: 1`, and `DELETE /s/<sid>` cleanup on drop.
#[tokio::test]
async fn split_http_carries_bidirectional_stream_eof_and_delete() {
    pod_testkit::need_loopback!();
    let payload: Vec<u8> = (0..(MAX_CHUNK + 40_000)).map(|i| (i % 251) as u8).collect();
    let mock = start_mock(426, Some(payload.len())).await;
    let relay = Relay { host: "127.0.0.1".into(), port: mock.port };
    let (ctx, dir) = cache_context("bidir", TOKEN, true);
    let relays = RelayList { hosts: vec![relay.clone()], explicit: true };
    let path = forward_path("162.159.198.2", 443).unwrap();
    let trust = Trust::Default;
    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "162.159.198.2:443",
        rounds: 1,
        failover: Mode::default(),
    };

    let opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(opened.transport, Transport::SplitHttp);
    assert_eq!(mock.ws_hits.load(Ordering::SeqCst), 0, "prefer_split skips WebSocket upgrade");

    let send_data = payload.clone();
    let (mut r, mut w) = tokio::io::split(opened.io);
    let writer = tokio::spawn(async move {
        w.write_all(&send_data).await.unwrap();
        w.shutdown().await.unwrap();
    });
    let mut got = Vec::new();
    tokio::time::timeout(LIMIT, r.read_to_end(&mut got)).await.unwrap().unwrap();
    writer.await.unwrap();
    assert_eq!(got, payload, "full >256 KiB payload echoed intact and ended cleanly on X-Relay-Eof: 1");
    assert!(mock.posts.load(Ordering::SeqCst) >= 2);
    assert!(mock.gets.load(Ordering::SeqCst) >= 2);

    // Wait briefly for best-effort DELETE /s/<sid>.
    let deleted = tokio::time::timeout(LIMIT, async {
        while mock.deletes.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await;
    assert!(deleted.is_ok(), "DELETE /s/<sid> must be sent on stream teardown");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (b) Automatic fallback from WS-stripped `426` and `200` proxy answers to
/// Split-HTTP, carrying data cleanly and reporting the fallback note.
#[tokio::test]
async fn ws_stripped_426_and_200_automatically_fall_back_to_split_http() {
    pod_testkit::need_loopback!();
    for status in [426u16, 200u16] {
        let mock = start_mock(status, Some(12)).await;
        assert_eq!(mock.ws_status, status);
        let relay = Relay { host: "127.0.0.1".into(), port: mock.port };
        let (ctx, dir) = cache_context(&format!("fb-{status}"), TOKEN, false);
        let relays = RelayList { hosts: vec![relay.clone()], explicit: true };
        let path = forward_path("162.159.198.2", 443).unwrap();
        let trust = Trust::Default;
        let req = Request {
            ctx: &ctx,
            relays: &relays,
            path: &path,
            trust: &trust,
            target: "162.159.198.2:443",
            rounds: 1,
            failover: Mode::default(),
        };
        let mut notes = Vec::new();
        let mut opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |n| notes.push(n.to_string())))
            .await
            .unwrap()
            .unwrap();
        assert_eq!(opened.transport, Transport::SplitHttp, "status {status} falls back to Split-HTTP");
        assert_eq!(mock.ws_hits.load(Ordering::SeqCst), 1);
        assert!(notes.iter().any(|n| n.contains("Split-HTTP")), "{notes:?}");

        opened.io.write_all(b"hello-split!").await.unwrap();
        let mut got = [0u8; 12];
        tokio::time::timeout(LIMIT, opened.io.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(&got, b"hello-split!");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// (c) `X-Relay-Token` auth is enforced on Split-HTTP (`403` fails cleanly),
/// and an explicit custom relay advertising `transports: ["split", "ws"]` and
/// `max_session_bytes = u64::MAX` adopts `Limits::own` (`UNLIMITED`).
#[tokio::test]
async fn split_http_enforces_token_and_adopts_unlimited_own_relay_limits() {
    pod_testkit::need_loopback!();
    let mock = start_mock(426, None).await;
    let relay = Relay { host: "127.0.0.1".into(), port: mock.port };
    let path = forward_path("162.159.198.2", 443).unwrap();
    let trust = Trust::Default;
    let relays = RelayList { hosts: vec![relay.clone()], explicit: true };

    // Wrong token is rejected with 403.
    let (bad_ctx, bad_dir) = cache_context("badtok", "testonly-wrong-token", true);
    let bad_req = Request {
        ctx: &bad_ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "162.159.198.2:443",
        rounds: 1,
        failover: Mode::default(),
    };
    let err = tokio::time::timeout(LIMIT, open_stream_on_loopback(&bad_req, &mut |_| {})).await.unwrap().err().unwrap();
    assert!(
        err.attempts.iter().any(|t| matches!(
            t.error,
            pod_relay::open::OpenError::Connect { error: pod_ws::ConnectError::Refused { status: 403, .. }, .. }
        )),
        "{:?}",
        err.attempts
    );
    let _ = std::fs::remove_dir_all(&bad_dir);

    // Valid token + /relays.json offer with transports:["split","ws"] and u64::MAX adopts Limits::own.
    let (ctx, dir) = cache_context("owncap", TOKEN, false);
    let body = format!(r#"{{"limits":{{"max_session_bytes":{UNLIMITED}}},"transports":["split","ws"]}}"#);
    let parsed = offer::of(body.as_bytes(), &relay);
    assert!(parsed.split, "offer parses transports:[\"split\",\"ws\"]");
    assert_eq!(parsed.max_session_bytes, Some(UNLIMITED));
    kept::keep_now(&ctx.cache, &relay, &parsed);
    assert!(kept::kept_now(&ctx.cache, &relay).unwrap().split, "split flag persists in kept offer");

    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "162.159.198.2:443",
        rounds: 1,
        failover: Mode::default(),
    };
    let opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(opened.transport, Transport::SplitHttp);
    assert!(ctx.in_use().own, "custom Split-HTTP relay adopts Limits::own");
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);

    let (_metered, budget) = RelayBudget::meter_for(&ctx, opened.io);
    assert_eq!(budget.bytes(), UNLIMITED);
    assert!(!budget.spent());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Half-closing writes (`w.shutdown()`) keeps RX alive across server latency,
/// and dropping the stream mid-poll triggers immediate `DELETE /s/<sid>`.
#[tokio::test]
async fn half_close_preserves_delayed_rx_and_drop_triggers_delete() {
    pod_testkit::need_loopback!();
    // 1. Delayed response after client half-close must not be truncated by DELETE.
    let mock = start_mock_delayed(426, Some(16), Duration::from_millis(80)).await;
    let relay = Relay { host: "127.0.0.1".into(), port: mock.port };
    let (ctx, dir) = cache_context("halfclose", TOKEN, true);
    let relays = RelayList { hosts: vec![relay], explicit: true };
    let path = forward_path("162.159.198.2", 443).unwrap();
    let trust = Trust::Default;
    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "162.159.198.2:443",
        rounds: 1,
        failover: Mode::default(),
    };
    let opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    let (mut r, mut w) = tokio::io::split(opened.io);
    w.write_all(b"0123456789abcdef").await.unwrap();
    w.shutdown().await.unwrap();
    let mut got = Vec::new();
    tokio::time::timeout(LIMIT, r.read_to_end(&mut got)).await.unwrap().unwrap();
    assert_eq!(got, b"0123456789abcdef", "delayed RX arrives intact after client half-close");
    drop((r, w));

    // 2. Dropping an idle stream while GET is polling triggers DELETE promptly.
    let mock2 = start_mock(426, None).await;
    let relays2 = RelayList { hosts: vec![Relay { host: "127.0.0.1".into(), port: mock2.port }], explicit: true };
    let req2 = Request { relays: &relays2, ..req };
    let opened2 = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req2, &mut |_| {})).await.unwrap().unwrap();
    drop(opened2);
    let deleted = tokio::time::timeout(Duration::from_secs(2), async {
        while mock2.deletes.load(Ordering::SeqCst) == 0 {
            tokio::time::sleep(Duration::from_millis(15)).await;
        }
    })
    .await;
    assert!(deleted.is_ok(), "dropping stream triggers immediate DELETE /s/<sid>");
    let _ = std::fs::remove_dir_all(&dir);
}
