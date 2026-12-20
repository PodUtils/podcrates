//! Integration tests proving `open_on_loopback` wires `relay::adopt()` so an
//! explicit custom (non-`ajam`) relay publishing `limits.max_session_bytes`
//! lifts the 60 MiB cap (up to `UNLIMITED`), while default deployment hosts
//! keep the 60 MiB safety margin.
#![cfg(feature = "plain-ws")]

mod support;

use std::time::Duration;

use pod_relay::budget::RelayBudget;
use pod_relay::failover::Mode;
use pod_relay::forward_layer::{kept, offer};
use pod_relay::relay::{
    Relay, RelayList, SESSION_BYTE_BUDGET, UNLIMITED, byte_budget, default_relay_host, forward_path,
};
use pod_relay::{Context, Request, Settings, open_on_loopback};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

const TOKEN: &str = "testonly-own-relay-token";
const LIMIT: Duration = Duration::from_secs(10);

async fn mock_ws_relay() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            tokio::spawn(async move {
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
                let session = pod_ws::server::session(socket, Vec::new(), None);
                while session.read_frame().await.is_ok() {}
            });
        }
    });
    port
}

fn cache_context(tag: &str) -> (Context, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("pod-relay-own-it-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let ctx = Context::new(support::context().way, pod_relay::cache::Cache::in_dirs(vec![dir.clone()]))
        .with_settings(Settings { token: Some(TOKEN.into()), ..Settings::default() });
    (ctx, dir)
}

/// An explicit non-default relay whose `/relays.json` advertises
/// `max_session_bytes = u64::MAX` gets `Limits::own = true` and `UNLIMITED`
/// byte budget from `open_on_loopback` -> `opened()` -> `relay::adopt()`.
#[tokio::test]
async fn explicit_custom_relay_adopts_unlimited_cap_on_open() {
    pod_testkit::need_loopback!();
    let port = mock_ws_relay().await;
    let relay = Relay { host: "127.0.0.1".into(), port };
    let (ctx, dir) = cache_context("unlimited");

    let body = format!(r#"{{"limits":{{"max_session_bytes":{UNLIMITED}}}}}"#);
    kept::keep_now(&ctx.cache, &relay, &offer::of(body.as_bytes(), &relay));

    let relays = RelayList { hosts: vec![relay.clone()], explicit: true };
    let path = forward_path("127.0.0.1", 443).unwrap();
    let trust = Trust::Default;
    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "127.0.0.1:443",
        rounds: 1,
        failover: Mode::default(),
    };
    let opened = tokio::time::timeout(LIMIT, open_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert_eq!(opened.relay, relay);

    let limits = ctx.in_use();
    assert!(limits.own, "explicit custom relay must adopt Limits::own");
    assert_eq!(limits.max_session_bytes, Some(UNLIMITED));
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);

    let (mut io, budget) = RelayBudget::meter_for(&ctx, tokio::io::sink());
    assert_eq!(budget.bytes(), UNLIMITED);
    // Writing 64 MiB (above the 60 MiB default budget) does not spend an unlimited own relay.
    let chunk = vec![0u8; 1 << 20];
    for _ in 0..64 {
        io.write_all(&chunk).await.unwrap();
    }
    assert!(!budget.spent(), "uncapped own relay must not spend at 64 MiB");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Non-explicit relay lists and default deployment hosts (`*.ssh.relay.ajam.dev`)
/// never lift the 60 MiB safety margin even if `/relays.json` advertises `UNLIMITED`.
#[tokio::test]
async fn default_deployment_and_non_explicit_relays_keep_60_mib_budget() {
    pod_testkit::need_loopback!();
    let port = mock_ws_relay().await;
    let relay = Relay { host: "127.0.0.1".into(), port };
    let (ctx, dir) = cache_context("default");

    let body = format!(r#"{{"limits":{{"max_session_bytes":{UNLIMITED}}}}}"#);
    kept::keep_now(&ctx.cache, &relay, &offer::of(body.as_bytes(), &relay));

    // Not explicit -> stays at 60 MiB.
    let relays = RelayList { hosts: vec![relay.clone()], explicit: false };
    let path = forward_path("127.0.0.1", 443).unwrap();
    let trust = Trust::Default;
    let req = Request {
        ctx: &ctx,
        relays: &relays,
        path: &path,
        trust: &trust,
        target: "127.0.0.1:443",
        rounds: 1,
        failover: Mode::default(),
    };
    let _opened = tokio::time::timeout(LIMIT, open_on_loopback(&req, &mut |_| {})).await.unwrap().unwrap();
    assert!(!ctx.in_use().own);
    assert_eq!(byte_budget(&ctx, None), SESSION_BYTE_BUDGET);

    // Default deployment host adopts its advertised cap (including JS_MAX_SAFE_INTEGER -> UNLIMITED).
    let default_relay = Relay { host: default_relay_host().into(), port: 443 };
    let js_body = format!(r#"{{"limits":{{"max_session_bytes":{}}}}}"#, pod_relay::relay::JS_MAX_SAFE_INTEGER);
    kept::keep_now(&ctx.cache, &default_relay, &offer::of(js_body.as_bytes(), &default_relay));
    assert_eq!(pod_relay::relay::adopt(&ctx, false, &default_relay), Some(UNLIMITED));
    assert!(ctx.in_use().own);
    assert_eq!(byte_budget(&ctx, None), UNLIMITED);
    let _ = std::fs::remove_dir_all(&dir);
}
