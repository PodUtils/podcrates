//! The client's side of `POST /v1/delegate` (podssh-ws `delegated.rs`,
//! `request_and_verify`): the request, the one answer read from its bytes,
//! and the check of the credential against the issuer key of the answer.

use super::*;
use crate::wire;

const SEED: [u8; 32] = [0x11; 32];
const NAME: &str = "relay.example.org";
const NOW: i64 = 1_800_000_000;
const EXPORTER: [u8; 32] = [5; 32];

/// The answer of a server that issues a credential of `name` for this
/// exporter, signed by the key of `seed`, with that key.
fn issued(seed: [u8; 32], name: &str, exporter: &[u8; 32]) -> String {
    let key = wire::issuer_signing_key(&seed);
    let credential = Credential::issue(&key, name, name, NOW - 10, NOW + 300, [9; 32], Some(exporter)).unwrap();
    wire::encode_with_issuer(&credential, &key.verifying_key())
}

fn http(status: u16, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

#[test]
fn the_request_keeps_its_connection_and_carries_the_token_in_its_header_alone() {
    let text = request(NAME, "t0ken", [3; 32]).unwrap();
    assert!(text.starts_with("POST /v1/delegate HTTP/1.1\r\nHost: relay.example.org\r\n"), "{text}");
    assert!(text.contains("\r\nX-Relay-Token: t0ken\r\n") && text.contains("\r\nConnection: keep-alive\r\n"));
    let (_, body) = text.split_once("\r\n\r\n").unwrap();
    assert_eq!(wire::subject_key(body), Ok([3; 32]));
    assert!(text.contains(&format!("Content-Length: {}\r\n", body.len())), "{text}");
    assert!(matches!(request(NAME, "a\r\nX: y", [3; 32]), Err(DelegatedError::Http(_))));
}

/// The answer is read to the length of its head and no further, so that
/// the upgrade's answer after it stays on the connection.
#[test]
fn the_answer_is_whole_at_the_length_of_its_head() {
    let body = issued(SEED, NAME, &EXPORTER);
    let mut bytes = http(200, &body);
    for cut in [10, bytes.len() - 1] {
        assert!(answer(&bytes[..cut]).unwrap().is_none(), "{cut}");
    }
    bytes.extend_from_slice(b"HTTP/1.1 101 next");
    assert_eq!(answer(&bytes).unwrap(), Some((200, body)));
    assert!(matches!(answer(b"HTTP/1.1 200 OK\r\n\r\n"), Err(DelegatedError::Http(_))));
    let long = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", MOST_ANSWER + 1);
    assert!(matches!(answer(long.as_bytes()), Err(DelegatedError::Http(_))));
    assert!(matches!(answer(&vec![b'a'; MOST_ANSWER + 1]), Err(DelegatedError::Http(_))));
}

#[test]
fn a_credential_verifies_against_the_name_the_exporter_and_the_issuer_of_the_answer() {
    let body = issued(SEED, NAME, &EXPORTER);
    let (credential, issuer) = verified(200, &body, "t", NAME, &EXPORTER, NOW).expect("a credential");
    assert_eq!(issuer, wire::issuer_signing_key(&SEED).verifying_key());
    assert_eq!((credential.name.as_str(), credential.subject_key), (NAME, [9; 32]));
    let wrong = |result: Result<(Credential, VerifyingKey), DelegatedError>| match result {
        Err(DelegatedError::Verify(why)) => why,
        other => panic!("{other:?}"),
    };
    assert_eq!(wrong(verified(200, &body, "t", "other.example", &EXPORTER, NOW)), CredentialError::WrongIssuer);
    assert_eq!(wrong(verified(200, &body, "t", NAME, &[6; 32], NOW)), CredentialError::WrongBinding);
    assert_eq!(wrong(verified(200, &body, "t", NAME, &EXPORTER, NOW + 301)), CredentialError::Expired);
    assert!(matches!(verified(200, "{}", "t", NAME, &EXPORTER, NOW), Err(DelegatedError::Decode(_))));
}

/// A refusal says its status and its body, with the token taken out.
#[test]
fn a_refusal_never_quotes_the_token() {
    let refused = verified(403, "no: secret-token-1", "secret-token-1", NAME, &EXPORTER, NOW).unwrap_err();
    assert!(matches!(&refused, DelegatedError::Refused { status: 403, body } if body == "no: <redacted>"));
    assert_eq!(refused.to_string(), "the delegate request was refused with 403: no: <redacted>");
}

/// An upgrade carries a credential of the key that the client asked for
/// alone (podssh-ws `connect_with_cover`).
#[test]
fn a_credential_of_another_subject_key_is_refused() {
    let body = issued(SEED, NAME, &EXPORTER);
    let (credential, _) = verified(200, &body, "t", NAME, &EXPORTER, NOW).expect("a credential");
    assert!(for_subject(&credential, [9; 32]).is_ok());
    let refused = for_subject(&credential, [8; 32]).unwrap_err();
    assert_eq!(refused.to_string(), "the credential's subject key is not the one asked for");
}
