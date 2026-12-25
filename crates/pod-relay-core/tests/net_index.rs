//! `vectors/net-index.json` through `pod_relay_core::ssh::nets`: each put
//! gives its code, each proof its message and signature, each key its id.
//! `scripts/net-index-vectors.py` writes the file from `docs/relay-nets.md`
//! alone.
#![cfg(feature = "nets")]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use ed25519_dalek::{Signer, SigningKey};
use pod_relay_core::ssh::nets::record::{Checked, Decided, Put, Record, decide};
use pod_relay_core::ssh::nets::{Key, OwnerId, have, lower_hex};
use pod_relay_core::ssh::once::Once;
use pod_relay_core::ssh::proof::{self, Asked, Names, Read};
use serde_json::Value;

fn document() -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors/net-index.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("net-index.json is JSON");
    assert_eq!((&doc["part"], &doc["version"]), (&"net-index".into(), &1.into()));
    doc
}

fn rows<'a>(doc: &'a Value, part: &str) -> &'a [Value] {
    doc[part].as_array().filter(|rows| !rows.is_empty()).unwrap_or_else(|| panic!("no {part}"))
}

fn text<'a>(row: &'a Value, key: &str) -> &'a str {
    row[key].as_str().unwrap_or_else(|| panic!("{}: no text {key}", row["name"]))
}

fn key(row: &Value, name: &str) -> Key {
    lower_hex(text(row, name)).unwrap_or_else(|| panic!("{}: {name} is no key", row["name"]))
}

/// The record of a row: what `decide` reads of one.
fn held(row: &Value, put: &Put, owner: &OwnerId) -> Option<Record> {
    let held = row["held"].as_object()?;
    let number = |name: &str| held[name].as_u64().expect("a number");
    let mut record = Record {
        serial: number("serial"),
        issued: number("issued"),
        digest: lower_hex(held["digest"].as_str().expect("a digest")).expect("a digest"),
        deleted: held["deleted"] == true,
        taken_ms: 1,
        used_ms: 1,
        list: None,
    };
    if held["list"] == true {
        // Any list: the decision reads only that there is one.
        let issued_ms = record.issued * 1000;
        let checked = Checked::of(put.clone(), owner).ok()?;
        if let Ok(Decided::Taken(taken)) = decide(None, checked, issued_ms) {
            record.list = taken.list;
        }
    }
    Some(record)
}

fn verdict(row: &Value) -> &'static str {
    let body = match row["body_zeros"].as_u64() {
        Some(count) => STANDARD.encode(vec![0; count as usize]).into(),
        None => row["body"].clone(),
    };
    // As the request carries it, with its base64.
    let sent = serde_json::json!({ "index": row["index"], "signature": row["signature"], "body": body }).to_string();
    let put = match Put::read(sent.as_bytes()) {
        Ok(put) => put,
        Err(refused) => return refused.code.row().1,
    };
    let owner = OwnerId(key(row, "owner"));
    let now_ms = row["now_s"].as_u64().expect("now_s") * 1000;
    let held = held(row, &put, &owner);
    match Checked::of(put, &owner).and_then(|checked| decide(held.as_ref(), checked, now_ms)) {
        Ok(Decided::Same) => "same",
        Ok(Decided::Taken(_)) => "taken",
        Err(refused) => refused.code.row().1,
    }
}

#[test]
fn each_put_gives_its_code() {
    let doc = document();
    let wrong: Vec<String> = rows(&doc, "puts")
        .iter()
        .filter(|row| verdict(row) != text(row, "want"))
        .map(|row| format!("{}: {}, not {}", row["name"], verdict(row), row["want"]))
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn each_proof_signs_its_message() {
    let doc = document();
    for row in rows(&doc, "proofs") {
        let message = proof::message(text(row, "host"), text(row, "path"), text(row, "challenge"));
        let hex: String = message.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, text(row, "message"), "{}", row["name"]);
        let signature: [u8; 64] = STANDARD.decode(text(row, "signature")).unwrap().try_into().unwrap();
        assert!(proof::verifies(&key(row, "key"), &message, &signature), "{}", row["name"]);
    }
}

/// The proof of each row at the relay of its names, whose challenge it signs:
/// one that a relay in the middle asked for is refused.
#[test]
fn a_proof_is_taken_at_the_relay_that_it_names_alone() {
    let doc = document();
    let once = Once::new([7; 32]);
    for row in rows(&doc, "proofs") {
        let names: Vec<String> = serde_json::from_value(row["names"].clone()).expect("names");
        let (challenge, _) = once.challenge(1_000, 60_000, [1; 16]);
        let member = SigningKey::from_bytes(&key(row, "seed"));
        let path = text(row, "path");
        let signature = member.sign(&proof::message(text(row, "host"), path, &challenge)).to_bytes();
        let body = serde_json::json!({
            "key": row["key"], "challenge": challenge, "signature": STANDARD.encode(signature),
        });
        let body = body.to_string().into_bytes();
        let (host, sni) = (text(row, "request_host"), row["sni"].as_str());
        let asked = Asked { host, sni, names: Names::Own(&names), path, body: &body };
        let taken = matches!(proof::read(&once, &asked, 2_000, lower_hex), Read::Signed(_));
        assert_eq!(if taken { "ok" } else { "bad_proof" }, text(row, "want"), "{}", row["name"]);
    }
}

#[test]
fn each_ask_has_its_form() {
    let doc = document();
    for row in rows(&doc, "asks") {
        let body = text(row, "body");
        let proof = serde_json::from_str::<Value>(body).is_ok_and(|body| body.get("key").is_some());
        let got = match have(body.as_bytes()) {
            Ok(have) => (if proof { "proof" } else { "bare" }, have),
            Err(refused) => (refused.code.row().1, 0),
        };
        assert_eq!(got, (text(row, "want"), row["have"].as_u64().expect("a serial")), "{}", row["name"]);
    }
}

#[test]
fn each_owner_has_its_id() {
    let doc = document();
    for row in rows(&doc, "owner_ids") {
        let blob = STANDARD.decode(text(row, "key")).unwrap();
        let key: Key = blob[blob.len() - 32..].try_into().unwrap();
        assert_eq!(proof::ssh_blob(&key), blob, "{}", row["name"]);
        assert_eq!(OwnerId::of(&key).hex(), text(row, "id"), "{}", row["name"]);
    }
}
