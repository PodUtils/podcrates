//! The fetch of a release on a host behind a proxy that signs TLS again
//! with a private CA: the trust is the consumer's `pod_tls::Context`. The
//! CA file comes from the environment (`SSL_CERT_FILE` and the other
//! variables of `pod_tls::BUNDLE_VARS`), or from a flag of the consumer that
//! wins over it. The file is used alone. With no such file the check of the
//! certificate stays on and the fetch fails. A TLS stand-in on the loopback
//! with a private CA plays the proxy.

use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use pod_proxy::{Client, Dialer, ProxyChoice, Settings};
use pod_release::Error;
use pod_release::fetch::Fetcher;
use pod_testkit::stand::{Answer, Io, Request, Stand, Wrap};
use pod_tls::{CaFile, env_bundle};
use rcgen::{BasicConstraints, CertificateParams, DnType, IsCa, Issuer, KeyPair};
use rustls::{ServerConnection, StreamOwned};

/// The name of the stand-in; the resolver pins it to the loopback.
const NAME: &str = "releases.test";
const BODY: &[u8] = b"the bytes of SHA256SUMS\n";

/// A private CA: its certificate as PEM, and the server configuration of a
/// leaf for [`NAME`] that it signs.
fn private_ca(label: &str) -> (String, Arc<rustls::ServerConfig>) {
    let key = KeyPair::generate().expect("a CA key");
    let mut params = CertificateParams::new(Vec::<String>::new()).expect("CA parameters");
    params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
    params.distinguished_name.push(DnType::CommonName, label);
    let pem = params.self_signed(&key).expect("a CA certificate").pem();
    let issuer = Issuer::new(params, key);
    let leaf_key = KeyPair::generate().expect("a leaf key");
    let leaf = CertificateParams::new(vec![NAME.to_string()])
        .expect("leaf parameters")
        .signed_by(&leaf_key, &issuer)
        .expect("a leaf certificate");
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("TLS versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(leaf.der().to_vec())],
            rustls::pki_types::PrivateKeyDer::Pkcs8(leaf_key.serialize_der().into()),
        )
        .expect("a server configuration");
    (pem, Arc::new(config))
}

/// An HTTPS stand-in for [`NAME`] with the leaf of `config`.
fn https(config: Arc<rustls::ServerConfig>) -> Stand {
    let wrap: Wrap = Arc::new(move |tcp| {
        let connection = ServerConnection::new(config.clone()).map_err(std::io::Error::other)?;
        Ok(Box::new(StreamOwned::new(connection, tcp)) as Box<dyn Io>)
    });
    Stand::http_over(|_: &Request| Answer::new(200, BODY), wrap).expect("a stand-in")
}

/// A fetcher, HTTPS only, whose context takes `ca_file` alone when given,
/// and no system bundle: the roots of the host of the test must not decide
/// the result.
fn fetcher(ca_file: Option<CaFile>) -> Fetcher {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut settings = pod_tls::Settings::new(pod_tls::Words::new("pod-release"));
    settings.system_bundles = Vec::new();
    settings.ca_file = ca_file;
    let context = Arc::new(pod_tls::Context::new(provider, settings));
    let loopback = IpAddr::from([127, 0, 0, 1]);
    let resolve = pod_proxy::resolve::System::with_pins(vec![(NAME.to_string(), loopback)]);
    let dialer = Dialer::new(Settings::new("pod-release", ProxyChoice::Direct), Arc::new(resolve));
    Fetcher::new(Client::new(context, Arc::new(dialer)))
}

/// The CA file that a consumer gives its context: its flag when given, else
/// the bundle that the environment `env` names.
fn chosen(flag: Option<&Path>, env: &[(&str, &Path)]) -> Option<CaFile> {
    if let Some(path) = flag {
        return Some(CaFile::new("--ca-bundle", path));
    }
    let get = |var: &str| env.iter().find(|(v, _)| *v == var).map(|(_, p)| p.display().to_string());
    env_bundle(get).0.map(CaFile::from)
}

async fn get(fetcher: &Fetcher, stand: &Stand) -> Result<Vec<u8>, Error> {
    let url = format!("https://{NAME}:{}/PodUtils/podcrates/releases/download/v1.0.0/SHA256SUMS", stand.port());
    fetcher.get(&url, "application/octet-stream", 1 << 16, Duration::from_secs(10)).await
}

fn write(dir: &Path, name: &str, pem: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, pem).expect("write a CA file");
    path
}

#[tokio::test]
async fn the_ca_file_of_the_environment_trusts_the_proxy() {
    let dir = tempfile::tempdir().unwrap();
    let (pem, config) = private_ca("the CA of a proxy");
    let stand = https(config);
    let corp = write(dir.path(), "corp.pem", &pem);
    let ca = chosen(None, &[("SSL_CERT_FILE", &corp)]);
    assert_eq!(ca, Some(CaFile::new("SSL_CERT_FILE", corp.clone())));
    assert_eq!(get(&fetcher(ca), &stand).await.unwrap(), BODY);
    // The other variables of the order are read too.
    let ca = chosen(None, &[("CURL_CA_BUNDLE", &corp)]);
    assert_eq!(get(&fetcher(ca), &stand).await.unwrap(), BODY);
}

#[tokio::test]
async fn with_no_ca_file_the_check_stays_on() {
    let (_, config) = private_ca("the CA of a proxy");
    let stand = https(config);
    // The compiled-in roots alone do not trust the private CA.
    let err = get(&fetcher(chosen(None, &[])), &stand).await.unwrap_err();
    assert!(matches!(&err, Error::Unavailable(why) if why.contains("certificate")), "{err:?}");
}

#[tokio::test]
async fn the_flag_wins_over_the_environment_and_is_used_alone() {
    let dir = tempfile::tempdir().unwrap();
    let (pem, config) = private_ca("the CA of a proxy");
    let (other, _) = private_ca("another CA");
    let stand = https(config);
    let right = write(dir.path(), "right.pem", &pem);
    let wrong = write(dir.path(), "wrong.pem", &other);
    let ca = chosen(Some(&right), &[("SSL_CERT_FILE", &wrong)]);
    assert_eq!(get(&fetcher(ca), &stand).await.unwrap(), BODY);
    // A flag that names another CA is not helped by the environment.
    let ca = chosen(Some(&wrong), &[("SSL_CERT_FILE", &right)]);
    let err = get(&fetcher(ca), &stand).await.unwrap_err();
    assert!(matches!(&err, Error::Unavailable(why) if why.contains("certificate")), "{err:?}");
}

#[tokio::test]
async fn a_ca_file_with_no_certificate_is_an_error_not_a_fall_back() {
    let dir = tempfile::tempdir().unwrap();
    let (_, config) = private_ca("the CA of a proxy");
    let stand = https(config);
    let empty = write(dir.path(), "empty.pem", "");
    let err = get(&fetcher(chosen(Some(&empty), &[])), &stand).await.unwrap_err();
    assert!(matches!(&err, Error::Unavailable(why) if why.contains("--ca-bundle")), "{err:?}");
}
