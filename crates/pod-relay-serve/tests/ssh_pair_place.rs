//! A wish for the place of a pair (`location_hint`, T-4561) at `podrelay`,
//! which is one place: the pair is made as without it, by anyone, by a key of
//! a list and in a net, whatever the value; no answer names a place.

mod nets_harness;

use nets_harness::reverse_harness::Role;
use nets_harness::*;
use pod_relay_core::ssh::nets::Ask;
use pod_relay_serve::ssh::Mint;
use serde_json::{Value, json};

/// The nine names of Cloudflare, and what a client can send by mistake.
fn wishes() -> Vec<Value> {
    let names = ["wnam", "enam", "sam", "weur", "eeur", "apac", "oc", "afr", "me", "mars", "WEUR", "", "a\"b\r\nc"];
    let mut wishes: Vec<Value> = names.into_iter().map(Value::from).collect();
    wishes.extend([json!(7), json!(null), json!(true), json!(["weur"]), json!({ "colo": "AMS" })]);
    wishes
}

/// The names of the fields of `answer`, in their order.
fn fields(answer: &Value) -> Vec<&str> {
    let mut names: Vec<&str> = answer.as_object().expect("an object").keys().map(String::as_str).collect();
    names.sort_unstable();
    names
}

const PLAIN: [&str; 5] = ["connect_token", "expires", "name", "node_token", "stop_token"];

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wish_for_a_place_changes_nothing_in_a_pair_of_anyone() {
    let role = Role::start().await;
    let (status, plain) = post(&role, "/v1/pair", &json!({})).await;
    assert_eq!((status, fields(&plain)), (200, PLAIN.to_vec()));
    for wish in wishes() {
        let body = json!({ "location_hint": wish, "edge_colo": "AMS", "another": 1 });
        let (status, made) = post(&role, "/v1/pair", &body).await;
        assert_eq!((status, fields(&made)), (200, PLAIN.to_vec()), "{wish}: {made}");
        assert_ne!(made["name"], plain["name"], "{wish}");
    }
    for body in ["[]", "7", "{"] {
        let (status, why) = role.http_body("POST", "/v1/pair", None, body).await;
        assert_eq!((status, why.trim_end()), (400, "/v1/pair: the body is a JSON object or nothing"), "{body}");
    }
    let large = json!({ "location_hint": "a".repeat(10_240) });
    assert_eq!(post(&role, "/v1/pair", &large).await.0, 413);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_wish_for_a_place_changes_nothing_for_a_key_of_a_list_and_in_a_net() {
    let dir = Dir::new("place");
    let keys = dir.0.join("keys");
    std::fs::write(&keys, format!("{}\n", machine(LAB).public().fingerprint())).unwrap();
    let role = Role::shaped(|ssh| {
        keep_in(ssh, &dir.0).expect("the state");
        ssh.mint = Mint::Keys(keys.clone().into());
    })
    .await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAB])).await;
    for wish in wishes() {
        let extra = json!({ "location_hint": wish });
        // The first request has the wish too, and no proof.
        let (status, asked) = post(&role, "/v1/pair", &extra).await;
        assert_eq!(status, 401, "{wish}: {asked}");
        let proven = proof(LAB, "/v1/pair", asked["challenge"].as_str().expect("a challenge"), &extra);
        let (status, made) = post(&role, "/v1/pair", &proven).await;
        assert_eq!((status, fields(&made)), (200, PLAIN.to_vec()), "{wish}: {made}");
        let (status, made) = ask(&role, OWNER, Ask::Pair, LAB, extra).await;
        let of_a_net = ["expires", "name", "next", "node_token", "stop_token"];
        assert_eq!((status, fields(&made)), (200, of_a_net.to_vec()), "{wish}: {made}");
    }
}
