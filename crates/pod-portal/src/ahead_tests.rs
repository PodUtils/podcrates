//! A connection that waits ahead, on streams in memory with the clock paused:
//! its longest time, a stop, a dead client and the first data.

use std::future::{pending, ready};

use pod_ws::server;
use tokio::io::DuplexStream;
use tokio::time::Instant;

use super::*;

const DEAD: Duration = Duration::from_secs(60);
const LIFE: Duration = Duration::from_secs(600);

fn times() -> Times {
    let secs = Duration::from_secs;
    let drain = secs(7 * 86_400);
    Times { ping: secs(20), dead: DEAD, stall: DEAD * 2, linger: secs(5), drain, close: secs(2) }
}

fn pair() -> (RelaySession<DuplexStream>, RelaySession<DuplexStream>) {
    let (near, far) = tokio::io::duplex(1 << 16);
    let server = server::session(near, Vec::new(), None).with_read_chunk(READ).holding_close_answer();
    (server, RelaySession::new(far, Vec::new(), None, DEAD))
}

/// The code and the reason of the Close that `client` gets, which it answers.
async fn close(client: &RelaySession<DuplexStream>) -> (Option<u16>, String) {
    let frame = client.read_frame().await.unwrap();
    assert_eq!(frame.opcode, OPCODE_CLOSE);
    pod_ws::close::close_code_and_reason(&frame.payload)
}

/// A client that answers the pings waits for the longest time, and then gets
/// a Close with its word.
#[tokio::test(start_paused = true)]
async fn a_connection_ahead_has_a_longest_time() {
    let (server, client) = pair();
    let start = Instant::now();
    let room = Room::new(1 << 20);
    let (waited, told) = tokio::join!(wait(&server, times(), LIFE, &room, pending()), close(&client));
    assert_eq!((waited.unwrap_err().why, told), ("ahead_over", (Some(1001), "ahead_over".into())));
    assert!(start.elapsed() >= LIFE && start.elapsed() < LIFE + Duration::from_secs(1));
    assert!(client.frames_received() > 25, "the pings go on: {}", client.frames_received());
}

/// A stop ends it at once, also with a drain of days: it holds no session.
#[tokio::test(start_paused = true)]
async fn a_stop_ends_a_connection_ahead_at_once() {
    let (server, client) = pair();
    let start = Instant::now();
    let stopped = sleep(Duration::from_secs(30));
    let room = Room::new(1 << 20);
    let (waited, told) = tokio::join!(wait(&server, times(), LIFE, &room, stopped), close(&client));
    assert_eq!((waited.unwrap_err().why, told.0), ("stopped", Some(1001)));
    assert!(start.elapsed() <= Duration::from_secs(31), "{:?}", start.elapsed());
}

#[tokio::test(start_paused = true)]
async fn a_silent_client_ahead_is_dead_after_its_time() {
    let (server, client) = pair();
    let start = Instant::now();
    assert_eq!(wait(&server, times(), LIFE, &Room::new(1 << 20), pending()).await.unwrap_err().why, "client_dead");
    assert!(start.elapsed() <= DEAD + Duration::from_secs(1), "{:?}", start.elapsed());
    assert_eq!(close(&client).await, (Some(1001), "client_dead".into()));
}

/// Data that is here at a stop is the start of a session, and a Close is the
/// end.
#[tokio::test(start_paused = true)]
async fn data_that_is_here_wins_over_a_stop() {
    let (server, client) = pair();
    client.send_binary(b"SSH-2.0-x").await.unwrap();
    assert!(wait(&server, times(), LIFE, &Room::new(1 << 20), ready(())).await.is_ok());
    assert_eq!(server.read_frame().await.unwrap().payload, b"SSH-2.0-x");
    let (server, client) = pair();
    client.send_close(1000, "").await.unwrap();
    assert_eq!(wait(&server, times(), LIFE, &Room::new(1 << 20), ready(())).await.unwrap_err().why, "client_closed");
    assert_eq!(close(&client).await.0, Some(1000));
}

#[test]
fn the_query_asks_for_a_dial_at_the_first_data() {
    let asks = |target: &str| {
        let head = format!("GET {target} HTTP/1.1\r\nHost: h\r\n\r\n");
        asked(&pod_core::http1::parse_request(head.as_bytes()).unwrap())
    };
    assert!(asks("/ws?dial=lazy") && asks("/ws/vm?a=b&dial=lazy&c"));
    for other in ["/ws", "/ws?dial=now", "/ws?xdial=lazy", "/ws?dial=lazyx", "/dial=lazy"] {
        assert!(!asks(other), "{other}");
    }
}
