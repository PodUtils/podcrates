//! The MITM of the stand-in proxy: after the CONNECT, it ends the TLS of
//! the client with a leaf of the target's name (the SNI, else the host of
//! the CONNECT) that its test CA signs, and opens its own TLS to the
//! origin with the trust of the plan. The CA is made at run time and never
//! leaves the test; rcgen writes its certificates.

use std::sync::Arc;

use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;

use super::{Seen, locked};

/// The count of the first bytes of a request that [`Intercepted`] keeps.
pub const FIRST: usize = 1024;

/// A test root CA that signs a leaf for each name.
pub struct Ca {
    pem: String,
    der: CertificateDer<'static>,
    issuer: Issuer<'static, KeyPair>,
}

/// The Debug form shows the certificate alone, never the key.
impl std::fmt::Debug for Ca {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ca").field("der_len", &self.der.len()).finish_non_exhaustive()
    }
}

impl Ca {
    /// A new root CA with the common name `name` and a P-256 key.
    ///
    /// # Errors
    ///
    /// The error of rcgen.
    pub fn new(name: &str) -> Result<Ca, rcgen::Error> {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let mut params = CertificateParams::new(Vec::<String>::new())?;
        params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
        params.distinguished_name.push(DnType::CommonName, name);
        let certificate = params.self_signed(&key)?;
        let (pem, der) = (certificate.pem(), certificate.der().clone());
        Ok(Ca { pem, der, issuer: Issuer::new(params, key) })
    }

    /// The certificate of the CA as PEM: the trust of a client.
    pub fn pem(&self) -> &str {
        &self.pem
    }

    /// The certificate of the CA as DER.
    pub fn der(&self) -> &CertificateDer<'static> {
        &self.der
    }

    /// A leaf for `name` (a DNS name or an IP literal) and its key.
    ///
    /// # Errors
    ///
    /// The error of rcgen.
    pub fn leaf(&self, name: &str) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), rcgen::Error> {
        let key = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)?;
        let mut params = CertificateParams::new(vec![name.to_string()])?;
        params.distinguished_name.push(DnType::CommonName, name);
        let leaf = params.signed_by(&key, &self.issuer)?;
        let private = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der()));
        Ok((leaf.der().clone(), private))
    }

    /// A TLS server configuration with a leaf for `name`, on `provider`,
    /// with no ALPN.
    ///
    /// # Errors
    ///
    /// The error of rcgen or of rustls, as text.
    pub fn server_config(
        &self,
        name: &str,
        provider: Arc<rustls::crypto::CryptoProvider>,
    ) -> Result<Arc<rustls::ServerConfig>, String> {
        let (leaf, key) = self.leaf(name).map_err(|e| format!("a leaf for {name}: {e}"))?;
        let config = rustls::ServerConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .with_no_client_auth()
            .with_single_cert(vec![leaf], key)
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(config))
    }
}

/// The MITM of a plan: the CA of the leaves for the client, and the TLS of
/// the stand-in to the origin (its provider also serves the client).
#[derive(Debug, Clone)]
pub struct Mitm {
    pub ca: Arc<Ca>,
    pub origin: Arc<rustls::ClientConfig>,
}

/// One TLS of a client that the stand-in ended.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Intercepted {
    /// The authority of the CONNECT.
    pub target: String,
    /// The SNI of the client.
    pub sni: Option<String>,
    /// The first bytes of the request in the TLS, at most [`FIRST`].
    pub first: Vec<u8>,
    /// Why the TLS to the origin failed; `None`: it did not fail.
    pub origin_error: Option<String>,
}

/// The two TLS sessions of a tunnel, and the bytes between them.
pub(super) async fn intercept<S>(client: S, origin: TcpStream, authority: &str, mitm: &Mitm, seen: &Seen)
where
    S: AsyncRead + AsyncWrite + Unpin,
{
    let host = pod_proxy::host::split_host_port(authority).map(|(host, _)| host).unwrap_or_default();
    let acceptor = rustls::server::Acceptor::default();
    let Ok(start) = tokio_rustls::LazyConfigAcceptor::new(acceptor, client).await else { return };
    let sni = start.client_hello().server_name().map(str::to_string);
    let name = sni.clone().unwrap_or(host);
    let Ok(config) = mitm.ca.server_config(&name, mitm.origin.crypto_provider().clone()) else { return };
    let Ok(inner) = start.into_stream(config).await else { return };
    let index = {
        let mut all = locked(&seen.intercepted);
        all.push(Intercepted { target: authority.to_string(), sni, ..Intercepted::default() });
        all.len() - 1
    };
    let outer = match ServerName::try_from(name) {
        Ok(server) => tokio_rustls::TlsConnector::from(mitm.origin.clone()).connect(server, origin).await,
        Err(e) => Err(std::io::Error::new(std::io::ErrorKind::InvalidInput, e)),
    };
    let outer = match outer {
        Ok(outer) => outer,
        Err(e) => {
            locked(&seen.intercepted)[index].origin_error = Some(e.to_string());
            return;
        }
    };
    let (mut client_rd, mut client_wr) = tokio::io::split(inner);
    let (mut origin_rd, mut origin_wr) = tokio::io::split(outer);
    let up = async move {
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            let n = match client_rd.read(&mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            {
                let first = &mut locked(&seen.intercepted)[index].first;
                let room = FIRST.saturating_sub(first.len()).min(n);
                first.extend_from_slice(&buf[..room]);
            }
            if origin_wr.write_all(&buf[..n]).await.is_err() {
                return;
            }
        }
        let _ = origin_wr.shutdown().await;
    };
    let down = async move {
        let _ = tokio::io::copy(&mut origin_rd, &mut client_wr).await;
        let _ = client_wr.shutdown().await;
    };
    tokio::join!(up, down);
}
