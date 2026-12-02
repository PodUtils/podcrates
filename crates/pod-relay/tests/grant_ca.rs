//! A certificate of a CA that is not Ed25519 (PodUtils/podssh#357, ask 4):
//! `Mint::sign_by` with an ECDSA P-256 CA and with a closure, and
//! `ForeignCert`, which reads and checks a certificate of an ECDSA or an
//! RSA CA.
//!
//! The fixtures: OpenSSH 9.6's `ssh-keygen -s CA -I ID -n alice[,git] -O
//! clear -O permit-pty [-O permit-port-forwarding] -V
//! 20261101000000Z:20261201000000Z -z SERIAL operator.pub` of the key of
//! the seed 0x11, with an ECDSA P-256 CA (`ecdsa-ca.pub`, serial 50) and
//! with an RSA CA of 3072 bits (`rsa-ca.pub`) by `rsa-sha2-512` (51) and by
//! `-t rsa-sha2-256` (52); the private halves of the CAs were thrown away.
#![cfg(all(feature = "grant-ecdsa", feature = "grant-rsa"))]

use std::path::PathBuf;

use base64::Engine as _;
use pod_identity::Identity;
use pod_relay::grant::{Cert, Detached, EcdsaP256, Extension, ForeignCert, Issuer, Mint};

const PERMITS: [Extension<'static>; 2] = [Extension::PermitPty, Extension::PermitPortForwarding];

/// The critical option `source-address`, a string of the list.
const SOURCE: &[u8] = b"\x00\x00\x00\x0a10.0.0.0/8";

/// What the ECDSA CA of the scalar 0x33 * 32 signs for [`mint`], as a
/// second writer (Python, with the point of the scalar on P-256 by its own
/// arithmetic) made it from PROTOCOL.certkeys and RFC 5656.
const SIGNED_HEX: &str = concat!(
    "000000207373682d656432353531392d636572742d763031406f70656e7373682e636f6d0000002003030303030303030303030303",
    "0303030303030303030303030303030303030300000020d04ab232742bb4ab3a1368bd4615e4e6d0224ab71a016baf8520a332c977",
    "873700000000000000090000000100000007676174657761790000001000000005616c69636500000003676974000000006955b900",
    "000000006955c710000000240000000e736f757263652d616464726573730000000e0000000a31302e302e302e302f380000003000",
    "0000167065726d69742d706f72742d666f7277617264696e67000000000000000a7065726d69742d70747900000000000000000000",
    "00680000001365636473612d736861322d6e69737470323536000000086e69737470323536000000410451a7580833898ea1b183cb",
    "d7350a4099078c6ef1c1e18e970cd7683035f25e7d0110522712b0b5a7cff081685486984a94e6831edac46e7360fa9d834a7a81a1",
);

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn fixture_text(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/grant").join(name);
    std::fs::read_to_string(&path).unwrap()
}

/// The SSH blob of the key of a `.pub` file.
fn key_blob(name: &str) -> Vec<u8> {
    let text = fixture_text(name);
    let encoded = text.split_whitespace().nth(1).unwrap();
    base64::engine::general_purpose::STANDARD.decode(encoded).unwrap()
}

fn ecdsa() -> EcdsaP256 {
    EcdsaP256::from_scalar(&[0x33; 32]).unwrap()
}

fn mint(principals: &[String]) -> Mint<'_> {
    Mint {
        nonce: [3; 32],
        key: Identity::from_seed(&[0x11; 32]).public(),
        serial: 9,
        key_id: "gateway",
        principals,
        valid_after: 1_767_225_600,
        valid_before: 1_767_229_200,
        critical: &[("source-address", SOURCE)],
    }
}

fn principals() -> Vec<String> {
    vec!["alice".to_string(), "git".to_string()]
}

/// The certificates of ssh-keygen with an ECDSA and an RSA CA read, name
/// their CA, and verify; a changed byte does not; the reader of a grant
/// refuses them.
#[test]
fn the_certificates_of_an_ecdsa_and_an_rsa_ca_read_and_verify() {
    let cases = [
        ("ecdsa-ca-cert.pub", "ecdsa-ca.pub", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp256", 50),
        ("rsa-ca-cert.pub", "rsa-ca.pub", "ssh-rsa", "rsa-sha2-512", 51),
        ("rsa256-ca-cert.pub", "rsa-ca.pub", "ssh-rsa", "rsa-sha2-256", 52),
    ];
    let operator = Identity::from_seed(&[0x11; 32]).public();
    for (file, ca, key_type, signature_type, serial) in cases {
        let text = fixture_text(file);
        let cert = ForeignCert::from_text(&text).unwrap();
        assert_eq!((cert.issuer_type, cert.signature_type, cert.serial), (key_type, signature_type, serial), "{file}");
        assert_eq!(cert.issuer, key_blob(ca), "{file}: the key of the CA");
        assert_eq!(cert.key, operator, "{file}");
        assert_eq!(cert.signed_by_issuer(), Ok(true), "{file}");
        assert_eq!(ForeignCert::from_blob(&cert.blob()).unwrap(), cert, "{file}: the wire form reads back");
        let names: Vec<&str> = cert.extensions.iter().map(|(n, _)| n.as_str()).collect();
        assert!(names.contains(&"permit-pty") || serial == 52, "{file}: {names:?}");
        // The serial's last byte, inside what the CA signed.
        let mut blob = cert.blob();
        let at = 4 + 32 + 4 + 32 + 4 + 32 + 7;
        blob[at] ^= 1;
        assert_eq!(ForeignCert::from_blob(&blob).unwrap().signed_by_issuer(), Ok(false), "{file}: a changed serial");
        let why = Cert::from_text(&text).unwrap_err();
        assert!(why.contains("not an Ed25519 key"), "{file}: {why}");
    }
}

/// An ECDSA CA signs what a second writer gives, with a signature that
/// verifies, the same bytes each time (RFC 6979); the certificate reads
/// back whole.
#[test]
fn an_ecdsa_ca_signs_the_bytes_of_a_second_writer() {
    let principals = principals();
    let ca = ecdsa();
    let to_sign = mint(&principals).unsigned(&ca.key_blob(), &PERMITS).unwrap();
    assert_eq!(hex(to_sign.data()), SIGNED_HEX);
    let cert = mint(&principals).sign_by(&ca, &PERMITS).unwrap();
    assert_eq!((cert.issuer_type, cert.signature_type), ("ecdsa-sha2-nistp256", "ecdsa-sha2-nistp256"));
    assert_eq!(cert.signed_by_issuer(), Ok(true));
    assert_eq!(ForeignCert::from_text(&cert.to_line("gateway")).unwrap(), cert);
    assert_eq!(mint(&principals).sign_by(&ca, &PERMITS).unwrap().blob(), cert.blob(), "deterministic");
    assert_eq!(cert.critical, [("source-address".to_string(), SOURCE.to_vec())]);
}

/// A closure is an issuer: over an Ed25519 key it gives the bytes of
/// `sign_with`, and over the ECDSA CA those of the CA; the signature of an
/// agent that answers later ends the certificate of `unsigned`.
#[test]
fn a_closure_issuer_signs_as_the_key_that_it_holds() {
    let principals = principals();
    let ed = Identity::from_seed(&[0x22; 32]);
    let closure = Detached::new(Issuer::key_blob(&ed), |data: &[u8]| Issuer::sign(&ed, data));
    let by_closure = mint(&principals).sign_by(&closure, &PERMITS).unwrap();
    let by_key = mint(&principals).sign_with(&ed, &PERMITS).unwrap();
    assert_eq!(by_closure.blob(), by_key.blob(), "the bytes of sign_with");
    assert_eq!(by_closure.signed_by_issuer(), Ok(true));
    assert_eq!(Cert::from_blob(&by_closure.blob()).unwrap(), by_key, "an Ed25519 CA gives a Cert");
    let ca = ecdsa();
    let closure = Detached::new(ca.key_blob(), |data: &[u8]| ca.sign(data));
    let by_closure = mint(&principals).sign_by(&closure, &PERMITS).unwrap();
    assert_eq!(by_closure.blob(), mint(&principals).sign_by(&ca, &PERMITS).unwrap().blob());
    let to_sign = mint(&principals).unsigned(&ca.key_blob(), &PERMITS).unwrap();
    let signature = ca.sign(to_sign.data()).unwrap();
    assert_eq!(to_sign.finish(&signature).unwrap(), by_closure);
}

/// A signer whose signature is not one that its key gives is refused
/// (`ssh-rsa` of SHA-1 among them), and so are a key that is no key of a
/// CA and the error of a signer.
#[test]
fn a_signer_whose_name_is_not_in_the_list_is_refused() {
    let principals = principals();
    let rsa = key_blob("rsa-ca.pub");
    let sha1 = Detached::new(rsa.clone(), |_: &[u8]| {
        let mut out = Vec::new();
        for part in [&b"ssh-rsa"[..], &[1; 384][..]] {
            out.extend_from_slice(&(part.len() as u32).to_be_bytes());
            out.extend_from_slice(part);
        }
        Ok(out)
    });
    let why = mint(&principals).sign_by(&sha1, &PERMITS).unwrap_err();
    assert!(why.contains("\"ssh-rsa\"") && why.contains("rsa-sha2-256 or rsa-sha2-512"), "{why}");
    let mut dss = Vec::new();
    for part in [&b"ssh-dss"[..], &[1; 4][..]] {
        dss.extend_from_slice(&(part.len() as u32).to_be_bytes());
        dss.extend_from_slice(part);
    }
    let why = mint(&principals).unsigned(&dss, &PERMITS).unwrap_err();
    assert!(why.contains("ssh-dss"), "{why}");
    let agent = Detached::new(rsa, |_: &[u8]| Err("the agent does not hold the CA key".to_string()));
    assert_eq!(mint(&principals).sign_by(&agent, &PERMITS).unwrap_err(), "the agent does not hold the CA key");
    let twice = [Extension::PermitPty, Extension::PermitPty];
    assert!(mint(&principals).sign_by(&ecdsa(), &twice).unwrap_err().contains("twice"));
}

/// OpenSSH reads the certificate of the ECDSA CA, and checks its signature
/// as it reads it. The test skips where `ssh-keygen` is not installed.
#[test]
fn ssh_keygen_reads_the_certificate_of_an_ecdsa_ca() {
    let principals = principals();
    let cert = mint(&principals).sign_by(&ecdsa(), &PERMITS).unwrap();
    let dir = std::env::temp_dir().join(format!("pod-relay-grant-ca-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("key-cert.pub");
    std::fs::write(&path, cert.to_line("gateway") + "\n").unwrap();
    let out = std::process::Command::new("ssh-keygen").arg("-L").arg("-f").arg(&path).output();
    let _ = std::fs::remove_dir_all(&dir);
    let out = match out {
        Ok(out) => out,
        Err(e) => return pod_testkit::host::skip_line(&format!("no ssh-keygen: {e}")),
    };
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.contains("Signing CA: ECDSA") && text.contains("(using ecdsa-sha2-nistp256)"), "{text}");
    assert!(text.contains("Key ID: \"gateway\"") && text.contains("permit-pty"), "{text}");
}
