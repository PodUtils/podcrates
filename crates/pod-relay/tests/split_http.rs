//! Integration tests for Split-HTTP transport (`/s/<sid>`).
#![cfg(feature = "plain-ws")]

mod split_http_support;
mod support;

use std::sync::atomic::Ordering;
use std::time::Duration;

use pod_relay::Request;
use pod_relay::budget::RelayBudget;
use pod_relay::failover::Mode;
use pod_relay::forward_layer::{kept, offer};
use pod_relay::relay::{Relay, RelayList, UNLIMITED, byte_budget, forward_path};
use pod_relay::split_http::{MAX_CHUNK, Transport, open_stream_on_loopback};
use pod_ws::Trust;
use split_http_support::{LIMIT, TOKEN, cache_context, start_mock, start_mock_delayed};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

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
