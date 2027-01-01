//! What the maker of a labelled pair does with the answer of a relay that has
//! no labels, that refuses the owner, or that asks for a key (T-4671).
#![cfg(feature = "pair")]

mod control_host;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use control_host::{NAME, context};
use pod_core::{Class, Failure};
use pod_identity::Identity;
use pod_relay::pair::label::{self, Asking, OwnerToken};
use pod_relay::pair::{Pair, PairContext, PairError};
use pod_relay::relay::Relay;
use pod_ws::Trust;
use serde_json::{Value, json};

const TOKEN: &str = "testonlytoken00000000000000000000000000000000000000000000000000";

/// The answer of a relay that made a pair which ends at `expires`, with the
/// fields of `more`.
fn answer(expires: i64, more: &Value) -> (u16, Value) {
    let mut out = json!({
        "name": "p-label", "node_token": TOKEN, "connect_token": TOKEN, "stop_token": TOKEN, "expires": expires,
    });
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    (200, out)
}

fn now_ms() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap();
    i64::try_from(since.as_millis()).unwrap()
}

/// Make a pair with the label `lease-1` that lives `life` at a relay that
/// answers by `relay`: the pair, and the body of each request.
async fn asked<F>(tag: &str, life: Duration, relay: F) -> (Result<Pair, PairError>, Vec<Value>)
where
    F: Fn(&Value) -> (u16, Value) + Send + Sync + 'static,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let bodies = seen.clone();
    let (port, root) = control_host::answering(&format!("label-{tag}"), move |body| {
        let body: Value = serde_json::from_str(body).expect("a JSON body");
        let (status, said) = relay(&body);
        bodies.lock().unwrap().push(body);
        (status, said.to_string())
    })
    .await;
    let (ctx, relay, trust) = (context(), Relay { host: NAME.into(), port }, Trust::File(root));
    let pc = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: Duration::from_secs(10) };
    let dir = std::env::temp_dir().join(format!("pod-relay-label-{tag}-{}", std::process::id()));
    pod_relay::cache::private_dir(&dir).unwrap();
    let file = dir.join("owner");
    let kept =
        json!({ "relay": format!("{NAME}:{port}"), "owner_token": TOKEN, "owner": "0".repeat(32), "expires": 1 });
    pod_core::files::replace_private(&file, kept.to_string().as_bytes(), 0o600, false).unwrap();
    let owner = OwnerToken::read_file(&file).expect("the token of its file");
    std::fs::remove_dir_all(&dir).unwrap();
    let key = Identity::from_seed(&[7; 32]);
    let asking =
        Asking { label: Some((&owner, "lease-1")), life: Some(life), identity: Some(&key), ..Asking::default() };
    let made = label::create(&pc, &asking).await;
    let seen = seen.lock().unwrap().clone();
    (made, seen)
}

/// A relay of before makes a pair with no label that lives 72 h: the maker stops
/// it, and says so. A relay that takes one of the two wishes alone is no better.
#[tokio::test]
async fn a_pair_that_is_not_the_one_asked_for_is_stopped() {
    let wish = json!({ "label": "lease-1", "ttl_s": 3600 });
    for (tag, more) in [
        ("older", json!({})),
        ("no-end", json!({ "label": "lease-1" })),
        ("no-label", json!({ "fixed": true })),
        ("other", json!({ "label": "lease-2", "fixed": true })),
    ] {
        let relay = move |body: &Value| match body.get("label") {
            Some(_) => answer(now_ms() + 259_200_000, &more),
            None => (200, json!({ "stopped": false, "sessions": 0 })),
        };
        let (made, bodies) = asked(tag, Duration::from_secs(3600), relay).await;
        assert!(matches!(made, Err(PairError::NoLabels)), "{tag}: {made:?}");
        assert_eq!(bodies, [wish.clone(), json!({})], "{tag}: the pair is stopped");
    }
}

/// A short life is what the maker asked for, and no fault of the relay. The two
/// wishes go beside the proof of a key.
#[tokio::test]
async fn a_short_life_is_taken_and_the_wishes_go_beside_a_proof() {
    let relay = |body: &Value| match body.get("key") {
        None => (401, json!({ "challenge": "c1.test" })),
        Some(_) => answer(now_ms() + 90_000, &json!({ "label": body["label"], "fixed": true })),
    };
    let (made, bodies) = asked("proof", Duration::from_secs(90), relay).await;
    assert_eq!(made.expect("a pair").name, "p-label");
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies.iter().all(|body| body["label"] == "lease-1" && body["ttl_s"] == 90), "{bodies:?}");
}

/// Each refusal has the class that a program acts on, and no word of a token.
#[tokio::test]
async fn a_refusal_has_its_class() {
    for (tag, status, words, class) in [
        ("expired", 403, "reverse: owner token expired", Class::Refused),
        ("ended", 403, "reverse: owner token ended by its owner", Class::Refused),
        ("wrong", 403, "reverse: forbidden", Class::Refused),
        ("full", 429, "/v1/pair: the label holds 64 pairs, its most", Class::TempFail),
    ] {
        let (made, bodies) = asked(tag, Duration::from_secs(3600), move |_| (status, json!(words))).await;
        let failed = made.expect_err("no pair");
        assert_eq!(matches!(failed, PairError::OwnerRefused { .. }), words.contains("owner token"), "{failed:?}");
        let said = failed.to_string();
        assert!(said.contains(words) && !said.contains(TOKEN), "{said}");
        assert_eq!((Failure::from(failed).class, bodies.len()), (class, 1), "{tag}");
    }
}
