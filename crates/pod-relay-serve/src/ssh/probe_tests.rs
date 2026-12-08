//! The probes on a pipe, on a clock that tokio holds: a drip's bytes at
//! their moments, a body's parts with their times, and the refusals, as
//! podssh's tests of its role run them.

use std::time::Duration;

use pod_core::http1::parse_request;
use pod_relay_core::ssh::probe::BODY_MAX;
use serde_json::Value;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;

use super::*;

fn head(text: &str) -> Request {
    parse_request(text.as_bytes()).unwrap()
}

/// What came on `client` until its end, and the time of each read, from
/// `started`, with the bytes of the body that had come by then.
async fn read_timed(client: &mut tokio::io::DuplexStream, started: Instant) -> (String, Vec<(Duration, usize)>) {
    let (mut got, mut reads, mut buf) = (Vec::new(), Vec::new(), [0u8; 4096]);
    loop {
        let n = client.read(&mut buf).await.unwrap();
        if n == 0 {
            break;
        }
        got.extend_from_slice(&buf[..n]);
        let body = got.windows(4).position(|w| w == b"\r\n\r\n").map_or(0, |end| got.len() - end - 4);
        reads.push((started.elapsed(), body));
    }
    (String::from_utf8(got).unwrap(), reads)
}

/// When the body's byte `k` came: the first read after which it was there.
fn moment(reads: &[(Duration, usize)], k: usize) -> Duration {
    reads.iter().find(|(_, body)| *body > k).map(|(at, _)| *at).unwrap()
}

fn near(at: Duration, ms: u64) -> bool {
    at.as_millis().abs_diff(u128::from(ms)) <= 10
}

/// The head and the first byte at once, each later byte at its own moment,
/// the last at the drip's duration.
#[tokio::test(start_paused = true)]
async fn a_drip_sends_each_byte_at_its_moment() {
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    let asked = head("GET /v1/probe/drip?duration=2&numbytes=5&delay=0 HTTP/1.1\r\nHost: r\r\n\r\n");
    let started = Instant::now();
    tokio::spawn(request(server, asked, Vec::new()));
    let (text, reads) = read_timed(&mut client, started).await;
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n") && text.contains("Content-Length: 5\r\n"), "{text}");
    assert!(text.ends_with("\r\n\r\n*****"), "{text}");
    for (k, ms) in [0, 500, 1000, 1500, 2000].into_iter().enumerate() {
        assert!(near(moment(&reads, k), ms), "byte {k}: {reads:?}");
    }
}

/// A delay holds the head, as go-httpbin's does.
#[tokio::test(start_paused = true)]
async fn a_delay_holds_the_head() {
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    let asked = head("GET /v1/probe/drip?duration=0&numbytes=1&delay=3 HTTP/1.1\r\nHost: r\r\n\r\n");
    let started = Instant::now();
    tokio::spawn(request(server, asked, Vec::new()));
    let (text, reads) = read_timed(&mut client, started).await;
    assert!(text.ends_with("\r\n\r\n*"), "{text}");
    assert!(near(reads[0].0, 3000), "{reads:?}");
}

/// A body sent in four parts half a second apart is answered with the four,
/// each with its time from the head.
#[tokio::test(start_paused = true)]
async fn a_body_is_answered_with_when_each_part_came() {
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    let asked = head("POST /v1/probe/anything HTTP/1.1\r\nHost: r\r\nContent-Length: 4096\r\n\r\n");
    tokio::spawn(request(server, asked, Vec::new()));
    for _ in 0..4 {
        client.write_all(&[b'p'; 1024]).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    let (text, _) = read_timed(&mut client, Instant::now()).await;
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"), "{text}");
    let doc: Value = serde_json::from_str(text.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(doc["bytes"], 4096);
    let parts = doc["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 4, "{doc}");
    for (part, ms) in parts.iter().zip([0u64, 500, 1000, 1500]) {
        let from = part["from_ms"].as_u64().unwrap();
        assert!(from.abs_diff(ms) <= 10 && part["bytes"] == 1024, "{doc}");
    }
}

/// A body past the role's own cap gets 413 before any byte of it is sent,
/// one with no length 411, and another method 405 with what to use.
#[tokio::test(start_paused = true)]
async fn a_body_past_the_cap_or_with_no_length_is_refused_at_once() {
    let cases = [
        (format!("POST /v1/probe/anything HTTP/1.1\r\nHost: r\r\nContent-Length: {}\r\n\r\n", BODY_MAX + 1), "413"),
        ("POST /v1/probe/anything HTTP/1.1\r\nHost: r\r\nTransfer-Encoding: chunked\r\n\r\n".into(), "411"),
        ("GET /v1/probe/anything HTTP/1.1\r\nHost: r\r\n\r\n".into(), "405"),
        ("POST /v1/probe/drip HTTP/1.1\r\nHost: r\r\nContent-Length: 0\r\n\r\n".into(), "405"),
    ];
    for (text, status) in cases {
        let (mut client, server) = tokio::io::duplex(64 * 1024);
        tokio::spawn(request(server, head(&text), Vec::new()));
        let (answer, _) = read_timed(&mut client, Instant::now()).await;
        assert!(answer.starts_with(&format!("HTTP/1.1 {status} ")), "{text}: {answer}");
    }
}

/// The road routes the probes, needing no token, and names their limits in
/// `/relays.json`.
#[tokio::test(start_paused = true)]
async fn the_role_serves_the_probes_and_names_their_limits() {
    let ssh = std::sync::Arc::new(crate::ssh::Ssh::new(Vec::new(), std::sync::Arc::new(pod_core::NoEvents)).unwrap());
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(crate::ssh::request::serve_connection(server, ssh.clone(), None, None));
    client.write_all(b"GET /v1/probe/drip?duration=1&numbytes=3 HTTP/1.1\r\nHost: r\r\n\r\n").await.unwrap();
    let (text, _) = read_timed(&mut client, Instant::now()).await;
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n") && text.ends_with("\r\n\r\n***"), "{text}");
    let (mut client, server) = tokio::io::duplex(64 * 1024);
    tokio::spawn(crate::ssh::request::serve_connection(server, ssh, None, None));
    client.write_all(b"GET /relays.json HTTP/1.1\r\nHost: r\r\n\r\n").await.unwrap();
    let (text, _) = read_timed(&mut client, Instant::now()).await;
    let doc: Value = serde_json::from_str(text.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert_eq!(doc["limits"]["probe"]["body_max_bytes"], BODY_MAX, "{doc}");
    assert_eq!(crate::route::road("/v1/probe/drip"), crate::route::Road::Ssh, "the daemon gives the path to the road");
}
