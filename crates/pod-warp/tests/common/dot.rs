//! A server of DNS over TLS (RFC 7858) on the loopback, with a key of its
//! own: each A question gets [`super::edge::NAME_IP`].

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

use super::edge;

/// A server of DNS over TLS on the loopback (RFC 7858) with a key of its
/// own, and the TLS client that pins that key.
pub async fn dot_server() -> (SocketAddr, Arc<rustls::ClientConfig>) {
    let key = pod_warp::key::DeviceKey::generate().unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    let certified = Arc::new(key.certified(now - 60));
    let config = rustls::ServerConfig::builder_with_provider(super::provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(One(certified)));
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        loop {
            let tcp = super::accept(&listener).await;
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                let mut len = [0u8; 2];
                while tls.read_exact(&mut len).await.is_ok() {
                    let mut query = vec![0u8; usize::from(u16::from_be_bytes(len))];
                    if tls.read_exact(&mut query).await.is_err() {
                        return;
                    }
                    let answer = edge::dns_answer(&query);
                    let mut framed = (answer.len() as u16).to_be_bytes().to_vec();
                    framed.extend_from_slice(&answer);
                    if tls.write_all(&framed).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    let identity = pod_warp::Identity::generate().unwrap();
    let client = pod_warp::tls::client_config(super::provider(), &identity, key.spki(), b"dot").unwrap();
    (addr, client)
}

/// One certificate for each handshake.
#[derive(Debug)]
struct One(Arc<rustls::sign::CertifiedKey>);

impl rustls::server::ResolvesServerCert for One {
    fn resolve(&self, _hello: rustls::server::ClientHello<'_>) -> Option<Arc<rustls::sign::CertifiedKey>> {
        Some(self.0.clone())
    }
}
