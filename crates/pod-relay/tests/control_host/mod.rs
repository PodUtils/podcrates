//! A stand-in control host of TLS on the loopback, whose answer to each
//! request is the test's, and the context that dials it.

// Each test binary uses a part of it.
#![allow(dead_code)]

mod cert {
    include!("../../../pod-tls/tests/common/cert_for_test.rs");
}

use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::Arc;

use pod_relay::Context;
use pod_relay::cache::Cache;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub const NAME: &str = "relay.control-host.test";

/// A control host that gives `answer` the body of each request, for its
/// status and its body: its port and the root of its certificate.
pub async fn answering<F>(tag: &str, answer: F) -> (u16, PathBuf)
where
    F: Fn(&str) -> (u16, String) + Send + Sync + 'static,
{
    let (acceptor, _) = cert::server_for(NAME).unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let (acceptor, answer) = (acceptor.clone(), answer.clone());
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                let (status, body) = answer(&read_request(&mut tls).await);
                let head = format!("HTTP/1.1 {status} Answer\r\nContent-Length: {}\r\nConnection: close", body.len());
                let _ = tls.write_all(format!("{head}\r\n\r\n{body}").as_bytes()).await;
                let _ = tls.shutdown().await;
            });
        }
    });
    let dir = std::env::temp_dir().join(format!("pod-relay-control-host-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.join("root.pem");
    let der = cert::encoding::self_signed_inner(&cert::encoding::anchor_name(NAME), true).der;
    std::fs::write(&root, cert::encoding::pem(&der)).unwrap();
    (port, root)
}

/// The body of a request, read by its `Content-Length`: a close with bytes
/// unread would reset the answer.
async fn read_request<S: AsyncReadExt + Unpin>(stream: &mut S) -> String {
    let mut seen = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = seen.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&seen[..end]).to_ascii_lowercase();
            let length = head
                .lines()
                .find_map(|line| line.strip_prefix("content-length:"))
                .and_then(|n| n.trim().parse::<usize>().ok())
                .unwrap_or(0);
            if seen.len() >= end + 4 + length {
                return String::from_utf8_lossy(&seen[end + 4..]).into_owned();
            }
        }
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => return String::new(),
            Ok(n) => seen.extend_from_slice(&chunk[..n]),
        }
    }
}

/// A context that finds the control host on the loopback.
pub fn context() -> Context {
    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(vec![(NAME.to_string(), lo)]));
    let settings = pod_proxy::Settings::new("pod-relay", pod_proxy::ProxyChoice::Direct);
    let dialer = Arc::new(pod_proxy::Dialer::new(settings, resolve));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    let way = pod_ws::Way::new(tls, dialer, "pod-relay/test");
    Context::new(way, Cache::none())
}
