//! The parts that each carrier with the pin of an Ed25519 key shares
//! (`tcp`, `ws`, `h2`, `quic`, `udp`): the name of the ClientHello, the
//! class of a failure of the way out, a refused key in a failed handshake,
//! the key that the peer proved, the dial through the way out, and the key
//! of a dial address.

use std::fmt;
use std::io;

use std::net::SocketAddr;

use pod_core::{Class, Connected, Dial, Failure, Resolve, Stage, Target};
use pod_identity::{KeyName, PublicKey};
use pod_tls::peer::{self, refusal};
use rustls::pki_types::ServerName;
use tokio::time::{Duration, Instant, timeout_at};

use crate::carrier::{CarrierError, CarrierErrorKind};

/// The name of the ClientHello: a DNS name goes as SNI, an address sends
/// none. No side checks it: the pin names the peer.
pub(crate) fn server_name(carrier: &'static str, target: &Target) -> Result<ServerName<'static>, CarrierError> {
    match target {
        Target::Addr(addr) => Ok(ServerName::IpAddress(addr.ip().into())),
        Target::Name { host, .. } => ServerName::try_from(host.clone()).map_err(|_| {
            CarrierError::new(carrier, CarrierErrorKind::Usage, format!("{host:?} is no DNS name and no address"))
        }),
    }
}

/// The key of the listener and the rest of a dial address `KEY@REST`;
/// `form` names the whole form for the error.
pub(crate) fn key_at<'a>(
    carrier: &'static str,
    address: &'a str,
    form: &str,
) -> Result<(KeyName, &'a str), CarrierError> {
    let (key, rest) = address.split_once('@').ok_or_else(|| {
        CarrierError::new(
            carrier,
            CarrierErrorKind::Usage,
            format!("{address:?}: give {form}, with the key of the listener"),
        )
    })?;
    let key = KeyName::parse(key).ok_or_else(|| {
        CarrierError::new(
            carrier,
            CarrierErrorKind::Usage,
            format!("{key:?} is no key: give the key in hex or base32, its SHA256: fingerprint or its display form"),
        )
    })?;
    Ok((key, rest))
}

/// The address of `target` for a carrier of datagrams: the address
/// itself, or the first address of its name from `resolver`, else from the
/// system, within `limit`.
#[cfg_attr(not(any(feature = "quic", feature = "udp")), allow(dead_code))]
pub(crate) async fn resolve(
    carrier: &'static str,
    resolver: Option<&dyn Resolve>,
    target: &Target,
    limit: Duration,
) -> Result<SocketAddr, CarrierError> {
    let (host, port) = match target {
        Target::Addr(addr) => return Ok(*addr),
        Target::Name { host, port } => (host, *port),
    };
    let late = || {
        CarrierError::new(
            carrier,
            CarrierErrorKind::Io(io::ErrorKind::TimedOut),
            format!("the resolution of {host} took more than {limit:?}"),
        )
    };
    let deadline = Instant::now() + limit;
    let found = match resolver {
        Some(resolver) => timeout_at(deadline, resolver.resolve(host, port, deadline))
            .await
            .map_err(|_| late())?
            .map_err(|f| of_failure(carrier, target, &resolver.label(), f))?,
        None => timeout_at(deadline, tokio::net::lookup_host((host.as_str(), port)))
            .await
            .map_err(|_| late())?
            .map_err(|e| CarrierError::io(carrier, format!("the resolution of {host}"), e))?
            .collect(),
    };
    found
        .first()
        .copied()
        .ok_or_else(|| CarrierError::new(carrier, CarrierErrorKind::NotFound, format!("{host} has no address")))
}

/// A dial of `target` through `way` within `limit`. The tcp carrier has a
/// dial of its own, so a build of `tcp` alone has no caller.
#[cfg_attr(not(any(feature = "ws", feature = "h2")), allow(dead_code))]
pub(crate) async fn dial(
    carrier: &'static str,
    way: &dyn Dial,
    target: &Target,
    limit: Duration,
) -> Result<Connected, CarrierError> {
    let label = way.label();
    let deadline = Instant::now() + limit;
    match timeout_at(deadline, way.dial(target, deadline)).await {
        Err(_) => Err(CarrierError::new(
            carrier,
            CarrierErrorKind::Io(io::ErrorKind::TimedOut),
            format!("connect to {target} through {label}: no answer in {limit:?}"),
        )),
        Ok(Err(failure)) => Err(of_failure(carrier, target, &label, failure)),
        Ok(Ok(connected)) => Ok(connected),
    }
}

/// A failure of the way out, as an error of the carrier with its class.
pub(crate) fn of_failure(carrier: &'static str, target: &Target, label: &str, failure: Failure) -> CarrierError {
    let kind = match failure.class {
        Class::Usage => CarrierErrorKind::Usage,
        Class::NotFound => CarrierErrorKind::NotFound,
        Class::Refused | Class::Policy | Class::Revoked => CarrierErrorKind::Refused,
        Class::Timeout => CarrierErrorKind::Io(io::ErrorKind::TimedOut),
        Class::Protocol => CarrierErrorKind::Io(io::ErrorKind::InvalidData),
        _ => CarrierErrorKind::Unavailable,
    };
    let text = match failure.stage {
        Stage::Dns => format!("resolve {target} through {label}"),
        _ => format!("connect to {target} through {label}"),
    };
    // A connect that this host refuses is no refusal of a peer (T-3055).
    let host =
        failure.stage != Stage::Dns && failure.io_cause().is_some_and(|e| e.kind() == io::ErrorKind::PermissionDenied);
    let (kind, text) = if host {
        (CarrierErrorKind::Unavailable, format!("{text}: {}", crate::carrier::HOST_REFUSES))
    } else {
        (kind, text)
    };
    // The failure itself is the source: inside an io::Error, a walk of the
    // chain skips it and its stage.
    CarrierError::with_source(carrier, kind, text, failure)
}

/// The alert of TLS in `e` with which the peer refused the certificate of
/// this end.
fn refused_alert(e: &io::Error) -> Option<rustls::AlertDescription> {
    use rustls::AlertDescription as A;
    match e.get_ref().and_then(|inner| inner.downcast_ref::<rustls::Error>()) {
        Some(rustls::Error::AlertReceived(
            alert @ (A::CertificateUnknown
            | A::BadCertificate
            | A::AccessDenied
            | A::UnsupportedCertificate
            | A::CertificateRequired),
        )) => Some(*alert),
        _ => None,
    }
}

/// A failed handshake: `Refused` with the key that the peer proved, when
/// the pin of this end refused it; `KeyRefused` when the peer refused the
/// key of this end. The source of a refusal is the typed refusal itself:
/// the error of rustls around it writes a Debug dump.
pub(crate) fn tls_error(carrier: &'static str, text: String, e: io::Error) -> CarrierError {
    if let Some(found) = refusal(&e) {
        return CarrierError::with_source(carrier, CarrierErrorKind::Refused, text, found);
    }
    match refused_alert(&e) {
        Some(alert) => CarrierError::with_source(
            carrier,
            CarrierErrorKind::KeyRefused,
            format!("{text}: the peer refused the key of this end ({alert:?})"),
            e,
        ),
        None => CarrierError::io(carrier, text, e),
    }
}

/// The error of the wait for the first answer of the listener: an alert
/// of a refused certificate is a refusal of the key of this end
/// (`KeyRefused`).
pub(crate) fn answer_error(carrier: &'static str, target: &Target, own: &PublicKey, e: io::Error) -> CarrierError {
    match refused_alert(&e) {
        Some(alert) => CarrierError::with_source(
            carrier,
            CarrierErrorKind::KeyRefused,
            format!("the listener at {target} refused the key of this end, {} ({alert:?})", own.fingerprint()),
            e,
        ),
        _ if e.kind() == io::ErrorKind::UnexpectedEof => {
            CarrierError::io(carrier, format!("the listener at {target} closed before it took this end"), e)
        }
        _ => tls_error(carrier, format!("the acceptance of the listener at {target}"), e),
    }
}

/// The ALPN of a handshake must be `want`.
pub(crate) fn check_alpn(
    carrier: &'static str,
    alpn: Option<&[u8]>,
    want: &[u8],
    peer: &dyn fmt::Display,
) -> Result<(), CarrierError> {
    match alpn {
        Some(got) if got == want => Ok(()),
        _ => Err(CarrierError::new(
            carrier,
            CarrierErrorKind::Io(io::ErrorKind::InvalidData),
            format!("the peer at {peer} took no ALPN {}", String::from_utf8_lossy(want)),
        )),
    }
}

/// The key that the peer proved. The verifier of `pod_tls::peer` let the
/// handshake end only with one.
pub(crate) fn proved(
    carrier: &'static str,
    certificates: Option<&[rustls::pki_types::CertificateDer<'_>]>,
    peer: &dyn fmt::Display,
) -> Result<PublicKey, CarrierError> {
    peer::peer_key(certificates).ok_or_else(|| {
        CarrierError::new(
            carrier,
            CarrierErrorKind::Io(io::ErrorKind::InvalidData),
            format!("the peer at {peer} proved no Ed25519 key"),
        )
    })
}

/// The provider makes TLS 1.3 and verifies Ed25519, and the host gives a
/// TCP socket ([`crate::loopback::tcp_available`]).
pub(crate) fn available(carrier: &'static str, provider: &rustls::crypto::CryptoProvider) -> Result<(), CarrierError> {
    peer::supports(provider).map_err(|why| CarrierError::new(carrier, CarrierErrorKind::Unavailable, why))?;
    crate::loopback::tcp_available(carrier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pod_identity::Identity;
    use pod_tls::peer::Refusal;

    /// Each error of a chain, from the top.
    fn chain(e: &(dyn std::error::Error + 'static)) -> Vec<String> {
        let mut out = Vec::new();
        let mut at = Some(e);
        while let Some(e) = at {
            out.push(e.to_string());
            at = e.source();
        }
        out
    }

    /// A key that the pin refused: the chain names the key one time, in
    /// one form, and no error of the chain writes a Debug dump. The typed
    /// refusal stays in the chain.
    #[test]
    fn a_key_that_the_pin_refused_is_named_once_with_no_debug_text() {
        let key = Identity::from_seed(&[7; 32]).public();
        let handshake = io::Error::new(io::ErrorKind::InvalidData, rustls::Error::from(Refusal::Unpinned(key)));
        let e = tls_error("tcp", "the TLS handshake with 127.0.0.1:1".into(), handshake);
        assert_eq!(e.kind, CarrierErrorKind::Refused);
        assert_eq!(refusal(&e), Some(Refusal::Unpinned(key)), "{e}");
        let line = e.to_string();
        assert_eq!(line.matches(&key.fingerprint()).count(), 1, "{line}");
        assert!(!line.contains(&key.display_fingerprint()), "{line}");
        for each in chain(&e) {
            assert!(!each.contains('('), "a Debug dump in the chain: {each}");
        }
    }

    /// A failed resolution of the way out says "resolve", and the chain
    /// holds the `Failure` with its stage; the failure of the carrier keeps
    /// that stage. A failure of another stage says "connect".
    #[test]
    fn a_failed_resolution_of_the_way_out_keeps_its_stage_in_the_pin_chain() {
        let target: Target = "far.example:443".parse().unwrap();
        let failure = Failure::new(Stage::Dns, Class::NotFound, "far.example has no address");
        let e = of_failure("tcp", &target, "the resolver", failure);
        let line = e.to_string();
        assert!(line.starts_with("the tcp carrier: resolve far.example:443 through the resolver: "), "{line}");
        let source = std::error::Error::source(&e).expect("a source");
        let inner = source.downcast_ref::<Failure>().expect("the failure of the way out in the chain");
        assert_eq!(inner.stage, Stage::Dns);
        assert_eq!(e.kind, CarrierErrorKind::NotFound);
        assert_eq!(Failure::from(e).stage, Stage::Dns);

        let failure = Failure::new(Stage::Proxy, Class::Refused, "the proxy said 403");
        let e = of_failure("tcp", &target, "the proxy", failure);
        assert!(e.to_string().starts_with("the tcp carrier: connect to far.example:443 through the proxy: "), "{e}");
        assert_eq!(Failure::from(e).stage, Stage::Proxy);
    }
}
