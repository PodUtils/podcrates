use std::io;

use pod_core::failure::joined;

use super::*;

fn no_socket(kind: io::ErrorKind, words: &str) -> Failure {
    Failure::io(Stage::Connect, "no UDP socket for QUIC", io::Error::new(kind, words))
}

/// An address whose endpoint has no UDP socket: the line of the race says
/// the error of the system, not only "no UDP socket for QUIC"
/// (PodUtils/podssh#360, ask 1).
#[test]
fn a_failed_socket_keeps_its_cause_in_the_line_of_the_race() {
    let failure = none_answered(vec![no_socket(io::ErrorKind::PermissionDenied, "the sandbox refused it")]);
    let line = failure.chain();
    assert!(line.contains("no UDP socket for QUIC: the sandbox refused it"), "{line}");
    assert_eq!(joined(&failure), line);
    assert_eq!(failure.io_cause().map(|e| e.kind()), Some(io::ErrorKind::PermissionDenied));
    assert_eq!(failure.class, Class::of_io(io::ErrorKind::PermissionDenied));
}

/// Each address says its cause once, also one that is not the last.
#[test]
fn each_address_says_its_cause_once() {
    let quoted = io::Error::from(io::ErrorKind::ConnectionRefused);
    let words = quoted.to_string();
    let refused = Failure::caused(Stage::Quic, Class::Refused, format!("192.0.2.2:443: QUIC: {words}"), quoted);
    let failure = none_answered(vec![no_socket(io::ErrorKind::AddrNotAvailable, "no address of IPv6"), refused]);
    let line = failure.chain();
    assert!(line.contains("no UDP socket for QUIC: no address of IPv6"), "{line}");
    assert_eq!(line.matches(&words).count(), 1, "{line}");
    assert_eq!(joined(&failure), line);
}

/// The class: a timeout when each address timed out, else the first other.
#[test]
fn the_class_is_the_first_that_is_not_a_timeout() {
    let silent = || Failure::new(Stage::Quic, Class::Timeout, "192.0.2.1:443: no answer over QUIC within 5 s");
    assert_eq!(none_answered(vec![silent(), silent()]).class, Class::Timeout);
    let mixed = none_answered(vec![silent(), no_socket(io::ErrorKind::PermissionDenied, "refused")]);
    assert_eq!(mixed.class, Class::of_io(io::ErrorKind::PermissionDenied));
    let none = none_answered(Vec::new());
    assert_eq!((none.class, none.text()), (Class::Usage, "no address to try over QUIC"));
}

/// The list of Cloudflare's resolvers for `crypto.cloudflare.com`, whose
/// public name is `cloudflare-ech.com`.
const LIST: [u8; 71] = [
    0x00, 0x45, 0xfe, 0x0d, 0x00, 0x41, 0xe2, 0x00, 0x20, 0x00, 0x20, 0x74, 0x6a, 0x21, 0x42, 0x67, 0xa6, 0x77, 0xd3,
    0x0d, 0x5e, 0x00, 0x6d, 0xf1, 0x43, 0xd7, 0xc9, 0xf3, 0xfa, 0x35, 0xeb, 0xcf, 0x19, 0x1c, 0xa7, 0xcf, 0x31, 0xdf,
    0xae, 0x98, 0x2e, 0x64, 0x1b, 0x00, 0x04, 0x00, 0x01, 0x00, 0x01, 0x00, 0x12, 0x63, 0x6c, 0x6f, 0x75, 0x64, 0x66,
    0x6c, 0x61, 0x72, 0x65, 0x2d, 0x65, 0x63, 0x68, 0x2e, 0x63, 0x6f, 0x6d, 0x00, 0x00,
];

/// With an ECH configuration, the first hello of a QUIC client names the
/// list's public name, never the host (PodUtils/podssh#438, ask 3);
/// without one, it names the host.
#[test]
fn a_tls_with_ech_seals_the_quic_hello() {
    const NAME: &str = "relay.example.org";
    let first_hello = |ech| {
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let roots = Arc::new(pod_tls::roots_from_compiled_set().roots);
        let tls = tls(provider, roots, &[b"podssh-relay/1"], ech).expect("QUIC's TLS");
        let name = rustls_pki_types::ServerName::try_from(NAME).expect("a name");
        let mut quic = rustls::quic::ClientConnection::new(tls, rustls::quic::Version::V1, name, Vec::new())
            .expect("a QUIC client");
        let mut hello = Vec::new();
        quic.write_hs(&mut hello);
        hello
    };
    let has = |hello: &[u8], part: &[u8]| hello.windows(part.len()).any(|w| w == part);
    let sealed = first_hello(Some(pod_tls::ech::mode_of(&LIST).expect("a list that the client seals with")));
    assert!(!has(&sealed, NAME.as_bytes()), "the sealed hello names the host");
    assert!(has(&sealed, b"cloudflare-ech.com"), "the sealed hello names the public name");
    assert!(has(&first_hello(None), NAME.as_bytes()), "a plain hello names the host");
}
