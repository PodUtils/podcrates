//! `server::generate_key`: the key passes the curve check of the server and
//! carries a handshake; a P-384 key, which rcgen can make, is refused with
//! a line that names the helper.

use std::sync::Arc;

use base64::Engine as _;
use pod_tls::server::{certified, generate_key, signing_key};
use rcgen::{CertificateParams, KeyPair};
use rustls::pki_types::{CertificateDer, ServerName};

fn pem(der: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    format!("-----BEGIN PRIVATE KEY-----\n{b64}\n-----END PRIVATE KEY-----\n")
}

#[test]
fn a_generated_key_passes_the_curve_check_and_differs_each_time() {
    let one = generate_key().expect("a key");
    let two = generate_key().expect("a key");
    assert_ne!(*one, *two);
    signing_key(pem(&one).as_bytes()).expect("the server takes the key");
    let pair = KeyPair::try_from(one.as_slice()).expect("rcgen reads the key");
    assert_eq!(pair.algorithm(), &rcgen::PKCS_ECDSA_P256_SHA256);
}

#[test]
fn a_generated_key_carries_a_handshake() {
    let provider = Arc::new(pod_tls::crypto::ring_classical());
    let der = generate_key().expect("a key");
    let pair = KeyPair::try_from(der.as_slice()).expect("rcgen reads the key");
    let cert = CertificateParams::new(vec!["localhost".to_string()]).unwrap().self_signed(&pair).unwrap();
    let key_pem = pem(&der);
    let server = pod_tls::server::server_config(provider.clone(), cert.pem().as_bytes(), key_pem.as_bytes(), &[])
        .expect("the server takes the pair");
    let mut roots = rustls::RootCertStore::empty();
    roots.add(CertificateDer::from(cert.der().to_vec())).unwrap();
    let client = rustls::ClientConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS13])
        .unwrap()
        .with_root_certificates(roots)
        .with_no_client_auth();
    let mut client =
        rustls::ClientConnection::new(Arc::new(client), ServerName::try_from("localhost").unwrap()).unwrap();
    let mut server = rustls::ServerConnection::new(server).unwrap();
    while client.is_handshaking() || server.is_handshaking() {
        let mut buf = Vec::new();
        client.write_tls(&mut buf).unwrap();
        server.read_tls(&mut buf.as_slice()).unwrap();
        server.process_new_packets().expect("the server accepts the hello");
        let mut buf = Vec::new();
        server.write_tls(&mut buf).unwrap();
        client.read_tls(&mut buf.as_slice()).unwrap();
        client.process_new_packets().expect("the client verifies the server");
    }
}

#[test]
fn a_p384_key_is_refused_with_a_line_that_names_the_helper() {
    let pair = KeyPair::generate_for(&rcgen::PKCS_ECDSA_P384_SHA384).expect("a P-384 key");
    let why = signing_key(pair.serialize_pem().as_bytes()).unwrap_err();
    assert!(why.contains("not P-256"), "{why}");
    assert!(why.contains("pod_tls::server::generate_key()"), "{why}");
    let cert = CertificateParams::new(vec!["localhost".to_string()]).unwrap().self_signed(&pair).unwrap();
    let why = certified(cert.pem().as_bytes(), pair.serialize_pem().as_bytes()).err().expect("refused").to_string();
    assert!(why.contains("pod_tls::server::generate_key()"), "{why}");
}
