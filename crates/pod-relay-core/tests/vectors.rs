//! `vectors/tokens.json` through `pod_relay_core::token`: each `mac`, `mint`,
//! `verify`, `issue` and `request` vector gives its result here. The same file is the vectors
//! of `docs/wire.md`, section 3, which `scripts/check-wire-vectors.py` checks
//! with Python's `hmac`.

use pod_relay_core::token::{self, Scope, Secret, plain};
use serde_json::Value;

fn vectors() -> Vec<Value> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("vectors/tokens.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let doc: Value = serde_json::from_str(&text).expect("tokens.json is JSON");
    assert_eq!(doc["part"], "tokens");
    doc["vectors"].as_array().expect("a list of vectors").clone()
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_else(|| panic!("{}: no text {key}", v["name"]))
}

fn number(v: &Value, key: &str) -> u64 {
    v[key].as_u64().unwrap_or_else(|| panic!("{}: no number {key}", v["name"]))
}

fn scope(v: &Value) -> Scope {
    Scope::parse(text(v, "scope")).unwrap_or_else(|| panic!("{}: a scope out of the set", v["name"]))
}

fn secret(text: &str) -> Secret {
    Secret::new(text.as_bytes()).expect("a secret of 32 bytes or more")
}

/// The result of one vector, or the reason that it disagrees.
fn check(v: &Value) -> Result<(), String> {
    match text(v, "kind") {
        "mac" => {
            let got = token::mac(&secret(text(v, "secret")), number(v, "exp"), scope(v));
            if got == text(v, "mac") { Ok(()) } else { Err("another mac".into()) }
        }
        "mint" => {
            let minted = Secret::new(text(v, "secret").as_bytes())
                .and_then(|s| token::mint(&s, scope(v), number(v, "now_ms"), number(v, "life_ms")));
            match (minted, v.get("error").and_then(Value::as_str)) {
                (Err(e), Some(kind)) if e.kind() == kind => Ok(()),
                (Ok(t), None) => {
                    let want = format!("ephm1.{}.{}.{}", number(v, "exp"), text(v, "scope"), text(v, "mac"));
                    if t == want { Ok(()) } else { Err("another token".into()) }
                }
                (got, want) => Err(format!("got {:?}, want the error {want:?}", got.map(|_| "a token"))),
            }
        }
        "verify" => {
            let secrets: Vec<Secret> =
                v["secrets"].as_array().expect("secrets").iter().map(|s| secret(s.as_str().expect("text"))).collect();
            let parts: Vec<&str> =
                v["parts"].as_array().expect("parts").iter().map(|p| p.as_str().expect("text")).collect();
            let got = token::verify(&secrets, scope(v), &parts.join("."), number(v, "now_ms"));
            match (got, v["valid"].as_bool().expect("valid")) {
                (Ok(t), true) if t.secret as u64 == number(v, "secret") => Ok(()),
                (Err(r), false) if r.kind() == text(v, "refusal") => Ok(()),
                (got, _) => Err(format!("got {got:?}")),
            }
        }
        "issue" => {
            let got =
                plain::issue(text(v, "secret").as_bytes(), text(v, "scope"), number(v, "now_ms"), number(v, "ttl_ms"));
            let want = (v["refused"] != true).then(|| {
                let exp = number(v, "exp");
                (format!("ephm1.{exp}.{}.{}", text(v, "scope"), text(v, "mac")), exp)
            });
            if got == want { Ok(()) } else { Err(format!("got {:?}", got.map(|(_, exp)| exp))) }
        }
        "request" => {
            let got = plain::from_request(v["authorization"].as_str(), v["query"].as_str());
            if got == v["token"].as_str() { Ok(()) } else { Err(format!("got {got:?}")) }
        }
        kind => Err(format!("no reader of the kind {kind}")),
    }
}

#[test]
fn each_vector_of_tokens_json_gives_its_result() {
    let all = vectors();
    let faults: Vec<String> =
        all.iter().filter_map(|v| check(v).err().map(|e| format!("{}: {e}", text(v, "name")))).collect();
    assert!(faults.is_empty(), "{faults:#?}");
    for kind in ["mac", "mint", "verify", "issue", "request"] {
        assert!(all.iter().any(|v| v["kind"] == kind), "no vector of the kind {kind}");
    }
}

/// A changed MAC in a vector fails the reader, so the reader is no pass of
/// each file.
#[test]
fn a_changed_mac_fails_the_reader() {
    let mut first = vectors().into_iter().find(|v| v["kind"] == "mac").expect("a mac vector");
    let changed = text(&first, "mac").replace('1', "2");
    first["mac"] = Value::from(changed);
    assert!(check(&first).is_err());
}
