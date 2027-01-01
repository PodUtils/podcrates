//! A server on the loopback with real sockets: the bytes both ways, each
//! refusal with its code, the limit, the connections with no token, a dead
//! client, and a stop under load.

mod common;

use std::time::Duration;

use common::{Served, TOKEN, UPGRADE, ask, echo, good, limit, settings, soon};
use pod_portal::{Bounds, Code, Settings};
use pod_ws::frame::{OPCODE_BINARY, OPCODE_CLOSE};
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;

#[tokio::test]
async fn bytes_go_both_ways_and_the_status_counts_them() {
    pod_testkit::need_loopback!();
    let served = Served::new(settings(&[format!("vm={}", echo("hello").await)])).await;
    let client = ask(served.at, "/ws/vm", &good()).await.unwrap();
    let banner = soon("the banner", client.read_frame()).await.unwrap();
    assert_eq!((banner.opcode, banner.payload.as_slice()), (OPCODE_BINARY, &b"hello"[..]));
    // One key press comes back before the next one goes.
    for key in b"exit\r" {
        client.send_binary(&[*key]).await.unwrap();
        assert_eq!(soon("the echo of a key", client.read_frame()).await.unwrap().payload, [*key]);
    }
    let status = served.portal.status();
    assert_eq!((status.open, status.opened_total, status.targets[0].open), (1, 1, 1));
    assert_eq!((status.connections[0].bytes_in, status.connections[0].bytes_out), (5, 10));
    client.send_close(1000, "").await.unwrap();
    assert_eq!(soon("the answer to the Close", client.read_frame()).await.unwrap().opcode, OPCODE_CLOSE);
    served.until("a free slot", |status| status.open == 0).await;
    soon("the last line", async {
        while !served.log().contains("portal.close") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert!(served.log().contains("why=\"client_closed\""), "{}", served.log());
}

/// A client that closes first, and whose Pong comes after its Close, reads each
/// byte of the target, also those that the server did not send yet: its socket is
/// not reset.
#[tokio::test]
async fn a_late_pong_does_not_cost_the_last_bytes() {
    pod_testkit::need_loopback!();
    const BYTES: usize = 24_000_000;
    let banner: &'static str = Box::leak("x".repeat(BYTES).into_boxed_str());
    let served = Served::new(settings(&[format!("vm={}", echo(banner).await)])).await;
    // A client with a small buffer: the last bytes wait at the server.
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(8192).unwrap();
    let mut tcp = socket.connect(served.at).await.unwrap();
    tcp.write_all(format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good()).as_bytes()).await.unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        head.push(soon("the upgrade", tcp.read_u8()).await.unwrap());
    }
    let limits = pod_ws::Limits { message: 1 << 20, frame: 1 << 20 };
    let client = pod_ws::RelaySession::new(tcp, Vec::new(), None, limit()).with_limits(limits);
    client.send_close(1000, "").await.unwrap();
    // The server read the Close, and reads no more.
    tokio::time::sleep(Duration::from_millis(300)).await;
    client.send_pong(b"late").await.unwrap();
    let mut got = 0;
    loop {
        let frame = soon("the last bytes", client.read_frame()).await.expect("no reset");
        if frame.opcode == OPCODE_CLOSE {
            break;
        }
        got += frame.payload.len();
    }
    assert_eq!(got, BYTES);
}

/// 64 MiB through the server and back have the digest of what went in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_bulk_copy_comes_back_with_the_same_digest() {
    pod_testkit::need_loopback!();
    const CHUNK: usize = 256 << 10;
    const CHUNKS: usize = 256;
    let served = Served::new(settings(&[format!("vm={}", echo("").await)])).await;
    let client = std::sync::Arc::new(ask(served.at, "/ws", &good()).await.unwrap());
    let sender = client.clone();
    let sent = tokio::spawn(async move {
        let mut digest = Sha256::new();
        let mut chunk: Vec<u8> = (0..CHUNK).map(|n| (n % 251) as u8).collect();
        for n in 0..CHUNKS {
            chunk[..8].copy_from_slice(&(n as u64).to_be_bytes());
            digest.update(&chunk);
            sender.send_binary(&chunk).await.unwrap();
        }
        digest.finalize()
    });
    let copied = async {
        let (mut digest, mut left) = (Sha256::new(), CHUNK * CHUNKS);
        while left > 0 {
            let frame = client.read_frame().await.unwrap();
            assert_eq!(frame.opcode, OPCODE_BINARY);
            digest.update(&frame.payload);
            left -= frame.payload.len();
        }
        digest.finalize()
    };
    let got = tokio::time::timeout(limit() * 6, copied).await.expect("the whole copy");
    assert!(got == sent.await.unwrap(), "the digests differ");
}

#[tokio::test]
async fn each_refusal_has_its_status_and_its_code() {
    pod_testkit::need_loopback!();
    let (_held, refused) = pod_testkit::refused::refused();
    let targets = [format!("vm={}", echo("").await), format!("gone={refused}")];
    let served = Served::new(Settings { origins: vec!["https://a.example".into()], ..settings(&targets) }).await;
    let origin = "Origin: https://a.example\r\n";
    let good = format!("{}{origin}", good());
    let bearer = format!("Authorization: Bearer {TOKEN}\r\n{origin}");
    let long = format!("{good}X-Long: {}\r\n", "x".repeat(16 << 10));
    for (path, fields, code) in [
        ("/ws", UPGRADE.to_string(), Code::Forbidden),
        ("/ws", format!("Authorization: Bearer {TOKEN}x\r\n{origin}{UPGRADE}"), Code::Forbidden),
        ("/ws", common::good(), Code::Forbidden),
        ("/elsewhere", String::new(), Code::Forbidden),
        ("/ws", bearer, Code::NotWebsocket),
        ("/ws", long, Code::NotWebsocket),
        ("/elsewhere", good.clone(), Code::UnknownTarget),
        ("/ws/other", good.clone(), Code::UnknownTarget),
        ("/ws/gone", good.clone(), Code::Refused),
    ] {
        let answer = ask(served.at, path, &fields).await.map(drop).expect_err("a refusal");
        assert_eq!((answer.status, answer.code()), (code.status(), code.name()), "{path}: {}", answer.text);
        assert!(answer.body["message"].as_str().unwrap().ends_with('.'), "{}", answer.text);
        assert_eq!(answer.header("connection"), Some("close"));
        assert!(!answer.text.contains(TOKEN) && !answer.text.contains("127.0.0.1"), "{}", answer.text);
    }
    let status = served.portal.status();
    assert_eq!((status.refused["forbidden"], status.refused["refused"], status.open), (4, 1, 0));
    assert_eq!(status.targets[1].last_error.as_deref(), Some("refused"));
    assert!(ask(served.at, "/ws", &good).await.is_ok());
    let log = served.log();
    assert!(log.contains("portal.refused") && log.contains("portal.open"), "{log}");
    assert!(!log.contains(TOKEN), "{log}");
}

/// A line that ends with a bare LF is refused with 400, at the first line, in
/// the fields and at the end of the head.
#[tokio::test]
async fn a_bare_lf_in_the_head_is_refused() {
    pod_testkit::need_loopback!();
    let served = Served::new(settings(&[format!("vm={}", echo("").await)])).await;
    let head = format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good());
    let ends = head.matches("\r\n").count();
    for at in [0, 1, ends - 1] {
        let (cut, _) = head.match_indices("\r\n").nth(at).unwrap();
        let mut tcp = TcpStream::connect(served.at).await.unwrap();
        tcp.write_all(format!("{}{}", &head[..cut], &head[cut + 1..]).as_bytes()).await.unwrap();
        let mut got = String::new();
        soon("the refusal", tcp.read_to_string(&mut got)).await.unwrap();
        assert!(got.starts_with("HTTP/1.1 400 ") && got.contains("\"not_websocket\""), "{at}: {got}");
    }
    assert_eq!(served.portal.status().opened_total, 0);
    assert!(ask(served.at, "/ws", &good()).await.is_ok(), "the head with CRLF opens");
}

/// The 33rd connection gets 429 with the count and the limit, and takes the
/// slot that a closed connection gives back.
#[tokio::test]
async fn the_limit_refuses_one_more_connection_until_a_slot_is_free() {
    pod_testkit::need_loopback!();
    let served = Served::new(settings(&[format!("vm={}", echo("").await)])).await;
    let mut clients = Vec::new();
    for _ in 0..32 {
        clients.push(ask(served.at, "/ws", &good()).await.unwrap());
    }
    let full = ask(served.at, "/ws", &good()).await.map(drop).expect_err("no free slot");
    assert_eq!((full.status, full.code()), (429, "busy"));
    assert_eq!((full.body["open"].as_u64(), full.body["limit"].as_u64()), (Some(32), Some(32)));
    assert!(full.header("retry-after").is_some(), "{}", full.text);
    let wrong = ask(served.at, "/ws", UPGRADE).await.map(drop).expect_err("no token");
    assert_eq!(wrong.code(), "forbidden", "a full server tells nothing with no token");
    drop(clients.pop());
    served.until("a free slot", |status| status.open == 31).await;
    clients.push(ask(served.at, "/ws", &good()).await.expect("the free slot"));
    assert_eq!(served.portal.status().open, 32);
}

/// `count` connections with no token: a head that never ends, or no byte.
/// Each task ends when the server closes its connection.
async fn silent(at: std::net::SocketAddr, count: usize) -> JoinSet<Vec<u8>> {
    let mut silent = JoinSet::new();
    for n in 0..count {
        let mut tcp = TcpStream::connect(at).await.unwrap();
        if n % 2 == 0 {
            tcp.write_all(b"GET /ws HTTP/1.1\r\nHost: portal.test\r\nX-Slow: ").await.unwrap();
        }
        silent.spawn(async move {
            let mut got = Vec::new();
            // An end, or a reset for the bytes that the server left.
            let _ = tcp.read_to_end(&mut got).await;
            got
        });
    }
    silent
}

/// Connections that show no token take no slot, and newer ones cut them long
/// before the time of a head.
#[tokio::test]
async fn connections_with_no_token_take_no_slot() {
    pod_testkit::need_loopback!();
    let bounds = Bounds { waiting: 4, head: Duration::from_secs(3600), ..Bounds::default() };
    let settings = Settings { max_connections: 1, bounds, ..settings(&[format!("vm={}", echo("").await)]) };
    let served = Served::new(settings).await;
    let mut silent = silent(served.at, 8).await;
    let client = ask(served.at, "/ws", &good()).await.expect("a client with a token");
    client.send_binary(b"k").await.unwrap();
    assert_eq!(soon("the echo", client.read_frame()).await.unwrap().payload, b"k");
    assert_eq!(served.portal.status().open, 1);
    // Nine connections came to a line of four: the client was the last one.
    for n in 0..5 {
        let got = soon("the cut of a silent connection", silent.join_next()).await.unwrap().unwrap();
        let got = String::from_utf8(got).unwrap();
        assert!(got.starts_with("HTTP/1.1 503 ") && got.contains("\"crowded\""), "connection {n}: {got:?}");
    }
    assert!(silent.try_join_next().is_none(), "a line with room cuts nobody");
    assert_eq!(served.portal.status().refused["crowded"], 5);
    // The rest of the count comes at the stop.
    served.portal.stop().await;
    let told: u64 = served
        .notes
        .lock()
        .unwrap()
        .iter()
        .filter(|note| note.fields.get("code") == Some(&"crowded".into()))
        .map(|note| note.fields["count"].as_u64().unwrap())
        .sum();
    assert_eq!(told, 5);
}

/// A connection that shows no token ends after the time of a head.
#[tokio::test]
async fn a_head_that_never_ends_has_a_time() {
    pod_testkit::need_loopback!();
    let bounds = Bounds { head: Duration::from_millis(300), ..Bounds::default() };
    let served = Served::new(Settings { bounds, ..settings(&[format!("vm={}", echo("").await)]) }).await;
    let mut silent = silent(served.at, 2).await;
    while let Some(got) = soon("the end of a silent connection", silent.join_next()).await {
        assert!(got.unwrap().is_empty());
    }
}

/// A target that reads nothing loses its connection after its bound, with a
/// word in the log and in the status, and the slot is free.
#[tokio::test]
async fn a_target_that_takes_no_bytes_gives_the_slot_back() {
    pod_testkit::need_loopback!();
    let still = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let settings = Settings {
        max_connections: 1,
        stall_after: Duration::from_secs(1),
        ..settings(&[format!("vm={}", still.local_addr().unwrap())])
    };
    let served = Served::new(settings).await;
    let client = ask(served.at, "/ws", &good()).await.unwrap();
    let (_unread, _) = soon("the connection to the target", still.accept()).await.unwrap();
    // More than the buffers of the kernel take.
    let load = tokio::spawn(async move { while client.send_binary(&[7; 256 << 10]).await.is_ok() {} });
    served.until("a free slot", |status| status.opened_total == 1 && status.open == 0).await;
    let status = served.portal.status();
    assert_eq!(status.targets[0].last_error.as_deref(), Some("target_stalled"));
    soon("the line of the end", async {
        while !served.log().contains("why=\"target_stalled\"") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    soon("the end of the client", load).await.unwrap();
}

/// A client that answers no ping loses its slot to the next one.
#[tokio::test]
async fn a_dead_client_gives_its_slot_back() {
    pod_testkit::need_loopback!();
    let settings = Settings {
        max_connections: 1,
        ping: Duration::from_millis(200),
        // A busy runner stops the server and the client for a second, and a
        // shorter time then takes the client that reads for a dead one.
        dead_after: Duration::from_secs(3),
        ..settings(&[format!("vm={}", echo("").await)])
    };
    let served = Served::new(settings).await;
    // It reads nothing, so it answers no ping.
    let dead = ask(served.at, "/ws", &good()).await.unwrap();
    assert_eq!(ask(served.at, "/ws", &good()).await.map(drop).expect_err("no free slot").code(), "busy");
    served.until("the slot of the dead client", |status| status.open == 0).await;
    let client = ask(served.at, "/ws", &good()).await.expect("the free slot");
    // This one reads, and so answers the pings past the time of a dead one.
    let read = tokio::time::timeout(Duration::from_secs(5), client.read_frame()).await;
    assert!(read.is_err(), "{read:?}");
    assert_eq!(served.portal.status().open, 1);
    assert!(served.log().contains("why=\"client_dead\""), "{}", served.log());
    drop(dead);
}

/// A stop while each connection copies: the port takes a new listener at
/// once, and each client gets the Close 1001.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stop_under_load_frees_the_port_at_once() {
    pod_testkit::need_loopback!();
    let source = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("vm={}", source.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = source.accept().await {
            tokio::spawn(async move { while tcp.write_all(&[7; 32 << 10]).await.is_ok() {} });
        }
    });
    let Served { at, portal, accepts, .. } = Served::new(settings(&[target])).await;
    let mut clients = Vec::new();
    for _ in 0..4 {
        let client = ask(at, "/ws", &good()).await.unwrap();
        clients.push(tokio::spawn(async move {
            let mut bytes = 0usize;
            loop {
                let frame = client.read_frame().await.unwrap();
                if frame.opcode == OPCODE_CLOSE {
                    return (bytes, u16::from_be_bytes([frame.payload[0], frame.payload[1]]));
                }
                bytes += frame.payload.len();
            }
        }));
    }
    soon("the load", async {
        while portal.status().connections.iter().any(|connection| connection.bytes_out < 1 << 20) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    accepts.abort();
    let _ = accepts.await;
    let next = TcpListener::bind(at).await.expect("the port is free at once");
    assert!(soon("the stop", portal.stop()).await, "each connection ended in its time");
    for client in clients {
        let (bytes, code) = soon("the Close", client).await.unwrap();
        assert!(bytes >= 1 << 20 && code == 1001, "{bytes} bytes, then {code}");
    }
    let status = portal.status();
    assert!(status.draining && status.open == 0, "{status:?}");
    drop(next);
}
