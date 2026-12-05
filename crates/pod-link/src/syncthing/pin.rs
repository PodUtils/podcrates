//! The TLS of the control connection to a relay: ALPN `bep-relay`, the
//! certificate of this device (the Ed25519 certificate of its
//! `pod-identity`), and a relay whose certificate has the pinned device ID.
//! A relay presents a self-signed certificate: its device ID, not a CA,
//! names it.

use std::fmt;
use std::sync::Arc;

use pod_identity::Identity;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, WebPkiSupportedAlgorithms, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::sign::CertifiedKey;
use rustls::{CertificateError, DigitallySignedStruct, OtherError, SignatureScheme};

use super::DeviceId;

/// The ALPN of the protocol connection of a relay.
pub const ALPN: &[u8] = b"bep-relay";

/// A relay that presented another device ID than the pinned one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unpinned {
    pub got: DeviceId,
    pub want: DeviceId,
}

impl fmt::Display for Unpinned {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the relay is the device {}, not {}", self.got, self.want)
    }
}

impl std::error::Error for Unpinned {}

/// The verifier of the relay: its certificate has the pinned device ID,
/// and the handshake signature is made with the key of that certificate.
#[derive(Debug)]
struct PinnedDevice {
    device: DeviceId,
    schemes: WebPkiSupportedAlgorithms,
}

impl ServerCertVerifier for PinnedDevice {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let got = DeviceId::of_certificate(end_entity.as_ref());
        if got != self.device {
            let refused = Unpinned { got, want: self.device };
            return Err(CertificateError::Other(OtherError(Arc::new(refused))).into());
        }
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(message, cert, dss, &self.schemes)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(message, cert, dss, &self.schemes)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.schemes.supported_schemes()
    }
}

/// The certificate of this device, at each request of the relay.
#[derive(Debug)]
struct Presents(Arc<CertifiedKey>);

impl rustls::client::ResolvesClientCert for Presents {
    fn resolve(&self, _hints: &[&[u8]], _schemes: &[SignatureScheme]) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }

    fn has_certs(&self) -> bool {
        true
    }
}

/// The device ID of `identity`: the one of its certificate.
pub fn device_of(identity: &Identity) -> DeviceId {
    DeviceId::of_certificate(pod_tls::peer::certificate(identity).as_ref())
}

/// A client of the relay of `relay` that presents `identity`.
pub fn client_config(
    provider: Arc<CryptoProvider>,
    identity: Arc<Identity>,
    relay: DeviceId,
) -> Result<Arc<rustls::ClientConfig>, rustls::Error> {
    let verifier = Arc::new(PinnedDevice { device: relay, schemes: provider.signature_verification_algorithms });
    let mut config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_client_cert_resolver(Arc::new(Presents(pod_tls::peer::certified_key(identity))));
    config.alpn_protocols = vec![ALPN.to_vec()];
    config.resumption = rustls::client::Resumption::disabled();
    Ok(Arc::new(config))
}
