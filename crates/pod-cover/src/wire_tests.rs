//! The delegated credential of a cover name on its wire (podssh's
//! `delegated_tests.rs`): the fields, the window, the exporter binding and
//! the operator key that signs it.

use super::*;
use crate::CredentialError;

/// Two operator keys of the test's: the pinned one, and another that an
/// attacker might hold. Neither is derived from a certificate.
const SEED: [u8; 32] = [0x11; 32];
const OTHER_SEED: [u8; 32] = [0x22; 32];
const NAME: &str = "relay.example.org";

fn key() -> SigningKey {
    issuer_signing_key(&SEED)
}

fn other() -> SigningKey {
    issuer_signing_key(&OTHER_SEED)
}

fn issued(not_before: i64, not_after: i64, exporter: Option<&[u8]>) -> Credential {
    Credential::issue(&key(), NAME, NAME, not_before, not_after, [7; 32], exporter).unwrap()
}

/// A credential of the pinned key, its name and its exporter verifies; a
/// credential of another issuer, one past its window and one of another key
/// are refused by name.
#[test]
fn a_credential_is_refused_by_name_for_another_issuer_a_window_or_a_key() {
    let exporter = b"the exporter of this connection";
    let pinned = key().verifying_key();
    let verify = |credential: &Credential, at: &[u8], now| credential.verify(NAME, now, Some(at), &pinned);
    let credential = issued(1_000, 1_300, Some(exporter));
    assert_eq!(verify(&credential, exporter, 1_100), Ok(()));
    assert_eq!(verify(&credential, exporter, 1_300), Ok(()));

    // Another issuer, though the pinned key signed it: the field is checked
    // before the signature.
    let other_name =
        Credential::issue(&key(), "relay.other.example", "relay.other.example", 1_000, 1_300, [7; 32], Some(exporter))
            .unwrap();
    let refused = verify(&other_name, exporter, 1_100).unwrap_err();
    assert_eq!(refused, CredentialError::WrongIssuer);
    assert!(refused.to_string().contains("another name"), "{refused}");

    // A name that is not the chain's.
    let named = Credential::issue(&key(), NAME, "www.example.org", 1_000, 1_300, [7; 32], Some(exporter)).unwrap();
    assert_eq!(verify(&named, exporter, 1_100), Err(CredentialError::NameMismatch));

    // Past its window, and before it opens.
    let expired = issued(1_000, 1_100, Some(exporter));
    let refused = verify(&expired, exporter, 1_101).unwrap_err();
    assert_eq!(refused, CredentialError::Expired);
    assert!(refused.to_string().contains("expired"), "{refused}");
    assert_eq!(verify(&expired, exporter, 999), Err(CredentialError::NotYetValid));

    // Another exporter of the same name, and a credential of another key.
    assert_eq!(verify(&credential, b"another connection", 1_100), Err(CredentialError::WrongBinding));
    let forged = Credential::issue(&other(), NAME, NAME, 1_000, 1_300, [7; 32], Some(exporter)).unwrap();
    let refused = verify(&forged, exporter, 1_100).unwrap_err();
    assert_eq!(refused, CredentialError::Signature);
    assert!(refused.to_string().contains("signature"), "{refused}");
}

/// Two operator keys are two keys, and the secret file and the pinned key
/// read in hexadecimal.
#[test]
fn the_issuer_key_is_the_operator_s_and_its_files_read_in_hexadecimal() {
    assert_ne!(key().verifying_key(), other().verifying_key());
    let seed = hex::encode(SEED);
    assert_eq!(parse_issuer_seed(&format!("{seed}\n")).unwrap().verifying_key(), key().verifying_key());
    assert_eq!(parse_issuer_seed("zz").unwrap_err(), "the issuer secret is no hexadecimal");
    assert_eq!(parse_issuer_seed("0011").unwrap_err(), "the issuer secret is 2 bytes, not 32");
    let public = hex::encode(key().verifying_key().as_bytes());
    assert_eq!(parse_verifying_key(&public).unwrap(), key().verifying_key());
    assert_eq!(parse_verifying_key("00").unwrap_err(), "the issuer public key is 1 bytes, not 32");
}

/// The credential of the wire is the one that was issued, with the issuer
/// key that the answer names; its header form reads back whole.
#[test]
fn a_credential_survives_its_json_and_its_header() {
    let credential = issued(1_000, 1_300, Some(b"an exporter"));
    let text = encode(&credential);
    assert_eq!(decode(&text).unwrap(), credential);
    assert_eq!(decode_wire(&encode_wire(&credential)).unwrap(), credential);
    assert!(encode_wire(&credential).bytes().all(|b| b.is_ascii_hexdigit()), "no control byte in a header");
    let bare = issued(1_000, 1_300, None);
    assert_eq!(decode(&encode(&bare)).unwrap(), bare);
    let with_key = encode_with_issuer(&credential, &key().verifying_key());
    let (decoded, pinned) = decode_with_issuer(&with_key).unwrap();
    assert_eq!(decoded, credential);
    assert_eq!(pinned, key().verifying_key());
    let bad_number = text.replace("\"not_before\":1000", "\"not_before\":\"soon\"");
    let bad_signature = text.replace(&hex::encode(credential.signature), "00");
    for wrong in ["{}", "{\"issuer\":\"x\"}", bad_number.as_str(), bad_signature.as_str()] {
        assert!(decode(wrong).is_err(), "{wrong}");
    }
    assert!(decode_with_issuer(&text).unwrap_err().contains("issuer_key"));
    let short_key = with_key.replace(&hex::encode(key().verifying_key().as_bytes()), "00");
    assert!(decode_with_issuer(&short_key).is_err(), "a key that is not 32 bytes");
    assert_eq!(decode_wire("zz").unwrap_err(), "the credential header is no hexadecimal");
}

/// The subject key of a request reads back from its body, and a body of no
/// such key says why.
#[test]
fn the_subject_key_of_a_request_reads_from_its_body() {
    assert_eq!(subject_key(&subject_body([9; 32])), Ok([9; 32]));
    assert_eq!(subject_key("{}").unwrap_err(), "the request has no subject_key");
    assert_eq!(subject_key("{\"subject_key\":\"zz\"}").unwrap_err(), "the subject_key is no hexadecimal");
    assert_eq!(subject_key("{\"subject_key\":\"00\"}").unwrap_err(), "the subject_key is 1 bytes, not 32");
    assert!(subject_key("no json").unwrap_err().starts_with("the request: "));
}
