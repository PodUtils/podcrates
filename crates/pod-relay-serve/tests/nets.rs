//! The nets of a public relay (`docs/relay-nets.md`), request by request: who
//! puts and reads a list, whom a leg reaches, and what a new list ends in the
//! middle of a session.

mod nets_harness;

use std::sync::Arc;

use nets_harness::reverse_harness::{LIMIT, Role, closed, next_text, ssh_harness};
use nets_harness::*;
use pod_relay_core::ssh::nets::{Ask, path, sshsig};
use pod_relay_serve::ssh::{Mint, Ssh, now_ms};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_owner_puts_a_list_and_its_members_alone_read_it() {
    let dir = Dir::new("put-get");
    let role = relay(&dir).await;
    let list = list(OWNER, 7, &[LAPTOP, LAB]);
    let before = now_ms();
    let (status, first) = put(&role, OWNER, &list).await;
    assert_eq!((status, &first["serial"], &first["changed"]), (200, &json!(7), &json!(true)), "{first}");
    assert!(first["taken"].as_u64().is_some_and(|taken| taken >= before && taken <= now_ms()), "{first}");
    let (status, again) = put(&role, OWNER, &list).await;
    assert_eq!((status, &again["changed"], &again["taken"]), (200, &json!(false), &first["taken"]));

    for reader in [LAPTOP, LAB, OWNER] {
        let (status, got) = ask(&role, OWNER, Ask::Get, reader, json!({})).await;
        assert_eq!((status, &got["index"], &got["taken"]), (200, &json!(list.index), &first["taken"]), "{got}");
        assert_eq!((&got["signature"], &got["body"]), (&json!(list.signature), &list.json()["body"]));
    }
    // A stranger, and an owner with no list here: one answer.
    let stranger = ask(&role, OWNER, Ask::Get, PHONE, json!({})).await;
    assert_eq!(code(&stranger), (403, "not_listed"));
    assert_eq!(ask(&role, OTHER, Ask::Get, PHONE, json!({})).await, stranger);
    assert!(!role.said(&owner_id(OWNER).hex()), "no line names an owner: {:?}", role.events.lock().unwrap());
}

/// A member that asks again signs the challenge of the last answer: one
/// round trip, and a small answer when nothing is new.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_asks_again_in_one_round_trip() {
    let dir = Dir::new("again");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 7, &[LAPTOP])).await;
    let (_, first) = ask(&role, OWNER, Ask::Get, LAPTOP, json!({})).await;
    let mut next = first["next"]["challenge"].as_str().expect("the next challenge").to_string();
    let get = path(&owner_id(OWNER), &Ask::Get);
    for _ in 0..3 {
        let (status, got) = post(&role, &get, &proof(LAPTOP, &get, &next, &json!({ "have": 7 }))).await;
        assert_eq!((status, &got["changed"], &got["serial"]), (200, &json!(false), &json!(7)), "{got}");
        assert!(got["taken"].is_u64() && got["now"].is_u64() && got["index"].is_null(), "{got}");
        assert!(got.to_string().len() < 400, "{got}");
        next = got["next"]["challenge"].as_str().unwrap().to_string();
    }
    // A challenge that this relay does not know asks again, and refuses not.
    let (status, asked) = post(&role, &get, &proof(LAPTOP, &get, "c1.9.x.y", &json!({}))).await;
    assert!(status == 401 && asked["challenge"].is_string(), "{asked}");
    // A proof for another path does not verify here.
    let elsewhere = proof(LAPTOP, &path(&owner_id(OTHER), &Ask::Get), &next, &json!({}));
    assert_eq!(code(&post(&role, &get, &elsewhere).await), (403, "bad_proof"));
    // One challenge makes one pair.
    let pair = path(&owner_id(OWNER), &Ask::Pair);
    let once = proof(LAPTOP, &pair, &next, &json!({}));
    assert_eq!(post(&role, &pair, &once).await.0, 200);
    assert_eq!(post(&role, &pair, &once).await.0, 401, "the same proof again");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn each_put_that_is_refused_says_its_code() {
    let dir = Dir::new("refused");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 7, &[LAPTOP])).await;
    let old = put(&role, OWNER, &list(OWNER, 6, &[LAPTOP, LAB])).await;
    assert_eq!((code(&old), &old.1["serial"], &old.1["retry"]), ((409, "old_serial"), &json!(7), &json!(false)));
    let other = put(&role, OWNER, &list(OWNER, 7, &[LAB])).await;
    assert_eq!(code(&other), (409, "serial_conflict"));
    // The owner's signature of its document is none of its index.
    let index = pod_relay_core::ssh::nets::index::Index::parse(&list(OWNER, 8, &[]).index).unwrap();
    let document = signed(OWNER, &index, Some(b"the document of podssh".to_vec()), "podssh-net");
    assert_eq!(code(&put(&role, OWNER, &document).await), (422, "bad_signature"));
    let mut changed = list(OWNER, 8, &[]);
    changed.body = Some(b"another document".to_vec());
    assert_eq!(code(&put(&role, OWNER, &changed).await), (422, "bad_body"));
    assert_eq!(code(&put(&role, OTHER, &list(OWNER, 8, &[])).await), (400, "bad_request"), "the OWNER of the path");
    assert_eq!(code(&put(&role, OWNER, &list_with(OWNER, 8, &[], &[0; 65_536])).await), (413, "too_large"));
    let long = format!("{{\"index\":\"{}\"}}", "a".repeat(100_000));
    let answer = role.http_body("POST", &path(&owner_id(OWNER), &Ask::Put), None, &long).await;
    assert!(answer.0 == 413 && answer.1.contains("\"too_large\""), "{answer:?}");
    assert_eq!(role.http("GET", &path(&owner_id(OWNER), &Ask::Get), None).await.0, 405);
    assert_eq!(code(&post(&role, "/v1/net/me/get", &json!({})).await), (400, "bad_request"));
    // A request of a wrong form is none with no proof.
    let get = path(&owner_id(OWNER), &Ask::Get);
    for wrong in [json!([]), json!({ "have": "7" }), json!({ "key": "k" })] {
        assert_eq!(code(&post(&role, &get, &wrong).await), (400, "bad_request"), "{wrong}");
    }
    assert_eq!(role.http_body("POST", &get, None, "{").await.0, 400);
    // Nothing changed.
    let (_, got) = ask(&role, OWNER, Ask::Get, LAPTOP, json!({})).await;
    assert_eq!(got["serial"], 7);
    assert_eq!(sshsig::NAMESPACE, "podssh-net-index");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relay_with_no_nets_has_no_such_path() {
    let role = Role::start().await;
    let (status, _) = post(&role, &path(&owner_id(OWNER), &Ask::Get), &json!({})).await;
    assert_eq!(status, 404);
    assert_eq!(relays(&role).await["nets"], Value::Null);
}

async fn relays(role: &Role) -> Value {
    let (status, body) = role.http("GET", "/relays.json", None).await;
    assert_eq!(status, 200, "{body}");
    serde_json::from_str(&body).expect("JSON")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_member_reaches_the_node_of_another_by_its_key() {
    let dir = Dir::new("leg");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB])).await;
    let waits = ask(&role, OWNER, Ask::Leg(key(LAB)), LAPTOP, json!({})).await;
    assert_eq!((code(&waits), &waits.1["retry"]), ((404, "no_node"), &json!(true)));
    let absent = ask(&role, OWNER, Ask::Leg(key(PHONE)), LAPTOP, json!({})).await;
    assert_eq!((code(&absent), &absent.1["retry"]), ((404, "not_in_net"), &json!(false)));
    let (pair, node) = node(&role, OWNER, LAB).await;
    assert!(pair["connect_token"].is_null() && pair["stop_token"].is_string(), "{pair}");
    let (member, id) = leg(&role, OWNER, LAPTOP, LAB, &node).await;
    carries(&member, &node, &id).await;
    // The document of the relay offers it, and /health counts with no name.
    let offer = relays(&role).await["nets"].clone();
    assert_eq!((&offer["version"], &offer["owners"]), (&json!(1), &json!("anyone")));
    assert_eq!((&offer["owner_keys"], &offer["limits"]["list_bytes"]), (&json!(["ssh-ed25519"]), &json!(65_536)));
    let health = pod_relay_serve::ssh::nets::health(role.ssh.nets.as_ref().unwrap(), &role.ssh.pairs);
    assert_eq!(health, json!({ "lists": 1, "floors": 0, "pairs": 1 }));
}

/// A new list without the laptop, in the middle of its session: its leg ends
/// at once, its token of one leg is refused, and it reads and draws no more.
/// The session of the phone goes on.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_member_loses_its_open_leg_and_the_others_keep_theirs() {
    let dir = Dir::new("removed");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB, PHONE])).await;
    let (_, node) = node(&role, OWNER, LAB).await;
    let (laptop, theirs) = leg(&role, OWNER, LAPTOP, LAB, &node).await;
    let (phone, own) = leg(&role, OWNER, PHONE, LAB, &node).await;
    carries(&laptop, &node, &theirs).await;
    let (_, drawn) = ask(&role, OWNER, Ask::Leg(key(LAB)), LAPTOP, json!({})).await;

    taken(&role, OWNER, &list(OWNER, 2, &[LAB, PHONE])).await;
    let (code_of, why) = closed(&laptop).await;
    assert_eq!((code_of, why.as_str()), GONE);
    let told = next_text(&node).await;
    assert_eq!((&told["type"], &told["id"], &told["reason"]), (&json!("close"), &json!(theirs), &json!(GONE.1)));
    let (name, token) = (drawn["name"].as_str().unwrap(), drawn["token"].as_str().unwrap());
    let refused = role.socket(&format!("/v1/connect/{name}"), token).await;
    assert_eq!(ssh_harness::refusal(refused).0, 403, "the token that it drew before");
    for what in [Ask::Get, Ask::Pair, Ask::Leg(key(LAB))] {
        assert_eq!(code(&ask(&role, OWNER, what, LAPTOP, json!({})).await), (403, "not_listed"), "{what:?}");
    }
    carries(&phone, &node, &own).await;
}

/// A removed node loses its socket and its pair, and so does each node of a
/// list that its owner deletes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_removed_node_loses_its_pair() {
    let dir = Dir::new("node");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB])).await;
    let (pair, lab) = node(&role, OWNER, LAB).await;
    let (_, laptop) = node(&role, OWNER, LAPTOP).await;
    taken(&role, OWNER, &list(OWNER, 2, &[LAPTOP])).await;
    let (code_of, why) = closed(&lab).await;
    assert_eq!((code_of, why.as_str()), GONE);
    let road = format!("/v1/node/{}", pair["name"].as_str().unwrap());
    let again = role.socket(&road, pair["node_token"].as_str().unwrap());
    assert_eq!(ssh_harness::refusal(again.await).0, 403, "its token is refused");
    taken(&role, OWNER, &deletion(OWNER, 3)).await;
    let (code_of, why) = closed(&laptop).await;
    assert_eq!((code_of, why.as_str()), GONE);
    assert_eq!(role.ssh.pairs.in_nets(), 0);
}

/// Another owner writes the key of the lab in its own list: its machine gets
/// no leg to the lab, whose node joined in the net of the first owner alone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_owner_who_lists_the_key_of_a_stranger_gets_no_leg_to_it() {
    let dir = Dir::new("two-owners");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAPTOP, LAB])).await;
    taken(&role, OTHER, &list(OTHER, 1, &[PHONE, LAB])).await;
    let (_, home) = node(&role, OWNER, LAB).await;
    assert_eq!(code(&ask(&role, OTHER, Ask::Leg(key(LAB)), PHONE, json!({})).await), (404, "no_node"));
    let (member, id) = leg(&role, OWNER, LAPTOP, LAB, &home).await;
    // The lab joins the second net too: each leg goes to the node of its net.
    let (_, away) = node(&role, OTHER, LAB).await;
    let (phone, other) = leg(&role, OTHER, PHONE, LAB, &away).await;
    carries(&phone, &away, &other).await;
    // The second owner throws the lab out: the first net does not change.
    taken(&role, OTHER, &list(OTHER, 2, &[PHONE])).await;
    let (code_of, why) = closed(&away).await;
    assert_eq!((code_of, why.as_str()), GONE);
    carries(&member, &home, &id).await;
}

/// The node of a net cannot hand out a leg that the relay cannot name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_of_a_net_registers_no_token() {
    let dir = Dir::new("token");
    let role = relay(&dir).await;
    taken(&role, OWNER, &list(OWNER, 1, &[LAB])).await;
    let (_, node) = node(&role, OWNER, LAB).await;
    let token = json!({ "type": "token", "digest": "ab".repeat(32), "expires": now_ms() + 60_000 });
    node.send_text(&token.to_string()).await.unwrap();
    assert_eq!(closed(&node).await, (Some(1003), "unknown control type".to_string()));
}

/// `POST path` with `body` to `road`, on a connection whose TLS asked for
/// `name`, and whose Host is `name`.
async fn as_name(road: &Arc<Ssh>, name: &str, path: &str, body: &Value) -> (u16, Value) {
    let (mut near, far) = tokio::io::duplex(256 * 1024);
    let sni = Some(name.to_string());
    tokio::spawn(pod_relay_serve::ssh::request::serve_connection(far, road.clone(), sni, None));
    let body = body.to_string();
    let head = format!("POST {path} HTTP/1.1\r\nHost: {name}\r\nContent-Length: {}\r\n\r\n", body.len());
    near.write_all(format!("{head}{body}").as_bytes()).await.unwrap();
    let mut answer = String::new();
    tokio::time::timeout(LIMIT, near.read_to_string(&mut answer)).await.expect("an answer in time").unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").expect("a head");
    (head[9..12].parse().unwrap(), serde_json::from_str(body).unwrap_or(Value::String(body.to_string())))
}

/// The proof of the laptop for the relay `name`.
fn proof_for(name: &str, path: &str, challenge: &Value) -> Value {
    let proof = pod_relay::keyed::proof(&machine(LAPTOP), name, path, challenge.as_str().expect("a challenge"));
    serde_json::from_slice(&proof).unwrap()
}

/// A member asks a hostile relay. That one asks the honest relay for a
/// challenge under its own name, gives it to the member, and sends the
/// member's proof on. The honest relay takes the proof for no list and for no
/// token, and takes the one that the member makes for the honest name.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_relay_in_the_middle_reads_no_list_and_mints_no_token() {
    let dir = Dir::new("middle");
    let keys = dir.0.join("keys");
    std::fs::write(&keys, format!("{}\n", machine(LAPTOP).public().fingerprint())).unwrap();
    let honest = Role::shaped(|ssh| {
        keep_in(ssh, &dir.0).expect("the state");
        ssh.names = vec!["honest.test".to_string()];
        ssh.mint = Mint::Keys(keys.clone().into());
        ssh.forward = vec![ssh_harness::secret()];
    })
    .await;
    taken(&honest, OWNER, &list(OWNER, 1, &[LAPTOP])).await;
    for path in [path(&owner_id(OWNER), &Ask::Get), "/v1/mint".to_string()] {
        let (status, asked) = as_name(&honest.ssh, "hostile.test", &path, &json!({})).await;
        assert_eq!(status, 401, "the challenge that the hostile relay hands on: {asked}");
        let theirs = proof_for("hostile.test", &path, &asked["challenge"]);
        let (status, answer) = as_name(&honest.ssh, "hostile.test", &path, &theirs).await;
        assert_eq!(status, 403, "{path}: {answer}");
        assert!(answer.to_string().contains("no name of this relay"), "{path}: {answer}");
        // The owner's line has the cause and the repair, and the client neither.
        assert!(!answer.to_string().contains("honest.test") && !answer.to_string().contains("--name"), "{answer}");
        let road = if path == "/v1/mint" { "/v1/mint" } else { "net" };
        let line = format!("{road}: refused, the client dialed hostile.test (TLS: hostile.test), which is none of");
        assert!(honest.said(&line) && honest.said("honest.test; it must dial one of them"), "{line}");
        let own = proof_for("honest.test", &path, &asked["challenge"]);
        assert_eq!(as_name(&honest.ssh, "honest.test", &path, &own).await.0, 200, "{path}");
    }
    assert!(honest.ssh.unnamed().is_none());
    let unnamed = Role::shaped(|ssh| ssh.mint = Mint::Keys(keys.into())).await;
    assert!(unnamed.ssh.unnamed().is_some_and(|words| words.contains("a relay in the middle")));
}
