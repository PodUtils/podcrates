//! The probes of DERP and of iroh keep their connection, as derper's do: on
//! the TLS listener, three GETs of `/derp/latency-check`, then the other
//! probes and one in the absolute form, each answered with no close on one
//! connection, and the next request of another road on it; a probe that
//! asks the close, or of HTTP/1.0, ends it. On port 80, `/generate_204`
//! keeps its connection, answers iroh's challenge, and a redirect ends it. The fork of tailscale-rs
//! measures DERP's latency with several GETs on one connection, and fails
//! the region at a close.
//!
//!     cargo test -p pod-relay-serve --all-features --test probes

mod common;

use common::{LIMIT, NAMES, daemon, one_answer};
use pod_derp::server::Admission;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};

/// Send `request` on `io`; its answer's head, of `status`, which must not
/// say `close`.
async fn kept<S: AsyncRead + AsyncWrite + Unpin>(io: &mut S, request: &str, status: &str) -> String {
    io.write_all(request.as_bytes()).await.unwrap();
    let (head, _) = one_answer(io).await;
    assert!(head.starts_with(status) && !head.contains("Connection: close"), "{request}: {head}");
    head
}

/// Send `request` on `io`; its whole answer, to the end of the connection.
async fn last<S: AsyncRead + AsyncWrite + Unpin>(io: &mut S, request: &str) -> String {
    io.write_all(request.as_bytes()).await.unwrap();
    let mut rest = Vec::new();
    // A TLS end with no close_notify is an error of the read, with the bytes kept.
    let _ = tokio::time::timeout(LIMIT, io.read_to_end(&mut rest)).await.expect("the end of the connection");
    String::from_utf8_lossy(&rest).into_owned()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_probe_keeps_its_connection_for_the_next_request() {
    let running = daemon(Admission::Open, 64).await;
    let mut tls = running.connect(NAMES[0]).await;
    for _ in 0..3 {
        kept(&mut tls, "GET /derp/latency-check HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 ").await;
    }
    kept(&mut tls, "HEAD /derp/probe HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 ").await;
    kept(&mut tls, "GET /ping HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 ").await;
    let challenge = "GET /generate_204 HTTP/1.1\r\nHost: derp.test\r\nX-Tailscale-Challenge: abc\r\n\r\n";
    let head = kept(&mut tls, challenge, "HTTP/1.1 204 ").await;
    assert!(head.contains("\r\nX-Tailscale-Response: response abc\r\n"), "{head}");
    kept(&mut tls, "GET https://derp.test/derp/probe HTTP/1.1\r\nHost: derp.test\r\n\r\n", "HTTP/1.1 200 ").await;
    let health = last(&mut tls, "GET /health HTTP/1.1\r\nHost: derp.test\r\n\r\n").await;
    assert!(health.starts_with("HTTP/1.1 200 ") && health.contains("\"roads\""), "{health}");
    for ending in [
        "GET /derp/latency-check HTTP/1.1\r\nHost: derp.test\r\nConnection: close\r\n\r\n",
        "GET /derp/latency-check HTTP/1.0\r\nHost: derp.test\r\n\r\n",
    ] {
        let mut tls = running.connect(NAMES[0]).await;
        let answer = last(&mut tls, ending).await;
        assert!(answer.starts_with("HTTP/1.1 200 ") && answer.contains("Connection: close\r\n"), "{answer}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn port_80_keeps_the_connection_of_generate_204_and_a_redirect_ends_it() {
    let running = daemon(Admission::Open, 64).await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = listener.local_addr().unwrap();
    tokio::spawn(running.daemon.clone().serve_plain(listener));
    let mut tcp = tokio::net::TcpStream::connect(at).await.unwrap();
    kept(&mut tcp, "GET /generate_204 HTTP/1.1\r\nHost: a.test\r\n\r\n", "HTTP/1.1 204 ").await;
    // The absolute form, as hyper's client sends it, with iroh's challenge.
    let iroh = "GET http://a.test/generate_204 HTTP/1.1\r\nHost: a.test\r\nX-Iroh-Challenge: abc\r\n\r\n";
    let head = kept(&mut tcp, iroh, "HTTP/1.1 204 ").await;
    assert!(head.contains("\r\nX-Iroh-Response: response abc\r\n"), "{head}");
    let moved = last(&mut tcp, "GET /x HTTP/1.1\r\nHost: a.test\r\n\r\n").await;
    assert!(moved.starts_with("HTTP/1.1 308 ") && moved.contains("Location: https://a.test/x\r\n"), "{moved}");
}
