//! Logins that wait for a slot (`--queue`), with real sockets: their order, the
//! end of the wait, a client that leaves, a stop, and many logins at one time.

mod common;

use std::time::{Duration, Instant};

use common::{Served, ask, echo, good, limit, settings, soon};
use pod_portal::Settings;
use pod_ws::frame::OPCODE_CLOSE;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;
use tokio::task::JoinSet;

async fn served(max_connections: usize, queue: Duration) -> Served {
    let settings = Settings { max_connections, queue, ..settings(&[format!("vm={}", echo("hello").await)]) };
    Served::new(settings).await
}

/// The slots go to the logins in the order of their arrival. A client that leaves
/// is out of the line, and a login ahead waits in it too.
#[tokio::test]
async fn logins_get_their_slots_in_their_order() {
    pod_testkit::need_loopback!();
    let served = served(1, limit()).await;
    let at = served.at;
    let holds = ask(at, "/ws", &good()).await.unwrap();
    let ahead = ask(at, "/ws?dial=lazy", &good()).await.unwrap();
    let mut gone = TcpStream::connect(at).await.unwrap();
    gone.write_all(format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good()).as_bytes()).await.unwrap();
    served.until("the first one waits", |status| status.queued == 1).await;
    ahead.send_binary(b"k").await.unwrap();
    served.until("the one ahead waits", |status| status.queued == 2 && status.ahead == 0).await;
    let last = tokio::spawn(async move { ask(at, "/ws", &good()).await.map_err(|answer| answer.text) });
    served.until("the last one waits", |status| status.queued == 3).await;
    drop(gone);
    served.until("the one that left is out", |status| status.queued == 2).await;
    drop(holds);
    let mut got = Vec::new();
    while got != b"hellok" {
        got.extend(soon("the banner and the echo", ahead.read_frame()).await.unwrap().payload);
        assert!(b"hellok".starts_with(&got), "{got:?}");
    }
    assert!(!last.is_finished());
    let status = served.portal.status();
    assert_eq!((status.open, status.queued, status.queue_limit, status.queued_total), (1, 1, 256, 3));
    drop(ahead);
    let last = soon("the last login", last).await.unwrap().unwrap();
    assert_eq!(soon("the banner", last.read_frame()).await.unwrap().payload, b"hello");
    assert_eq!((served.portal.status().queued, served.portal.status().refused["busy"]), (0, 0));
    assert!(served.log().contains("queue_ms="), "{}", served.log());
}

/// After its time a login gets the answer of a full server. With no time it gets
/// it at once.
#[tokio::test]
async fn a_login_that_waited_for_its_time_is_refused() {
    pod_testkit::need_loopback!();
    for queue in [Duration::ZERO, Duration::from_millis(400)] {
        let served = served(1, queue).await;
        let _holds = ask(served.at, "/ws", &good()).await.unwrap();
        let start = Instant::now();
        let refused = ask(served.at, "/ws", &good()).await.map(drop).expect_err("no slot");
        assert_eq!((refused.status, refused.code(), refused.body["limit"].as_u64()), (429, "busy", Some(1)));
        assert!(refused.header("retry-after").is_some());
        assert!(start.elapsed() >= queue, "{:?}", start.elapsed());
        let status = served.portal.status();
        assert_eq!((status.refused["busy"], status.queued), (1, 0));
        assert_eq!(status.queue_limit, if queue.is_zero() { 0 } else { 256 });
    }
}

/// A stop answers each login that waits at once. A server whose listener another
/// one has lets them wait, and the slot of an open connection still comes.
#[tokio::test]
async fn a_stop_ends_the_wait_and_a_hand_over_does_not() {
    pod_testkit::need_loopback!();
    for hands_over in [false, true] {
        let settings = Settings { drain: limit(), ..settings(&[format!("vm={}", echo("hello").await)]) };
        let served = Served::new(Settings { max_connections: 1, queue: limit(), ..settings }).await;
        let (at, portal) = (served.at, served.portal.clone());
        let holds = ask(at, "/ws", &good()).await.unwrap();
        let waits = tokio::spawn(async move { ask(at, "/ws", &good()).await.map_err(|a| a.code().to_string()) });
        served.until("the login waits", |status| status.queued == 1).await;
        let stop = tokio::spawn(async move { if hands_over { portal.hand_over().await } else { portal.stop().await } });
        served.until("the stop", |status| status.draining).await;
        if hands_over {
            holds.send_close(1000, "").await.unwrap();
            let client = soon("the slot", waits).await.unwrap().expect("a login after the hand-over");
            client.send_close(1000, "").await.unwrap();
        } else {
            assert_eq!(soon("the answer", waits).await.unwrap().map(drop), Err("busy".to_string()));
            holds.send_close(1000, "").await.unwrap();
        }
        assert!(soon("the end", stop).await.unwrap());
    }
}

/// The mark: 60 logins at the same moment on 32 slots, three times. Each one gets
/// its slot, where some are refused with no wait.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn sixty_logins_on_32_slots_are_all_served() {
    pod_testkit::need_loopback!();
    for (queue, all) in [(Duration::ZERO, false), (limit(), true)] {
        let served = served(32, queue).await;
        let at = served.at;
        let (mut good_ones, mut refused) = (0, 0);
        for _ in 0..3 {
            let mut logins = JoinSet::new();
            for _ in 0..60 {
                logins.spawn(async move {
                    let Ok(client) = ask(at, "/ws", &good()).await else { return false };
                    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
                    // The time of a short command.
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    client.send_close(1000, "").await.unwrap();
                    while soon("the end", client.read_frame()).await.unwrap().opcode != OPCODE_CLOSE {}
                    true
                });
            }
            while let Some(login) = logins.join_next().await {
                if login.unwrap() { good_ones += 1 } else { refused += 1 }
            }
        }
        println!("queue {queue:?}: {good_ones} served, {refused} refused");
        assert_eq!((refused == 0, good_ones + refused), (all, 180));
        served.until("each slot is free", |status| status.open + status.queued == 0).await;
    }
}

/// The bytes that a client sends with its request, before it has a slot, come to
/// the target.
#[tokio::test]
async fn the_first_bytes_of_a_login_that_waits_are_kept() {
    pod_testkit::need_loopback!();
    let served = served(1, limit()).await;
    let holds = ask(served.at, "/ws", &good()).await.unwrap();
    let mut tcp = TcpStream::connect(served.at).await.unwrap();
    let frame = pod_ws::frame::encode_slice(true, 2, b"early", pod_ws::frame::Role::Client, [1, 2, 3, 4]);
    let head = format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good());
    tcp.write_all(head.as_bytes()).await.unwrap();
    served.until("the login waits", |status| status.queued == 1).await;
    tcp.write_all(&frame).await.unwrap();
    drop(holds);
    let mut got = Vec::new();
    while !got.ends_with(b"early") {
        let mut chunk = [0; 1024];
        let bytes = soon("the echo", tcp.read(&mut chunk)).await.unwrap();
        assert!(bytes > 0, "{:?}", String::from_utf8_lossy(&got));
        got.extend_from_slice(&chunk[..bytes]);
    }
}
