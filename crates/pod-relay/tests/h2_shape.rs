//! `Settings::h2_shape` reaches the server: the first SETTINGS frame of the
//! HTTP/2 connection of the forward road carries the parameters of the
//! shape that the setting names, `existing` when it is unset. The stand-in
//! is TLS on the loopback that reads the client's preface and first frame
//! and answers nothing more.

#[allow(dead_code)]
mod cert {
    include!("../../pod-tls/tests/common/cert_for_test.rs");
}

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_relay::Context;
use pod_relay::cache::Cache;
use pod_relay::settings::Settings as RelaySettings;
use pod_ws::h2_road::Shape;
use pod_ws::{Endpoint, Trust, WsClientConfig};
use tokio::io::AsyncReadExt;
use tokio::net::TcpListener;

const NAME: &str = "relay.h2-shape.test";

/// The parameters of the client's first SETTINGS frame, as 6-byte entries
/// in sorted order, for a client that `settings` configures.
async fn settings_sent(tag: &str, settings: RelaySettings) -> Vec<Vec<u8>> {
    let (acceptor, _) = cert::server_for(NAME).unwrap();
    let mut tls = (**acceptor.config()).clone();
    tls.alpn_protocols = vec![b"h2".to_vec()];
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let (tx, rx) = tokio::sync::oneshot::channel();
    tokio::spawn(async move {
        let (tcp, _) = listener.accept().await.unwrap();
        let mut tls = acceptor.accept(tcp).await.unwrap();
        let mut preface = [0u8; 24];
        tls.read_exact(&mut preface).await.unwrap();
        let mut head = [0u8; 9];
        tls.read_exact(&mut head).await.unwrap();
        assert_eq!(head[3], 0x4, "the first frame is SETTINGS");
        let len = usize::from(head[0]) << 16 | usize::from(head[1]) << 8 | usize::from(head[2]);
        let mut payload = vec![0u8; len];
        tls.read_exact(&mut payload).await.unwrap();
        let _ = tx.send(payload);
        // Held open: the client's handshake waits for the server's SETTINGS.
        tokio::time::sleep(Duration::from_secs(30)).await;
    });
    let dir = std::env::temp_dir().join(format!("pod-relay-h2-shape-{}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let root = dir.join("root.pem");
    let der = cert::encoding::self_signed_inner(&cert::encoding::anchor_name(NAME), true).der;
    std::fs::write(&root, cert::encoding::pem(&der)).unwrap();

    let lo: IpAddr = "127.0.0.1".parse().unwrap();
    let resolve = Arc::new(pod_proxy::resolve::System::with_pins(vec![(NAME.to_string(), lo)]));
    let proxy = pod_proxy::Settings::new("pod-relay", pod_proxy::ProxyChoice::Direct);
    let dialer = Arc::new(pod_proxy::Dialer::new(proxy, resolve));
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let tls = Arc::new(pod_tls::Context::new(provider, pod_tls::Settings::new(pod_tls::Words::new("pod-relay"))));
    let way = pod_ws::Way::new(tls, dialer, "pod-relay/test");
    let ctx =
        Context::new(way.clone(), Cache::none()).with_settings(RelaySettings { h2: Some("yes".into()), ..settings });
    let config = WsClientConfig {
        endpoint: Endpoint { host: NAME.into(), port, path: "/connect/127.0.0.1/22".into() },
        trust: Trust::File(root),
        server_name: NAME.into(),
        timeout: Duration::from_secs(20),
        idle_timeout: None,
        way,
        limits: pod_ws::Limits::default(),
    };
    let client =
        tokio::spawn(async move { pod_relay::h2_road::connect(&ctx, &config, "token", true).await.map(|_| ()) });
    let payload = tokio::time::timeout(Duration::from_secs(20), rx).await.expect("a SETTINGS frame").unwrap();
    client.abort();
    let _ = std::fs::remove_dir_all(dir);
    sorted(&payload)
}

fn sorted(payload: &[u8]) -> Vec<Vec<u8>> {
    let mut entries: Vec<Vec<u8>> = payload.as_chunks::<6>().0.iter().map(|e| e.to_vec()).collect();
    entries.sort();
    entries
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_shape_of_the_setting_reaches_the_servers_settings_frame() {
    pod_testkit::need_loopback!();
    for (tag, shape) in [("browser", Some(Shape::browser())), ("firefox", Some(Shape::firefox())), ("unset", None)] {
        let sent = settings_sent(tag, RelaySettings { h2_shape: shape, ..RelaySettings::default() }).await;
        let expected = sorted(&shape.unwrap_or_else(Shape::existing).settings_frame()[9..]);
        assert_eq!(sent, expected, "{tag}");
    }
}
