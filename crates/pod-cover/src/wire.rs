//! The wire forms of the delegated credential of a cover name (podssh
//! T-765, T-766; podssh-ws `delegated.rs`): the JSON of a credential, its
//! header form on an upgrade, the answer of `POST /v1/delegate` with the
//! issuer's public key, the subject key of its request, and the operator's
//! issuer key from its secret file. Both ends export the same TLS exporter
//! ([`EXPORTER_LABEL`], [`EXPORTER_CONTEXT`]), which a credential binds.
//!
//! The issuer key is Ed25519 and operator-held: the relay pins its public
//! half, and an attacker who holds only the certificate cannot mint a
//! credential that the relay accepts.

use ed25519_dalek::{SigningKey, VerifyingKey};
use serde_json::{Value, json};

use crate::Credential;

/// The header that carries an encoded credential on the live upgrade.
pub const CREDENTIAL_HEADER: &str = "X-Cover-Credential";
/// The label of the TLS exporter that both ends export.
pub const EXPORTER_LABEL: &[u8] = b"EXPORTER-podssh-cover";
/// The context of the TLS exporter that both ends export.
pub const EXPORTER_CONTEXT: &[u8] = b"delegated credential";
/// The field of the encoded credential that names the issuer's public key.
const ISSUER_KEY: &str = "issuer_key";

/// The Ed25519 signing key of the operator, from its 32-byte seed. The seed
/// is the operator's secret; no certificate and no public value derives it.
pub fn issuer_signing_key(seed: &[u8; 32]) -> SigningKey {
    SigningKey::from_bytes(seed)
}

/// The operator's signing key from a secret file's contents: 64 hexadecimal
/// digits of the 32-byte seed, with the whitespace that a file ends with.
pub fn parse_issuer_seed(text: &str) -> Result<SigningKey, String> {
    let raw = hex::decode(text.trim()).map_err(|_| "the issuer secret is no hexadecimal")?;
    let seed: [u8; 32] =
        raw.try_into().map_err(|raw: Vec<u8>| format!("the issuer secret is {} bytes, not 32", raw.len()))?;
    Ok(issuer_signing_key(&seed))
}

/// The public key that the relay pins, from its hexadecimal form.
pub fn parse_verifying_key(text: &str) -> Result<VerifyingKey, String> {
    let raw = hex::decode(text.trim()).map_err(|_| "the issuer public key is no hexadecimal")?;
    let bytes: [u8; 32] =
        raw.try_into().map_err(|raw: Vec<u8>| format!("the issuer public key is {} bytes, not 32", raw.len()))?;
    VerifyingKey::from_bytes(&bytes).map_err(|_| "the issuer public key is not an Ed25519 key".into())
}

/// `credential` as one JSON object, its keys in hexadecimal.
pub fn encode(credential: &Credential) -> String {
    json!({
        "issuer": credential.issuer,
        "name": credential.name,
        "not_before": credential.not_before,
        "not_after": credential.not_after,
        "subject_key": hex::encode(credential.subject_key),
        "exporter": credential.exporter.map(hex::encode),
        "signature": hex::encode(credential.signature),
    })
    .to_string()
}

/// [`encode`] as one header value: the JSON in hexadecimal, so that no
/// control character of it reaches a header line.
pub fn encode_wire(credential: &Credential) -> String {
    hex::encode(encode(credential))
}

/// [`decode`] from one header value written by [`encode_wire`].
pub fn decode_wire(text: &str) -> Result<Credential, String> {
    let raw = hex::decode(text.trim()).map_err(|_| "the credential header is no hexadecimal")?;
    let json = String::from_utf8(raw).map_err(|_| "the credential header is no UTF-8")?;
    decode(&json)
}

/// [`encode`] with the issuer's public key, so that a client can verify the
/// signature against the key that the authenticated connection delivered.
pub fn encode_with_issuer(credential: &Credential, issuer: &VerifyingKey) -> String {
    let mut value: Value = serde_json::from_str(&encode(credential)).unwrap_or_default();
    value[ISSUER_KEY] = json!(hex::encode(issuer.as_bytes()));
    value.to_string()
}

/// [`decode`], and the issuer public key that the encoded credential names.
/// A missing or malformed key is a refusal that names the field.
pub fn decode_with_issuer(text: &str) -> Result<(Credential, VerifyingKey), String> {
    let credential = decode(text)?;
    let value: Value = serde_json::from_str(text).map_err(|e| format!("the credential: {e}"))?;
    let hexed =
        value.get(ISSUER_KEY).and_then(Value::as_str).ok_or_else(|| format!("the credential has no {ISSUER_KEY}"))?;
    let raw = hex::decode(hexed).map_err(|_| format!("the credential's {ISSUER_KEY} is no hexadecimal"))?;
    let bytes: [u8; 32] = raw
        .try_into()
        .map_err(|raw: Vec<u8>| format!("the credential's {ISSUER_KEY} is {} bytes, not 32", raw.len()))?;
    let key = VerifyingKey::from_bytes(&bytes).map_err(|_| format!("the credential's {ISSUER_KEY} is not a key"))?;
    Ok((credential, key))
}

/// The credential of one JSON object written by [`encode`]. A missing field,
/// a key that is no hexadecimal of the right length, and a field of the wrong
/// type are each a refusal that names the field.
pub fn decode(text: &str) -> Result<Credential, String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("the credential: {e}"))?;
    let string = |key: &str| {
        value.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| format!("the credential has no {key}"))
    };
    let number =
        |key: &str| value.get(key).and_then(Value::as_i64).ok_or_else(|| format!("the credential has no {key}"));
    let bytes = |key: &str, len: usize| {
        let raw = hex::decode(string(key)?).map_err(|_| format!("the credential's {key} is no hexadecimal"))?;
        match raw.len() == len {
            true => Ok(raw),
            false => Err(format!("the credential's {key} is {} bytes, not {len}", raw.len())),
        }
    };
    let array = |raw: Vec<u8>| -> [u8; 32] { raw.try_into().unwrap_or([0; 32]) };
    let subject_key = array(bytes("subject_key", 32)?);
    let signature: [u8; 64] = bytes("signature", 64)?.try_into().unwrap_or([0; 64]);
    let exporter = match value.get("exporter") {
        None | Some(Value::Null) => None,
        Some(_) => Some(array(bytes("exporter", 32)?)),
    };
    Ok(Credential {
        issuer: string("issuer")?,
        name: string("name")?,
        not_before: number("not_before")?,
        not_after: number("not_after")?,
        subject_key,
        exporter,
        signature,
    })
}

/// The subject key of a request's one JSON object, `{"subject_key": HEX}`.
/// A missing field, a key that is no hexadecimal of 32 bytes, and a body that
/// is no JSON are each a refusal that says why.
pub fn subject_key(text: &str) -> Result<[u8; 32], String> {
    let value: Value = serde_json::from_str(text).map_err(|e| format!("the request: {e}"))?;
    let hexed = value.get("subject_key").and_then(Value::as_str).ok_or("the request has no subject_key")?;
    let raw = hex::decode(hexed).map_err(|_| "the subject_key is no hexadecimal")?;
    raw.try_into().map_err(|raw: Vec<u8>| format!("the subject_key is {} bytes, not 32", raw.len()))
}

/// The body of a request of a credential for `subject_key`.
pub fn subject_body(subject_key: [u8; 32]) -> String {
    json!({ "subject_key": hex::encode(subject_key) }).to_string()
}

#[cfg(test)]
#[path = "wire_tests.rs"]
mod tests;
