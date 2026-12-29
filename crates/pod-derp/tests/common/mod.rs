//! The way out of the tests that reach a real server: TLS on ring, as each
//! test of podcrates runs it, the system's resolver, and a proxy: none, or
//! the proxy of the environment for a live test.

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::time::Instant;

use pod_derp::dial::BoxIo;
use pod_proxy::resolve::System;
use pod_proxy::{Client, Dialer, Environment, ProxyChoice};
use pod_tls::{Context, Words};

/// The name of the tests on the wire.
pub const USER_AGENT: &str = "pod-derp-test";

/// The way out and the client of a probe, through `proxy`.
pub fn way_of(proxy: ProxyChoice) -> (pod_ws::Way, Client) {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("pod-derp"))));
    let settings = pod_proxy::Settings::new("pod-derp", proxy);
    let dial: Arc<dyn pod_core::Dial> = Arc::new(Dialer::new(settings, Arc::new(System::new())));
    let client = Client::new(tls.clone(), dial.clone()).with_user_agent(USER_AGENT);
    (pod_ws::Way::new(tls, dial, USER_AGENT), client)
}

/// [`way_of`] with no proxy.
pub fn direct() -> (pod_ws::Way, Client) {
    way_of(ProxyChoice::Direct)
}

/// [`way_of`] with the proxy of the environment (`HTTPS_PROXY`, `NO_PROXY`),
/// for a live test.
pub fn from_environment() -> (pod_ws::Way, Client) {
    way_of(ProxyChoice::FromEnvironment(Environment::read(&|name| std::env::var_os(name))))
}

/// An echo of each byte, as a node's target.
pub async fn echo() -> Result<DuplexStream, String> {
    let (ours, theirs) = tokio::io::duplex(256 * 1024);
    tokio::spawn(async move {
        let (mut reader, mut writer) = tokio::io::split(theirs);
        let _ = tokio::io::copy(&mut reader, &mut writer).await;
        let _ = writer.shutdown().await;
    });
    Ok(ours)
}

/// A pipe through `io` whose bytes take half of `trip` each way, on Tokio's
/// clock. While `lost` is set they are gone, and neither end hears of it.
pub fn line(io: BoxIo, trip: Duration, lost: Arc<AtomicBool>) -> BoxIo {
    let (ours, theirs) = tokio::io::duplex(1 << 20);
    let (near_read, near_write) = tokio::io::split(theirs);
    let (far_read, far_write) = tokio::io::split(io);
    tokio::spawn(carry_late(near_read, far_write, trip / 2, lost.clone()));
    tokio::spawn(carry_late(far_read, near_write, trip / 2, lost));
    Box::new(ours)
}

async fn carry_late<R, W>(mut from: R, mut to: W, late: Duration, lost: Arc<AtomicBool>)
where
    R: AsyncRead + Unpin + Send + 'static,
    W: AsyncWrite + Unpin + Send + 'static,
{
    let (sender, mut waiting) = tokio::sync::mpsc::unbounded_channel::<(Instant, Vec<u8>)>();
    let reading = async move {
        let mut chunk = vec![0; 16 * 1024];
        // An empty chunk is the end.
        loop {
            let n = from.read(&mut chunk).await.unwrap_or(0);
            if !lost.load(Ordering::SeqCst) && sender.send((Instant::now() + late, chunk[..n].to_vec())).is_err() {
                return;
            }
            if n == 0 {
                return;
            }
        }
    };
    let writing = async move {
        while let Some((at, bytes)) = waiting.recv().await {
            tokio::time::sleep_until(at).await;
            if bytes.is_empty() || to.write_all(&bytes).await.is_err() {
                break;
            }
        }
        let _ = to.shutdown().await;
    };
    tokio::join!(reading, writing);
}
