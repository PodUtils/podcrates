//! A relay server on the loopback, for the tests of this crate and of a
//! consumer (feature `test-relay`; never in a release): iroh's own relay
//! server, with a self-signed certificate for `localhost`, and that
//! certificate in a PEM file that a trust store takes, so that the road is
//! tested with its certificate checked, as it runs. And the way out of a
//! test: TLS on ring, the system resolver, a dialer of `pod-proxy`.

use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use iroh::RelayUrl;
use iroh_relay::server::{CertConfig, RelayConfig, Server, ServerConfig, TlsConfig};
use pod_core::Resolve;
use pod_proxy::{Dialer, ProxyChoice, Settings};
use pod_tls::{Context, Words};
use pod_ws::Way;

/// The user agent of the tests.
pub const USER_AGENT: &str = "pod-iroh/0.0.0-test";

/// The TLS context of the tests: ring.
pub fn tls() -> Arc<Context> {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    Arc::new(Context::new(provider, pod_tls::Settings::new(Words::new("pod-iroh"))))
}

/// The resolver of the tests: the system's.
pub fn resolver() -> Arc<dyn Resolve> {
    Arc::new(pod_proxy::resolve::System::new())
}

/// A way out through `proxy`, with [`tls`] and [`resolver`].
pub fn way(proxy: ProxyChoice) -> Way {
    Way::new(tls(), Arc::new(Dialer::new(Settings::new("pod-iroh", proxy), resolver())), USER_AGENT)
}

/// A direct way out.
pub fn direct() -> Way {
    way(ProxyChoice::Direct)
}

/// An endpoint's options with [`tls`] and [`resolver`]
/// ([`crate::Options::new`]).
pub fn options() -> crate::Options {
    crate::Options::new(tls(), resolver())
}

/// A running relay; it stops when this is dropped.
pub struct TestRelay {
    /// `https://NAME:PORT`; `localhost` for [`spawn`].
    pub url: RelayUrl,
    /// The relay's certificate, as `--ca-file` and `SSL_CERT_FILE` take it.
    pub cert: PathBuf,
    _server: Server,
}

/// A relay on the loopback, with its certificate written into `dir`.
pub async fn spawn(dir: &Path) -> std::io::Result<TestRelay> {
    let (certs, server_config) = iroh_relay::server::testing::self_signed_tls_certs_and_config();
    run(dir, "localhost", certs, server_config).await
}

/// A relay on the loopback whose certificate is for `name`, which no
/// resolver knows: a stand-in proxy names it, so that each byte of the
/// relay's connections passes the proxy (PodUtils/podssh@T-156).
pub async fn spawn_named(dir: &Path, name: &str) -> std::io::Result<TestRelay> {
    let (cert, key) = self_signed(name)?;
    let certs = vec![cert];
    let server_config =
        rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(pod_tls::crypto::ring_classical()))
            .with_safe_default_protocol_versions()
            .map_err(std::io::Error::other)?
            .with_no_client_auth()
            .with_single_cert(certs.clone(), key.into())
            .map_err(std::io::Error::other)?;
    run(dir, name, certs, server_config).await
}

/// A self-signed certificate for `name` and its P-256 key. The curve is
/// named: the default key of rcgen changes between versions.
pub fn self_signed(
    name: &str,
) -> std::io::Result<(rustls::pki_types::CertificateDer<'static>, rustls::pki_types::PrivatePkcs8KeyDer<'static>)> {
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(std::io::Error::other)?;
    let params = rcgen::CertificateParams::new(vec![name.to_string()]).map_err(std::io::Error::other)?;
    let cert = params.self_signed(&key).map_err(std::io::Error::other)?;
    Ok((cert.der().clone(), rustls::pki_types::PrivatePkcs8KeyDer::from(key.serialize_der())))
}

async fn run(
    dir: &Path,
    name: &str,
    certs: Vec<rustls::pki_types::CertificateDer<'static>>,
    server_config: rustls::ServerConfig,
) -> std::io::Result<TestRelay> {
    let tls = TlsConfig::new((Ipv4Addr::LOCALHOST, 0), CertConfig::Manual { server_config });
    let mut relay = RelayConfig::new((Ipv4Addr::LOCALHOST, 0));
    relay.tls = Some(tls);
    let mut config = ServerConfig::default();
    config.relay = Some(relay);
    let server = Server::spawn(config).await.map_err(std::io::Error::other)?;
    let port = server.https_addr().ok_or_else(|| std::io::Error::other("the relay has no HTTPS address"))?.port();
    let url: RelayUrl = format!("https://{name}:{port}").parse().map_err(std::io::Error::other)?;
    let cert = dir.join(format!("relay-cert-{name}.pem"));
    std::fs::write(&cert, pem(certs.first().map(|c| c.as_ref()).unwrap_or_default()))?;
    Ok(TestRelay { url, cert, _server: server })
}

/// A certificate's DER as PEM; the stand-in server of pkarr writes its own
/// so (`crate::test_pkarr`).
pub(crate) fn pem(der: &[u8]) -> String {
    use base64::Engine as _;
    let text = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = String::from("-----BEGIN CERTIFICATE-----\n");
    for line in text.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap_or_default());
        out.push('\n');
    }
    out.push_str("-----END CERTIFICATE-----\n");
    out
}
