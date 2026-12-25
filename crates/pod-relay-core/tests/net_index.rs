//! `vectors/net-index.json` through `pod_relay_core::ssh::nets`: each put
//! gives its code, each proof its message and signature, each key its id.
//! `scripts/net-index-vectors.py` writes the file from `docs/relay-nets.md`
//! alone.
#![cfg(feature = "nets")]

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use pod_relay_core::ssh::nets::record::{Checked, Decided, Put, Record, decide};
use pod_relay_core::ssh::nets::{Key, OwnerId, lower_hex};
use pod_relay_core::ssh::proof;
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
    let body = match (&row["body_zeros"], &row["body"]) {
        (Value::Number(count), _) => Some(vec![0; count.as_u64().expect("a count") as usize]),
        (_, Value::String(body)) => Some(STANDARD.decode(body).expect("base64")),
        _ => None,
    };
    let put = Put { index: text(row, "index").into(), signature: text(row, "signature").into(), body };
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
