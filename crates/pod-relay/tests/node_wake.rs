//! A node inside `pod_core::backoff::with_retry_wake`: the program ends the waits
//! of the backoff early, and not one that the relay asked for. Plain `ws://`
//! against a relay of the test on the loopback.
#![cfg(all(feature = "pair", feature = "plain-ws"))]

mod support;

use std::future::ready;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use pod_core::backoff::{RetryWake, with_retry_wake};
use pod_relay::pair::Pair;
use pod_relay::relay::Relay;
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Opening, SessionId, Settings, Wire};
use pod_ws::Trust;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::TcpListener;

/// The waits of eight tries are more than 60 s with no early end.
const TRIES: usize = 8;
const LIMIT: Duration = Duration::from_secs(20);

struct Nobody;

impl Handler for Nobody {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async { Err("no session in this test".to_string()) })
    }
}

/// A node at a relay that gives `answer` to each upgrade, whose program ends each
/// pause at once: the pauses that it was asked for, until the relay had `tries`.
async fn pauses(answer: &'static str, tries: usize) -> usize {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let relay = Relay { host: "127.0.0.1".into(), port: listener.local_addr().unwrap().port() };
    let pair = Pair::for_node(relay, "p-0123456789abcdef0123456789abcdef", &"n".repeat(64)).unwrap();
    let (trust, ctx) = (Trust::Default, support::context());
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: Settings::default(),
        repair: None,
        wire: Wire::PlainLoopback,
        say: None,
    };
    let asked = Arc::new(AtomicUsize::new(0));
    let counted = asked.clone();
    let wake: RetryWake = Arc::new(move |_| {
        counted.fetch_add(1, Ordering::SeqCst);
        Box::pin(ready(()))
    });
    let stop = async {
        for _ in 0..tries {
            let (mut tcp, _) = listener.accept().await.unwrap();
            let _ = tcp.read(&mut [0; 4096]).await;
            let _ = tcp.write_all(answer.as_bytes()).await;
        }
    };
    let node = with_retry_wake(wake, reverse::run(&mut config, Arc::new(Nobody), stop));
    let exit = tokio::time::timeout(LIMIT, node).await.expect("the waits ended early");
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
    asked.load(Ordering::SeqCst)
}

#[tokio::test]
async fn the_program_ends_the_waits_of_the_backoff_and_no_wait_of_the_relay() {
    pod_testkit::need_loopback!();
    assert!(pauses("", TRIES).await >= TRIES - 1, "a relay that ends each connection");
    for answer in [
        "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\nRetry-After: 1\r\n\r\n",
        "HTTP/1.1 429 Too Many Requests\r\nContent-Length: 0\r\n\r\n",
        "HTTP/1.1 409 Conflict\r\nContent-Length: 0\r\n\r\n",
    ] {
        assert_eq!(pauses(answer, 2).await, 0, "{answer}");
    }
}
