//! What the tests of a published name share: a CA of the test's and its
//! leaves, for the daemon's own name and for the published one, each with a
//! leaf of TLS-ALPN-01 beside it; the node's HTTPS server, which ends TLS
//! itself; a TLS client by a name or an address; and the capture of a
//! ClientHello as rustls writes it.

// Each test binary uses a part of it.
#![allow(dead_code)]

use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_tls::server::{ACME_TLS_1, HTTP1, Served, acceptor_for, certified};
use rustls::pki_types::{CertificateDer, ServerName};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio_rustls::client::TlsStream;

/// The daemon's own name, and the name that it publishes.
pub const ROLE: &str = "relay.publish.test";
pub const SITE: &str = "site.publish.test";
/// The bound of each handshake of a client of the test's.
const HANDSHAKE: Duration = Duration::from_secs(20);

/// A leaf of the test's CA: its chain and key as PEM, and its DER, by which
/// a client tells whose it got.
pub struct Leaf {
    pub cert: String,
    pub key: String,
    pub der: Vec<u8>,
}

/// The test's CA and its leaves: the daemon's for [`ROLE`] and the
/// loopback's address, the node's for [`SITE`], and for each name a second
/// leaf, the one that a validation of TLS-ALPN-01 gets.
pub struct Certs {
    pub root: CertificateDer<'static>,
    pub role: Leaf,
    pub role_challenge: Leaf,
    pub site: Leaf,
    pub site_challenge: Leaf,
}

impl Certs {
    /// The CA and its leaves for the names [`ROLE`] and [`SITE`].
    pub fn new() -> Certs {
        let ca_key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let mut ca = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
        ca.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
        ca.distinguished_name.push(rcgen::DnType::CommonName, "pod-relay-serve-test-publish-ca");
        let ca_cert = ca.self_signed(&ca_key).unwrap();
        let issuer = rcgen::Issuer::new(ca, ca_key);
        let leaf = |names: &[&str]| {
            let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
            let params = rcgen::CertificateParams::new(names.iter().map(|n| n.to_string()).collect::<Vec<_>>());
            let cert = params.unwrap().signed_by(&key, &issuer).unwrap();
            Leaf { cert: cert.pem(), key: key.serialize_pem(), der: cert.der().to_vec() }
        };
        // An address beside the daemon's name: a client that dials one sends
        // no name, and still checks the leaf that it gets.
        let (role, role_challenge) = (leaf(&[ROLE, "127.0.0.1"]), leaf(&[ROLE]));
        let (site, site_challenge) = (leaf(&[SITE]), leaf(&[SITE]));
        Certs { root: ca_cert.der().clone(), role, role_challenge, site, site_challenge }
    }

    /// What a TLS server presents: `leaf` to each client, and `challenge`
    /// to a validation of `name` that offers `acme-tls/1` alone.
    pub fn served(leaf: &Leaf, name: &str, challenge: &Leaf) -> Arc<Served> {
        let served = Served::new(Some(certified(leaf.cert.as_bytes(), leaf.key.as_bytes()).unwrap()));
        served.set_challenge(name, certified(challenge.cert.as_bytes(), challenge.key.as_bytes()).unwrap());
        served
    }

    /// A client configuration that trusts the test's CA and offers `alpn`.
    pub fn client(&self, alpn: &[&[u8]]) -> rustls::ClientConfig {
        let mut roots = rustls::RootCertStore::empty();
        roots.add(self.root.clone()).unwrap();
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let mut config = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .unwrap()
            .with_root_certificates(roots)
            .with_no_client_auth();
        config.alpn_protocols = alpn.iter().map(|p| p.to_vec()).collect();
        config
    }
}

/// A TLS acceptor of `served` that offers HTTP/1.1 and TLS-ALPN-01.
pub fn acceptor(served: Arc<Served>) -> tokio_rustls::TlsAcceptor {
    acceptor_for(Arc::new(pod_tls::crypto::ring_classical()), served, &[HTTP1, ACME_TLS_1]).unwrap()
}

/// The node's HTTPS server on a free port of the loopback, which ends TLS
/// with the site's leaf, or its leaf of TLS-ALPN-01 for a validation, and
/// then echoes each byte until its client's end.
pub async fn site(certs: &Certs) -> u16 {
    let acceptor = acceptor(Certs::served(&certs.site, SITE, &certs.site_challenge));
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else { return };
                // A validation wants the handshake alone (RFC 8737).
                if tls.get_ref().1.alpn_protocol() != Some(ACME_TLS_1) {
                    let mut buf = vec![0u8; 16 * 1024];
                    while let Ok(n) = tls.read(&mut buf).await {
                        if n == 0 || tls.write_all(&buf[..n]).await.is_err() {
                            break;
                        }
                    }
                }
                let _ = tls.shutdown().await;
            });
        }
    });
    port
}

/// What a TLS client got: the leaf that the server presented and the
/// protocol that it chose, and the stream.
pub struct Visit {
    pub leaf: Vec<u8>,
    pub alpn: Option<Vec<u8>>,
    pub tls: TlsStream<TcpStream>,
}

/// TLS to `port` of the loopback as a client of `name`, an address when it
/// parses as one (and then with no name in its hello), offering `alpn` and
/// checking the leaf against the test's CA.
pub async fn visit(certs: &Certs, port: u16, name: &str, alpn: &[&[u8]]) -> Result<Visit, String> {
    let server = match name.parse::<IpAddr>() {
        Ok(ip) => ServerName::from(ip),
        Err(_) => ServerName::try_from(name.to_string()).unwrap(),
    };
    let tcp = TcpStream::connect(("127.0.0.1", port)).await.map_err(|e| e.to_string())?;
    let connector = tokio_rustls::TlsConnector::from(Arc::new(certs.client(alpn)));
    let tls = match tokio::time::timeout(HANDSHAKE, connector.connect(server, tcp)).await {
        Ok(Ok(tls)) => tls,
        Ok(Err(e)) => return Err(e.to_string()),
        Err(_) => return Err("no handshake in time".into()),
    };
    let (_, conn) = tls.get_ref();
    let leaf = conn.peer_certificates().and_then(|chain| chain.first()).map(|c| c.as_ref().to_vec());
    let alpn = conn.alpn_protocol().map(<[u8]>::to_vec);
    Ok(Visit { leaf: leaf.unwrap_or_default(), alpn, tls })
}

/// The ClientHello that rustls writes for `name`, offering `alpn`: its first
/// record, read whole by a listener of the test's, which never answers.
pub async fn captured_hello(certs: &Certs, name: &str, alpn: &[&[u8]]) -> Vec<u8> {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let config = certs.client(alpn);
    let server = ServerName::try_from(name.to_string()).unwrap();
    let client = tokio::spawn(async move {
        let tcp = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let _ = tokio_rustls::TlsConnector::from(Arc::new(config)).connect(server, tcp).await;
    });
    let (mut tcp, _) = listener.accept().await.unwrap();
    let mut head = [0u8; 5];
    tcp.read_exact(&mut head).await.unwrap();
    let mut record = head.to_vec();
    record.resize(5 + usize::from(u16::from_be_bytes([head[3], head[4]])), 0);
    tcp.read_exact(&mut record[5..]).await.unwrap();
    client.abort();
    record
}
