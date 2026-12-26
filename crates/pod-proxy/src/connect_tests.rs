//! The refusals of a proxy on a paused clock: when the dial ends, and with
//! which words (T-4571).

use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::time::Instant;

use super::*;

/// What the proxy sends, each part after its time in milliseconds from the
/// one before. Its connection stays open.
async fn proxy(mut stream: DuplexStream, parts: Vec<(u64, &'static str)>) {
    let mut request = [0u8; 1024];
    let _ = stream.read(&mut request).await;
    for (after, part) in parts {
        tokio::time::sleep(Duration::from_millis(after)).await;
        if stream.write_all(part.as_bytes()).await.is_err() {
            return;
        }
    }
    std::future::pending::<()>().await;
}

/// The status and the reason of a refusal, and the time that the dial took.
async fn refusal(parts: Vec<(u64, &'static str)>) -> (u16, String, Duration) {
    let (mut near, far) = tokio::io::duplex(4096);
    let served = tokio::spawn(proxy(far, parts));
    let ask = Ask { app: "test", user_agent: None };
    let to = Proxy::parse("http://proxy.test:3128").expect("a proxy URL");
    let start = Instant::now();
    let refused = handshake(&mut near, ask, &to, "target.test", 443, Duration::from_secs(30)).await;
    let took = start.elapsed();
    served.abort();
    match refused {
        Err(DialError::ProxyRefused { status, reason, .. }) => (status, reason, took),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

/// The status decides at once where no length announces a body, also when
/// the proxy keeps its connection open.
#[tokio::test(start_paused = true)]
async fn a_refusal_with_no_length_waits_for_no_body() {
    for (head, status, reason) in [
        ("HTTP/1.1 403 Forbidden\r\n\r\n", 403, "Forbidden"),
        ("HTTP/1.1 503 Service Unavailable\r\nServer: made-up\r\n\r\n", 503, "Service Unavailable"),
        ("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n", 403, "Forbidden"),
    ] {
        let (got, words, took) = refusal(vec![(0, head)]).await;
        assert_eq!((got, words.as_str()), (status, reason));
        assert!(took < Duration::from_millis(100), "{head:?} took {took:?}");
    }
}

/// The words of a body that is there with the head stay in the reason.
#[tokio::test(start_paused = true)]
async fn a_body_that_is_there_gives_its_first_line() {
    let whole = "HTTP/1.1 403 Forbidden\r\n\r\nnot on the list\nmore\n";
    let (_, reason, took) = refusal(vec![(0, whole)]).await;
    assert_eq!((reason.as_str(), took), ("Forbidden: not on the list", Duration::ZERO));
    let parts = vec![(0, "HTTP/1.1 403 Forbidden\r\n\r\n"), (5, "not on the list")];
    let (_, reason, took) = refusal(parts).await;
    assert_eq!(reason, "Forbidden: not on the list");
    assert!(took < Duration::from_millis(100), "{took:?}");
}

/// A body that the head announces has its time, 2 s in all, also when it
/// comes byte by byte.
#[tokio::test(start_paused = true)]
async fn an_announced_body_has_its_time() {
    let length = "HTTP/1.1 403 Forbidden\r\nContent-Length: 15\r\n\r\n";
    let (_, reason, took) = refusal(vec![(0, length), (900, "not on "), (900, "the list")]).await;
    assert_eq!((reason.as_str(), took), ("Forbidden: not on the list", Duration::from_millis(1800)));
    let chunks = "HTTP/1.1 403 Forbidden\r\nTransfer-Encoding: chunked\r\n\r\n";
    let (_, reason, took) = refusal(vec![(0, chunks), (300, "10\r\nnot on the list\n\r\n")]).await;
    assert_eq!((reason.as_str(), took), ("Forbidden: not on the list", Duration::from_millis(300)));
    // The end of the first chunk ends its line.
    let (_, reason, took) = refusal(vec![(0, chunks), (300, "f\r\nnot on the list\r\n0\r\n\r\n")]).await;
    assert_eq!((reason.as_str(), took), ("Forbidden: not on the list", Duration::from_millis(300)));
    let drops = std::iter::once((0, length)).chain(std::iter::repeat_n((1500, "x"), 15)).collect();
    let (_, reason, took) = refusal(drops).await;
    assert_eq!((reason.as_str(), took), ("Forbidden: x", Duration::from_secs(2)));
}
