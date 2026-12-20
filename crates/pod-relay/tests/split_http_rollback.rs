//! Regression tests for Split-HTTP `403` failover (`X-Relay-Answer`),
//! primary-limit preservation, and cache eviction on WS `1009` / Split-HTTP
//! session-byte-cap closes.
#![cfg(feature = "plain-ws")]

mod split_http_support;
mod support;

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use pod_relay::Request;
use pod_relay::failover::Mode;
use pod_relay::forward_layer::{kept, offer};
use pod_relay::relay::{Relay, RelayList, UNLIMITED, byte_budget, forward_path};
use pod_relay::split_http::{Transport, open_stream_on_loopback};
use pod_ws::Trust;
use split_http_support::{LIMIT, TOKEN, cache_context, start_mock};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

/// A proxy/cover `403` (without `X-Relay-Answer`) on Split-HTTP fails over to
/// the next host, while a relay's own `403` (marked with `X-Relay-Answer: podrelay`)
/// stops failover immediately.
#[tokio::test]
async fn split_http_403_distinguishes_cover_failover_from_relay_refusal() {
    pod_testkit::need_loopback!();
    async fn start_403_server(with_relay_header: bool) -> (u16, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_bg = hits.clone();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = listener.accept().await {
                let hits = hits_bg.clone();
                tokio::spawn(async move {
                    let mut buf = [0u8; 4096];
                    let _ = s.read(&mut buf).await;
                    hits.fetch_add(1, Ordering::SeqCst);
                    let extra = if with_relay_header {
                        format!("{}: {}\r\n", pod_ws::client::ANSWER_HEADER, pod_ws::client::ANSWER)
                    } else {
                        String::new()
                    };
                    let body = if with_relay_header { "Forbidden" } else { "<html>proxy cover</html>" };
                    let resp = format!(
                        "HTTP/1.1 403 Forbidden\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(resp.as_bytes()).await;
                });
            }
        });
        (port, hits)
    }

    let (cover_port, cover_hits) = start_403_server(false).await;
    let (relay403_port, relay403_hits) = start_403_server(true).await;
    let good = start_mock(426, None).await;
    let path = forward_path("162.159.198.2", 443).unwrap();
    let trust = Trust::Default;

    let (ctx, dir) = cache_context("cover403", TOKEN, true);
    let relays = RelayList {
        hosts: vec![
            Relay { host: "127.0.0.1".into(), port: cover_port },
            Relay { host: "127.0.0.1".into(), port: good.port },
        ],
        explicit: true,
    };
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
    assert_eq!(opened.relay.port, good.port, "cover 403 failed over to healthy Split-HTTP host");
    assert_eq!(cover_hits.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&dir);

    let (ctx2, dir2) = cache_context("relay403", TOKEN, true);
    let good2 = start_mock(426, None).await;
    let relays2 = RelayList {
        hosts: vec![
            Relay { host: "127.0.0.1".into(), port: relay403_port },
            Relay { host: "127.0.0.1".into(), port: good2.port },
        ],
        explicit: true,
    };
    let req2 = Request { ctx: &ctx2, relays: &relays2, ..req };
    let err = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req2, &mut |_| {})).await.unwrap().err().unwrap();
    assert_eq!(relay403_hits.load(Ordering::SeqCst), 1);
    assert_eq!(err.attempts.len(), 1, "relay-marked 403 stops failover: {:?}", err.attempts);
    assert!(matches!(
        err.attempts[0].error,
        pod_relay::open::OpenError::Connect {
            error: pod_ws::ConnectError::Refused { status: 403, relay: true, .. },
            ..
        }
    ));
    let _ = std::fs::remove_dir_all(&dir2);
}

/// `open_split` preserves `ctx.in_use()` limits when dialing a non-primary host
/// with no standalone pool file, and a Split-HTTP cap-hit close (`413` with
/// `"session byte cap"`) evicts `kept_now` and resets `ctx.in_use().own`.
#[tokio::test]
async fn split_http_preserves_limits_and_evicts_cache_on_cap_hit_close() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let mut req_no = 0usize;
        while let Ok((mut s, _)) = listener.accept().await {
            tokio::spawn(async move {
                loop {
                    let mut head = Vec::new();
                    let mut b = [0u8; 1];
                    while !head.ends_with(b"\r\n\r\n") {
                        if s.read_exact(&mut b).await.is_err() {
                            return;
                        }
                        head.push(b[0]);
                    }
                    let text = String::from_utf8_lossy(&head);
                    let first = text.lines().next().unwrap_or("");
                    let cl = text
                        .lines()
                        .find_map(|l| {
                            l.split_once(':')
                                .filter(|(k, _)| k.eq_ignore_ascii_case("content-length"))
                                .and_then(|(_, v)| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    if cl > 0 {
                        let mut discard = vec![0u8; cl];
                        if s.read_exact(&mut discard).await.is_err() {
                            return;
                        }
                    }
                    if first.starts_with("POST ") && cl == 0 {
                        let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").await;
                    } else if first.starts_with("GET ") {
                        let body = b"split: session byte cap";
                        let resp = format!(
                            "HTTP/1.1 413 Payload Too Large\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        );
                        let _ = s.write_all(resp.as_bytes()).await;
                        let _ = s.write_all(body).await;
                        return;
                    } else {
                        let _ = s.write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\n\r\n").await;
                        return;
                    }
                }
            });
            req_no += 1;
            if req_no > 8 {
                break;
            }
        }
    });

    let relay = Relay { host: "127.0.0.1".into(), port };
    let (ctx, dir) = cache_context("caphit", TOKEN, true);
    ctx.set_in_use(pod_relay::pool::Limits {
        idle_timeout_ms: Some(180_000),
        max_session_ms: Some(43_200_000),
        max_frame_bytes: Some(262_144),
        ..Default::default()
    });
    let body = format!(r#"{{"limits":{{"max_session_bytes":{UNLIMITED}}},"split":true}}"#);
    kept::keep_now(&ctx.cache, &relay, &offer::of(body.as_bytes(), &relay));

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
    let mut opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(ctx.in_use().idle_timeout_ms, Some(180_000));
    assert_eq!(ctx.in_use().max_session_ms, Some(43_200_000));
    assert_eq!(ctx.in_use().max_frame_bytes, Some(262_144));
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);

    let mut buf = Vec::new();
    let err = tokio::time::timeout(LIMIT, opened.io.read_to_end(&mut buf)).await.unwrap().unwrap_err();
    assert!(err.to_string().contains("session byte cap"), "{err}");
    assert!(kept::kept_now(&ctx.cache, &relay).is_none(), "kept_now evicted on Split-HTTP cap hit");
    assert!(!ctx.in_use().own, "ctx.in_use().own reset on Split-HTTP cap hit");
    assert_eq!(byte_budget(&ctx, None), pod_relay::relay::SESSION_BYTE_BUDGET);
    let _ = std::fs::remove_dir_all(&dir);
}

/// WS `1009 session byte cap` on an opened stream evicts `kept_now` and resets
/// `ctx.in_use().own` so a server cap rollback self-heals immediately.
#[tokio::test]
async fn ws_1009_close_evicts_kept_offer_cache() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        if let Ok((mut socket, _)) = listener.accept().await {
            let mut head = Vec::new();
            let mut byte = [0u8; 1];
            while !head.ends_with(b"\r\n\r\n") {
                if socket.read_exact(&mut byte).await.is_err() {
                    return;
                }
                head.push(byte[0]);
            }
            let text = String::from_utf8_lossy(&head);
            let key = text
                .lines()
                .find_map(|l| {
                    l.split_once(':')
                        .filter(|(n, _)| n.eq_ignore_ascii_case("sec-websocket-key"))
                        .map(|(_, v)| v.trim())
                })
                .unwrap();
            let _ = socket.write_all(&pod_ws::server::switching(key)).await;
            let payload = pod_ws::close::close_payload(Some(1009), "session byte cap");
            let frame = pod_ws::frame::encode(
                &pod_ws::frame::Frame { fin: true, opcode: pod_ws::frame::OPCODE_CLOSE, payload },
                pod_ws::frame::Role::Server,
                [0; 4],
            );
            let _ = socket.write_all(&frame).await;
        }
    });

    let relay = Relay { host: "127.0.0.1".into(), port };
    let (ctx, dir) = cache_context("ws1009", TOKEN, false);
    let body = format!(r#"{{"limits":{{"max_session_bytes":{UNLIMITED}}}}}"#);
    kept::keep_now(&ctx.cache, &relay, &offer::of(body.as_bytes(), &relay));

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
    let mut opened = tokio::time::timeout(LIMIT, open_stream_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(opened.transport, Transport::WebSocket);
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);

    let mut buf = Vec::new();
    let err = tokio::time::timeout(LIMIT, opened.io.read_to_end(&mut buf)).await.unwrap().unwrap_err();
    assert!(err.to_string().contains("1009"), "{err}");
    assert!(kept::kept_now(&ctx.cache, &relay).is_none(), "kept_now evicted on WS 1009");
    assert!(!ctx.in_use().own, "ctx.in_use().own reset on WS 1009");
    assert_eq!(byte_budget(&ctx, None), pod_relay::relay::SESSION_BYTE_BUDGET);
    let _ = std::fs::remove_dir_all(&dir);
}
