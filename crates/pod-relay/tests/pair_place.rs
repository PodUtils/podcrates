//! The place of a pair (T-4561): the wish that its maker sends, what a relay
//! says of the place, and the file that keeps it, read by this version and by
//! an older one.
#![cfg(feature = "pair")]

mod control_host;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use control_host::{NAME, context};
use pod_identity::Identity;
use pod_relay::pair::once::create_by;
use pod_relay::pair::{self, LocationHint, Pair, PairContext, Placement};
use pod_relay::relay::Relay;
use pod_ws::Trust;
use serde_json::{Value, json};

const TOKEN: &str = "testonlytoken00000000000000000000000000000000000000000000000000";

/// The answer of a relay that made a pair, with the fields of `more`.
fn answer(more: &Value) -> Value {
    let mut out = json!({
        "name": "p-place", "node_token": TOKEN, "connect_token": TOKEN, "stop_token": TOKEN, "expires": 4_000_000_000_000_i64,
    });
    out.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    out
}

/// Make a pair with the wish `near` and the key of `identity` at a relay that
/// answers by `relay`: the pair, and the body of each request.
async fn asked<F>(tag: &str, near: Option<&str>, relay: F) -> (Pair, Vec<Value>)
where
    F: Fn(&Value) -> (u16, Value) + Send + Sync + 'static,
{
    let seen = Arc::new(Mutex::new(Vec::new()));
    let bodies = seen.clone();
    let (port, root) = control_host::answering(&format!("place-{tag}"), move |body| {
        let body: Value = serde_json::from_str(body).expect("a JSON body");
        let (status, said) = relay(&body);
        bodies.lock().unwrap().push(body);
        (status, said.to_string())
    })
    .await;
    let (ctx, relay, trust) = (context(), Relay { host: NAME.into(), port }, Trust::File(root));
    let pc = PairContext { ctx: &ctx, relay: &relay, trust: &trust, timeout: Duration::from_secs(10) };
    let near: Option<LocationHint> = near.map(|text| text.parse().expect("a hint"));
    let key = Identity::from_seed(&[7; 32]);
    let (pair, _) = create_by(&pc, false, Some(&key), near.as_ref()).await.expect("a pair");
    let seen = seen.lock().unwrap().clone();
    (pair, seen)
}

#[tokio::test]
async fn a_wish_goes_to_the_relay_and_no_wish_sends_no_field() {
    let said = json!({ "location_hint": "weur", "edge_colo": "LAX" });
    let (pair, bodies) = asked("taken", Some("weur"), move |_| (200, answer(&said))).await;
    assert_eq!(bodies, [json!({ "location_hint": "weur" })]);
    assert_eq!((pair.location_hint().map(LocationHint::as_str), pair.edge_colo()), (Some("weur"), Some("LAX")));

    let (pair, bodies) = asked("none", None, |_| (200, answer(&json!({})))).await;
    assert_eq!(bodies, [json!({})]);
    assert_eq!(pair.placement, Placement::default(), "a relay that says neither");
}

/// A relay that asks for a key gets the wish beside the proof.
#[tokio::test]
async fn a_wish_goes_beside_the_proof_of_a_key() {
    let relay = |body: &Value| match body.get("key") {
        None => (401, json!({ "challenge": "c1.test" })),
        Some(_) => (200, answer(&json!({}))),
    };
    let (_, bodies) = asked("proof", Some("oc"), relay).await;
    assert_eq!(bodies.len(), 2, "{bodies:?}");
    assert!(bodies.iter().all(|body| body["location_hint"] == "oc"), "{bodies:?}");
    assert_eq!(bodies[1]["challenge"], "c1.test");
}

/// `podrelay` 0.98.0 takes no body but `{}`: the wish does not cost the pair.
#[tokio::test]
async fn a_relay_that_refuses_the_wish_makes_the_pair_without_it() {
    let relay = |body: &Value| match body.as_object().unwrap().is_empty() {
        true => (200, answer(&json!({}))),
        false => (400, json!("/v1/pair: the body is {} or nothing")),
    };
    let (pair, bodies) = asked("older", Some("apac"), relay).await;
    assert_eq!(bodies, [json!({ "location_hint": "apac" }), json!({})]);
    assert_eq!(pair.placement, Placement::default());
}

/// The fields that the store of v0.98.0 reads.
#[derive(serde::Deserialize)]
struct Older {
    relay: String,
    name: String,
    node_token: String,
    expires: i64,
}

#[test]
fn the_file_of_a_pair_keeps_its_place_and_an_older_version_reads_it() {
    let dir = std::env::temp_dir().join(format!("pod-relay-pair-place-{}", std::process::id()));
    pod_relay::cache::private_dir(&dir).unwrap();
    let dirs = [dir.clone()];
    let relay = Relay { host: "relay.example.org".into(), port: 443 };
    let made = |more: Value| pair::parse(&relay, answer(&more).to_string().as_bytes(), 0).expect("a pair");
    let placed = made(json!({ "location_hint": "enam", "edge_colo": "IAD" }));
    let path = pair::store_in_first(&dirs, "placed", &placed).unwrap();
    assert_eq!(pair::load_from(&dirs, "placed").unwrap().unwrap().placement, placed.placement);
    assert_eq!(placed.with_expiry(5).placement, placed.placement, "a renewal does not move it");
    let text = std::fs::read_to_string(&path).unwrap();
    let older: Older = serde_json::from_str(&text).expect("an older version reads the file");
    assert_eq!((older.relay.as_str(), older.name.as_str()), ("relay.example.org", "p-place"));
    assert_eq!((older.node_token.as_str(), older.expires), (TOKEN, placed.expires_ms));

    // A pair with no place writes the file of an older version, which this
    // one reads. A strange value of a later version costs no pair.
    let path = pair::store_in_first(&dirs, "plain", &made(json!({}))).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!text.contains("location_hint") && !text.contains("edge_colo"), "{text}");
    assert_eq!(pair::load_from(&dirs, "plain").unwrap().unwrap().placement, Placement::default());
    let mut strange: Value = serde_json::from_str(&text).unwrap();
    strange["location_hint"] = json!({ "region": 7 });
    std::fs::write(&path, strange.to_string()).unwrap();
    let kept = pair::load_from(&dirs, "plain").unwrap().unwrap();
    assert_eq!((kept.name.as_str(), &kept.placement), ("p-place", &Placement::default()));
    std::fs::remove_dir_all(&dir).unwrap();
}
