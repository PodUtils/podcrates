//! The same byte check on the loopback edge and one public quick tunnel.
#![cfg(feature = "standin")]

use std::sync::Arc;
use std::time::Duration;

use futures::{AsyncReadExt, future::BoxFuture};
use pod_cloudflare::cloudflare::stream::{ConnectRequest, HTTP_METHOD_KEY};
use pod_cloudflare::ingress::{Custom, Ingress, Service};
use pod_cloudflare::proxy::{EdgeReader, EdgeWriter, write_simple_response};
use pod_cloudflare::standin::{Standin, proxied};
use pod_cloudflare::tunnel::{QuickConfig, start_quick};
use pod_cloudflare::{Host, ServiceDispatch};
use pod_core::{Failure, Stage};
use pod_proxy::client::Request;

const SIZE: usize = 1 << 20;

struct Transfer;

impl ServiceDispatch for Transfer {
    fn prepare(&self, _: usize, _: &Service) -> Result<(), Failure> {
        Ok(())
    }

    fn serve<'a>(
        &'a self,
        _: usize,
        request: &'a ConnectRequest,
        _: &'a str,
        mut reader: EdgeReader,
        mut writer: EdgeWriter,
    ) -> BoxFuture<'a, Result<(), Failure>> {
        Box::pin(async move {
            if request.meta(HTTP_METHOD_KEY) == Some("GET") {
                return write_simple_response(&mut writer, 200, "text/plain", b"ready").await;
            }
            let mut data = vec![0; SIZE];
            reader.read_exact(&mut data).await.map_err(|err| Failure::io(Stage::EdgeStream, "read upload", err))?;
            for byte in &mut data {
                *byte = !*byte;
            }
            write_simple_response(&mut writer, 200, "application/octet-stream", &data).await
        })
    }
}

fn setup(mut host: Host) -> (Arc<Host>, QuickConfig) {
    host.services = Arc::new(Transfer);
    let service = Service::Custom(Custom { name: "transfer".into(), value: Arc::new(()) });
    (Arc::new(host), QuickConfig::new(Ingress::new().catch_all(service)))
}

fn payload() -> Vec<u8> {
    let salt = uuid::Uuid::new_v4();
    (0..SIZE).map(|i| (i as u8).wrapping_add((i >> 8) as u8) ^ salt.as_bytes()[i % 16]).collect()
}

fn check(sent: &[u8], status: u16, received: &[u8]) {
    assert_eq!(status, 200);
    assert_eq!(received.len(), SIZE);
    assert!(sent.iter().zip(received).all(|(a, b)| *b == !*a), "the response differs from the transformed upload");
}

#[test]
fn a_mebibyte_crosses_the_loopback_edge_each_way() {
    pod_testkit::need_loopback!();
    let standin = Standin::start();
    let (host, _) = standin.host(true, None);
    let (host, mut config) = setup(host);
    config.service_url.clone_from(&standin.api_url);
    standin.block_on(async {
        let handle = start_quick(host, config).await.unwrap();
        let sent = payload();
        let response = tokio::time::timeout(
            Duration::from_secs(20),
            standin.edge.visit(
                handle.hostname(),
                "POST",
                "/",
                &[("content-length".into(), SIZE.to_string())],
                sent.clone(),
            ),
        )
        .await
        .unwrap()
        .unwrap();
        handle.shutdown().await;
        check(&sent, response.status, &response.body);
    });
}

#[tokio::test]
#[ignore = "opens one public quick tunnel"]
async fn a_mebibyte_crosses_the_public_edge_each_way() {
    let env = pod_proxy::Environment::read(&|name| std::env::var_os(name));
    let dial = proxied(pod_proxy::ProxyChoice::FromEnvironment(env));
    let mut tls = pod_tls::Settings::new(pod_tls::Words::new("quick transfer"));
    if let Some(path) = std::env::var_os("SSL_CERT_FILE") {
        tls.ca_file = Some(pod_tls::CaFile::new("SSL_CERT_FILE", path));
    }
    let tls = Arc::new(pod_tls::Context::new(Arc::new(pod_tls::crypto::ring_classical()), tls));
    let mut host = Host::new(tls, dial);
    host.settings.provision_budget = Duration::ZERO;
    let (host, config) = setup(host);
    let handle = tokio::time::timeout(Duration::from_secs(90), start_quick(host.clone(), config))
        .await
        .expect("start deadline")
        .unwrap_or_else(|err| {
            let status = pod_cloudflare::quicktunnel::retry_of(&err).map(|r| r.status);
            panic!("start failed at {} ({:?}, HTTP {status:?})", err.stage, err.class)
        });
    let url = format!("https://{}/", handle.hostname());
    let ready = tokio::time::timeout(Duration::from_secs(100), async {
        loop {
            if host.send(Request::new("GET", &url)).await.is_ok_and(|r| r.status == 200 && r.body == b"ready") {
                break;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
    .await;
    let sent = payload();
    let response =
        if ready.is_ok() { host.send(Request::new("POST", url).body(sent.clone())).await.ok() } else { None };
    handle.shutdown().await;
    ready.expect("public name readiness deadline");
    let response = response.expect("visitor POST failed");
    check(&sent, response.status, &response.body);
}
