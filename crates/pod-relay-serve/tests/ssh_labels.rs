//! The labelled pairs at the road, with the node and the streams of
//! `pod-relay`: the token of an owner, the list and the end of a label, an end
//! that no renewal moves, and the bounds.

mod relays_harness;

use std::sync::Arc;
use std::time::Duration;

use pod_relay::pair::{self, OperatorPart, Pair};
use pod_relay::reverse::{Exit, NodeState};
use pod_relay_core::ssh::owner::{self, Owner};
use pod_relay_core::ssh::pairs::{PER_LABEL, PER_OWNER};
use pod_relay_core::token::Secret;
use pod_relay_serve::ssh;
use relays_harness::reverse_harness::{Role, closed, echo};
use relays_harness::{
    Door, LIMIT, Lines, MIB, assert_ended_well, layer, node, over, sessions, start, stream, until_line,
};
use serde_json::{Value, json};
use tokio::sync::watch;

fn secret(text: &str) -> Secret {
    Secret::new(format!("test-labels-secret-0123456789abcdef-{text}").as_bytes()).unwrap()
}

async fn road() -> Role {
    Role::shaped(|ssh| ssh.forward = vec![secret("a")]).await
}

/// One request: its status, and its answer as JSON or as text.
async fn asked(role: &Role, method: &str, path: &str, token: Option<&str>, body: Value) -> (u16, Value) {
    let body = if method == "POST" { body.to_string() } else { String::new() };
    let (status, text) = role.http_body(method, path, token, &body).await;
    (status, serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

async fn owner_of(role: &Role) -> String {
    let (status, given) = asked(role, "POST", "/v1/owner", None, json!({})).await;
    assert_eq!(status, 200, "{given}");
    given["owner_token"].as_str().unwrap().to_string()
}

async fn made(role: &Role, token: &str, label: &str) -> Pair {
    let (status, given) = asked(role, "POST", "/v1/pair", Some(token), json!({ "label": label })).await;
    assert_eq!((status, given["label"].as_str()), (200, Some(label)), "{given}");
    pair::parse(&role.relay, given.to_string().as_bytes(), ssh::now_ms() as i64).unwrap()
}

async fn listed(role: &Role, token: &str, label: &str) -> Vec<Value> {
    let (status, given) = asked(role, "GET", &format!("/v1/labels/{label}"), Some(token), json!({})).await;
    assert_eq!(status, 200, "{given}");
    given["pairs"].as_array().unwrap().clone()
}

async fn revoked(role: &Role, token: &str, label: &str) -> Value {
    let (status, given) = asked(role, "POST", &format!("/v1/labels/{label}/revoke"), Some(token), json!({})).await;
    assert_eq!(status, 200, "{given}");
    given
}

/// A node of `pair` with an echo, once it is online.
async fn joined(pair: Pair, stop: &watch::Receiver<bool>) -> tokio::task::JoinHandle<Exit> {
    let lines = Lines::default();
    let task = tokio::spawn(node(pair, sessions(echo(Arc::default())), lines.clone(), stop.clone()));
    until_line(&lines, "online:").await;
    task
}

/// Who may ask: the token of the owner alone. Each token of a pair, of the
/// forward road and of nobody is refused with one text, and so is a token of
/// another relay; one whose time passed hears that.
#[tokio::test]
async fn the_token_of_the_owner_alone_opens_a_label() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    let pair = made(&role, &mine, "lease-1").await;
    let forward =
        pod_relay_core::token::mint(&secret("a"), pod_relay_core::token::Scope::Forward, ssh::now_ms(), 3_600_000);
    let foreign = owner::mint(&secret("b"), &Owner([1; 16]), ssh::now_ms(), 3_600_000).unwrap().0;
    let forward = forward.unwrap();
    let tokens = [
        None,
        Some("x"),
        Some(pair.node_token()),
        Some(pair.connect_token()),
        Some(pair.stop_token()),
        Some(&forward),
        Some(&foreign),
    ];
    let asks = [("GET", "/v1/labels"), ("GET", "/v1/labels/lease-1"), ("POST", "/v1/labels/lease-1/revoke")];
    for (method, path) in asks {
        for token in tokens {
            let (status, said) = asked(&role, method, path, token, json!({})).await;
            assert_eq!((status, said.as_str().map(str::trim)), (403, Some("reverse: forbidden")), "{method} {path}");
        }
        // A token in a URL is none: a log keeps a URL.
        let (status, _) = asked(&role, method, &format!("{path}?token={mine}"), None, json!({})).await;
        assert_eq!(status, 403, "{path}");
    }
    let (status, said) = asked(&role, "POST", "/v1/pair", Some(pair.stop_token()), json!({ "label": "l" })).await;
    assert_eq!(status, 403, "{said}");
    let past = owner::mint(&secret("a"), &Owner([1; 16]), ssh::now_ms() - 120_000, 60_000).unwrap().0;
    let (status, said) = asked(&role, "GET", "/v1/labels", Some(&past), json!({})).await;
    assert_eq!((status, said.as_str().map(str::trim)), (403, Some("reverse: owner token expired")));
    // Another owner sees nothing of it, and ends nothing.
    let other = owner_of(&role).await;
    assert!(listed(&role, &other, "lease-1").await.is_empty());
    assert_eq!(revoked(&role, &other, "lease-1").await["revoked"], 0);
    assert_eq!(listed(&role, &mine, "lease-1").await.len(), 1);
}

/// The renewed token is of the same owner; `end_others` ends each one of
/// before, and needs a token where the road mints for anyone.
#[tokio::test]
async fn an_owner_renews_its_token_and_ends_the_ones_of_before() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let first = owner_of(&role).await;
    made(&role, &first, "l").await;
    let (_, second) = asked(&role, "POST", "/v1/owner", Some(&first), json!({ "life_s": 60 })).await;
    let second = second["owner_token"].as_str().unwrap().to_string();
    assert_eq!(listed(&role, &second, "l").await.len(), 1);
    assert_eq!(listed(&role, &first, "l").await.len(), 1, "a renewal ends nothing");
    let (status, _) = asked(&role, "POST", "/v1/owner", None, json!({ "end_others": true })).await;
    assert_eq!(status, 400);
    let (status, third) = asked(&role, "POST", "/v1/owner", Some(&second), json!({ "end_others": true })).await;
    assert_eq!((status, third["ended_others"].as_bool()), (200, Some(true)), "{third}");
    for old in [&first, &second] {
        for (path, body) in [("/v1/pair", json!({ "label": "l" })), ("/v1/owner", json!({}))] {
            let (status, said) = asked(&role, "POST", path, Some(old), body).await;
            assert_eq!(status, 403, "{path}");
            assert_eq!(said.as_str().map(str::trim), Some("reverse: owner token ended by its owner"));
        }
    }
    assert_eq!(listed(&role, third["owner_token"].as_str().unwrap(), "l").await.len(), 1);
}

/// What a maker asks for in another form is refused, and makes no pair.
#[tokio::test]
async fn a_wish_of_another_form_makes_no_pair() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    for bad in [
        json!({ "label": "" }),
        json!({ "label": "A" }),
        json!({ "label": 7 }),
        json!({ "label": "a/b" }),
        json!({ "label": "a".repeat(65) }),
        json!({ "ttl_s": 59 }),
        json!({ "ttl_s": 259_201 }),
        json!({ "ttl_s": "60" }),
        json!({ "ttl_s": 60.5 }),
        json!([]),
    ] {
        let (status, said) = asked(&role, "POST", "/v1/pair", Some(&mine), bad.clone()).await;
        assert_eq!(status, 400, "{bad}: {said}");
    }
    for bad in [json!({ "life_s": 59 }), json!({ "life_s": 2_592_001 }), json!({ "end_others": 1 }), json!([])] {
        let (status, said) = asked(&role, "POST", "/v1/owner", None, bad.clone()).await;
        assert_eq!(status, 400, "{bad}: {said}");
    }
    assert!(role.ssh.pairs.is_empty());
    let (status, plain) = asked(&role, "POST", "/v1/pair", None, json!({ "label": null, "other": 1 })).await;
    assert_eq!((status, plain.get("label"), plain.get("fixed")), (200, None, None), "{plain}");
    for (method, path) in [("GET", "/v1/owner"), ("POST", "/v1/labels"), ("GET", "/v1/labels/l/revoke")] {
        assert_eq!(asked(&role, method, path, Some(&mine), json!({})).await.0, 405, "{method} {path}");
    }
    assert_eq!(asked(&role, "GET", "/v1/labels/l/x", Some(&mine), json!({})).await.0, 404);
    assert_eq!(asked(&role, "GET", "/v1/labels/L", Some(&mine), json!({})).await.0, 400);
}

/// A label at its bound, whose pairs each have a node: one more pair is
/// refused, the list has each one and no token, and one revoke ends each node.
#[tokio::test]
async fn a_label_at_its_bound_is_listed_and_ended_whole() {
    pod_testkit::need_loopback!();
    let role = Role::shaped(|ssh| ssh.forward = vec![secret("a")]).await;
    let mine = owner_of(&role).await;
    // The brake of an address is of the requests: the pairs come from the table.
    let owner = role.ssh.pairs.owned(&role.ssh.forward, &mine, ssh::now_ms()).unwrap().owner;
    let label = pod_relay_core::ssh::pairs::Label::new(owner, "many").unwrap();
    let wish = pod_relay_core::ssh::pairs::Wish { label: Some(label), ..Default::default() };
    let mut sockets = Vec::new();
    for _ in 0..PER_LABEL {
        let pair = role.ssh.pairs.make_as(ssh::now_ms(), &wish, None).unwrap();
        let socket = role.socket(&format!("/v1/node/{}", pair.name), &pair.node).await;
        sockets.push(socket.unwrap_or_else(|e| panic!("{e}")));
    }
    let (status, said) = asked(&role, "POST", "/v1/pair", Some(&mine), json!({ "label": "many" })).await;
    assert_eq!(status, 429, "{said}");
    assert!(said.as_str().unwrap().contains(&format!("the label holds {PER_LABEL} pairs")), "{said}");
    made(&role, &mine, "other").await;
    let rows = listed(&role, &mine, "many").await;
    assert_eq!(rows.len(), PER_LABEL);
    assert!(rows.iter().all(|row| row["online"] == true && row["sessions"] == 0), "{rows:?}");
    let keys = ["expires", "fixed", "halted", "name", "online", "sessions"];
    assert!(rows.iter().all(|row| row.as_object().unwrap().keys().eq(keys)), "{rows:?}");
    let (_, all) = asked(&role, "GET", "/v1/labels", Some(&mine), json!({})).await;
    let counts = json!([
        { "label": "many", "online": PER_LABEL, "pairs": PER_LABEL, "sessions": 0 },
        { "label": "other", "online": 0, "pairs": 1, "sessions": 0 },
    ]);
    assert_eq!(all["labels"], counts);
    let done = revoked(&role, &mine, "many").await;
    assert_eq!((&done["revoked"], &done["nodes"]), (&json!(PER_LABEL), &json!(PER_LABEL)));
    for socket in &sockets {
        assert_eq!(closed(socket).await, (Some(1001), "operator stopped reverse relay".into()));
    }
    assert!(listed(&role, &mine, "many").await.is_empty());
    assert_eq!(revoked(&role, &mine, "many").await["revoked"], 0, "a repeat is no error");
    assert_eq!(role.ssh.pairs.len(), 1);
    const { assert!(PER_OWNER > PER_LABEL) };
}

/// A stream over a labelled pair goes on over cuts of both ways, byte for
/// byte.
#[tokio::test(flavor = "multi_thread")]
async fn a_stream_of_a_labelled_pair_goes_on_over_cuts() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    let pair = made(&role, &mine, "lease-1").await;
    let door = Door::before(role.relay.port).await;
    let (stop, stopped) = watch::channel(false);
    let node = joined(door.pair(pair_of(&pair)), &stopped).await;
    let several = over([door.part(&pair)]);
    let session = start(&several, layer()).await;
    let carried = stream(session, 16 * MIB, async || {
        for _ in 0..3 {
            let before = door.opened().len();
            door.cut_open();
            // The node and the operator each come again.
            let back = relays_harness::until(LIMIT, || door.opened().len() >= before + 2).await;
            assert!(back, "both ends come again");
        }
    })
    .await;
    assert_ended_well(&carried);
    assert!(carried.resumes() >= 1, "{:?}", carried.notes);
    stop.send(true).unwrap();
    assert!(matches!(node.await.unwrap(), Exit::Stopped));
}

/// The same pair again, as a file gives it.
fn pair_of(pair: &Pair) -> Pair {
    pair.with_expiry(pair.expires_ms)
}

/// A revoke in the middle of a transfer: the stream ends and does not resume,
/// its node ends too, and the stream of another label goes on.
#[tokio::test(flavor = "multi_thread")]
async fn a_revoke_ends_a_transfer_and_the_other_label_goes_on() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    let (gone, stays) = (made(&role, &mine, "lease-1").await, made(&role, &mine, "lease-2").await);
    let (stop, stopped) = watch::channel(false);
    let first = joined(pair_of(&gone), &stopped).await;
    let second = joined(pair_of(&stays), &stopped).await;
    let over_gone = over([OperatorPart::of(&gone)]);
    let session = start(&over_gone, layer()).await;
    let (mut app, end) = tokio::io::duplex(64 * 1024);
    let carrying = tokio::spawn(async move { session.carry(end, |_| {}).await });
    let over_stays = over([OperatorPart::of(&stays)]);
    let session = start(&over_stays, layer()).await;
    let carried = stream(session, 8 * MIB, async || {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut buf = vec![7u8; 256 * 1024];
        app.write_all(&buf).await.unwrap_or_else(|e| panic!("{e}"));
        app.read_exact(&mut buf[..1024]).await.unwrap();
        let rows = listed(&role, &mine, "lease-1").await;
        assert_eq!((&rows[0]["online"], &rows[0]["sessions"]), (&json!(true), &json!(1)));
        let done = revoked(&role, &mine, "lease-1").await;
        assert_eq!(done, json!({ "label": "lease-1", "revoked": 1, "nodes": 1, "sessions": 1 }));
        // The stream's end reaches the application, within the time of a Close
        // and long before the time that a lost link would wait.
        let ended = tokio::time::timeout(LIMIT, carrying).await.expect("the end of the stream");
        let ended = format!("{:?}", ended.unwrap());
        assert!(ended.contains("operator stopped reverse relay"), "{ended}");
    })
    .await;
    assert_ended_well(&carried);
    assert_eq!(carried.losses(), 0, "{:?}", carried.notes);
    let exit = tokio::time::timeout(LIMIT, first).await.expect("the end of the node").unwrap();
    assert!(matches!(exit, Exit::PairStopped), "{exit:?}");
    // A new operator with the same part is refused.
    let refused = start_fails(&over([OperatorPart::of(&gone)])).await;
    assert!(refused.contains("403"), "{refused}");
    stop.send(true).unwrap();
    assert!(matches!(second.await.unwrap(), Exit::Stopped));
}

/// Sixteen pairs of one label, each with a node and a stream at once, as a copy
/// between two machines takes them: each stream whole, and one revoke for all.
#[tokio::test(flavor = "multi_thread")]
async fn sixteen_pairs_of_one_label_carry_a_stream_each() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    let (_stop, stopped) = watch::channel(false);
    let mut nodes = Vec::new();
    let mut streams = tokio::task::JoinSet::new();
    for _ in 0..16 {
        let pair = made(&role, &mine, "copy-1").await;
        nodes.push(joined(pair_of(&pair), &stopped).await);
        streams.spawn(async move {
            let several = over([OperatorPart::of(&pair)]);
            let session = start(&several, layer()).await;
            stream(session, 2 * MIB, async || {}).await
        });
    }
    while let Some(carried) = streams.join_next().await {
        assert_ended_well(&carried.unwrap());
    }
    let done = revoked(&role, &mine, "copy-1").await;
    assert_eq!((&done["revoked"], &done["nodes"]), (&json!(16), &json!(16)));
    for node in nodes {
        let exit = tokio::time::timeout(LIMIT, node).await.expect("the end of the node").unwrap();
        assert!(matches!(exit, Exit::PairStopped), "{exit:?}");
    }
}

async fn start_fails(several: &pod_relay::reverse::several::Several) -> String {
    let started = tokio::time::timeout(4 * LIMIT, several.start(layer())).await.expect("an answer in time");
    format!("{:?}", started.err().expect("no session of a revoked pair"))
}

/// The end that a maker asked for ends the sockets, though the node renews its
/// pair; the node reports that end, before a renewal and after it.
#[tokio::test]
async fn a_fixed_end_holds_against_a_node_that_renews() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let mine = owner_of(&role).await;
    let asks = json!({ "label": "l", "ttl_s": 3600 });
    let (_, given) = asked(&role, "POST", "/v1/pair", Some(&mine), asks).await;
    let (name, end) = (given["name"].as_str().unwrap(), given["expires"].as_i64().unwrap());
    assert_eq!(given["fixed"], true);
    let left = end - ssh::now_ms() as i64;
    assert!((3_590_000..=3_600_000).contains(&left), "{left} ms");
    for token in ["node_token", "stop_token"] {
        let path = format!("/v1/renew/{name}");
        let (status, renewed) = asked(&role, "POST", &path, given[token].as_str(), json!({})).await;
        assert_eq!((status, renewed["expires"].as_i64()), (200, Some(end)), "{token}");
    }
    let row = &listed(&role, &mine, "l").await[0];
    assert_eq!((row["expires"].as_i64(), row["fixed"].as_bool()), (Some(end), Some(true)));

    // A pair that ends in 3 s, made as if a while before.
    let wish = pod_relay_core::ssh::pairs::Wish { life_ms: Some(60_000), ..Default::default() };
    let made_ms = ssh::now_ms() - 57_000;
    let short = role.ssh.pairs.make_as(made_ms, &wish, None).unwrap();
    let body = json!({ "name": short.name, "node_token": short.node, "connect_token": short.connect,
        "stop_token": short.stop, "expires": short.expires_ms + 3_600_000 });
    let pair = pair::parse(&role.relay, body.to_string().as_bytes(), made_ms as i64).unwrap();
    let pair = pair.with_expiry(short.expires_ms as i64);
    let state = Arc::new(NodeState::default());
    assert_eq!(state.pair_ends_ms(), None, "no socket yet");
    let (trust, ctx) = (pod_ws::Trust::Default, relays_harness::reverse_harness::context());
    let mut config = pod_relay::reverse::NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings: pod_relay::reverse::Settings { node: state.clone(), ..Default::default() },
        repair: None,
        wire: pod_relay::reverse::Wire::PlainLoopback,
        say: None,
    };
    let handler = Arc::new(sessions(echo(Arc::default())));
    let run = Box::pin(pod_relay::reverse::run(&mut config, handler, std::future::pending()));
    let exit = tokio::time::timeout(Duration::from_secs(20), run).await.expect("the end of the pair");
    assert!(matches!(exit, Exit::PairExpired), "{exit:?}");
    assert_eq!(state.pair_ends_ms(), Some(short.expires_ms as i64));
}

/// `/relays.json` offers the labels where the road has a secret and makes a
/// pair, and not elsewhere.
#[tokio::test]
async fn the_labels_are_offered_where_they_are_served() {
    pod_testkit::need_loopback!();
    let role = road().await;
    let (_, relays) = asked(&role, "GET", "/relays.json", None, json!({})).await;
    assert!(pair::label::offered(&relays), "{relays}");
    assert_eq!((&relays["labels"]["per_label"], &relays["labels"]["per_owner"]), (&json!(64), &json!(512)));
    let bare = Role::start().await;
    let (_, relays) = asked(&bare, "GET", "/relays.json", None, json!({})).await;
    assert!(!pair::label::offered(&relays));
    assert_eq!(asked(&bare, "POST", "/v1/owner", None, json!({})).await.0, 503);
}
