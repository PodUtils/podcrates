use super::*;
use pod_core::{BoxFuture, Connected};
use tokio::time::Instant;

struct Late(std::sync::Mutex<Option<tokio::io::DuplexStream>>);

impl Dial for Late {
    fn label(&self) -> String {
        "test".into()
    }

    fn datagrams<'a>(&'a self) -> BoxFuture<'a, Result<Arc<dyn pod_core::Datagrams>, Failure>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(8)).await;
            Err(Failure::new(Stage::Warp, Class::Unavailable, "the socket is busy"))
        })
    }

    fn dial<'a>(&'a self, _: &'a Target, _: Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async {
            tokio::time::sleep(Duration::from_secs(3)).await;
            Ok(Connected::new(Box::new(self.0.lock().unwrap().take().unwrap())))
        })
    }
}

#[tokio::test(start_paused = true)]
async fn the_tls_check_has_one_limit_from_the_start_of_the_dial() {
    let (client, _peer) = tokio::io::duplex(4096);
    let dial = Late(std::sync::Mutex::new(Some(client)));
    let config = rustls::ClientConfig::builder_with_provider(Arc::new(pod_tls::crypto::ring_classical()))
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(rustls::RootCertStore::empty())
        .with_no_client_auth();
    let limit = Duration::from_secs(4);
    let resolvers = Resolvers { tls: Some(Arc::new(config)), limit, connect_timeout: limit, ..Resolvers::default() };
    let server = Resolver::Tls { addr: (std::net::Ipv4Addr::LOCALHOST, DOT_PORT).into(), name: "localhost".into() };
    let start = Instant::now();
    let error = resolvers.exchange_checked(&dial, &server, &[0; DNS_HEADER]).await.err().unwrap();
    assert!(!error.silent, "TCP answered");
    assert!(start.elapsed() <= limit + Duration::from_millis(1), "{:?}", start.elapsed());
}

#[tokio::test(start_paused = true)]
async fn a_local_udp_wait_has_the_question_deadline() {
    let dial = Late(std::sync::Mutex::new(None));
    let limit = Duration::from_secs(4);
    let start = Instant::now();
    let server = (std::net::Ipv4Addr::LOCALHOST, DNS_PORT).into();
    let error = udp_checked(&dial, server, &[0; DNS_HEADER], limit, limit).await.err().unwrap();
    assert!(!error.silent, "no question went to the server");
    assert!(start.elapsed() <= limit + Duration::from_millis(1), "{:?}", start.elapsed());
}
