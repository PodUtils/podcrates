//! `tokens.json` of `pod-relay-core`: the `ephm1` token of each deployment
//! and middleware (`docs/wire.md`, section 3). Each vector runs through
//! `pod_relay_core::token`, as a relay of this workspace takes a token. A
//! file holds a token's parts alone, so that no whole token stands in the
//! repository for a scan of secrets to read as live.

use pod_relay_core::token::{self, Scope, Secret, plain};
use serde_json::Value;

use crate::common::{name, number, of_kind, strings, text};

fn scope(v: &Value) -> Scope {
    Scope::parse(text(v, "scope")).unwrap_or_else(|| panic!("{}: no scope of the set", name(v)))
}

fn secret(v: &Value) -> Result<Secret, token::Error> {
    Secret::new(text(v, "secret").as_bytes())
}

#[test]
fn each_mac_vector_is_the_mac_of_pod_relay_core() {
    for v in of_kind("tokens", "mac") {
        let got = token::mac(&secret(&v).expect("a secret"), number(&v, "exp"), scope(&v));
        assert_eq!(got, text(&v, "mac"), "{}", name(&v));
    }
}

#[test]
fn each_mint_vector_gives_its_token_or_its_error() {
    for v in of_kind("tokens", "mint") {
        let got = secret(&v).and_then(|s| token::mint(&s, scope(&v), number(&v, "now_ms"), number(&v, "life_ms")));
        match v.get("error").and_then(Value::as_str) {
            Some(kind) => assert_eq!(got.err().map(token::Error::kind), Some(kind), "{}", name(&v)),
            None => {
                let parts = [number(&v, "exp").to_string(), text(&v, "scope").to_string(), text(&v, "mac").to_string()];
                assert_eq!(got.ok(), Some(format!("ephm1.{}", parts.join("."))), "{}", name(&v));
            }
        }
    }
}

#[test]
fn each_verify_vector_is_taken_or_refused_by_its_kind() {
    for v in of_kind("tokens", "verify") {
        let secrets: Vec<Secret> =
            strings(&v, "secrets").iter().map(|s| Secret::new(s.as_bytes()).expect("a secret")).collect();
        let got = token::verify(&secrets, scope(&v), &strings(&v, "parts").join("."), number(&v, "now_ms"));
        let want = if v["valid"] == true { Ok(number(&v, "secret")) } else { Err(text(&v, "refusal")) };
        assert_eq!(got.map(|t| t.secret as u64).map_err(token::Refusal::kind), want, "{}", name(&v));
    }
}

#[test]
fn each_issue_vector_gives_its_token_or_none() {
    for v in of_kind("tokens", "issue") {
        let got =
            plain::issue(text(&v, "secret").as_bytes(), text(&v, "scope"), number(&v, "now_ms"), number(&v, "ttl_ms"));
        let want = (v["refused"] != true).then(|| {
            let exp = number(&v, "exp");
            (format!("ephm1.{exp}.{}.{}", text(&v, "scope"), text(&v, "mac")), exp)
        });
        assert_eq!(got, want, "{}", name(&v));
    }
}

#[test]
fn each_request_vector_gives_its_token() {
    for v in of_kind("tokens", "request") {
        let got = plain::from_request(v["authorization"].as_str(), v["query"].as_str());
        assert_eq!(got, v["token"].as_str(), "{}", name(&v));
    }
}
