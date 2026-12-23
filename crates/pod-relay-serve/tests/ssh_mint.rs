//! The mint and the token of the forward road: `POST /v1/mint` gives an
//! `ephm1` token that `/connect/` takes, `GET` is `405`, `?once=1` a token
//! that one upgrade spends, a name with the label `iroh` the scope `iroh`;
//! the token in its header, in `?token=` and in the path form, the header
//! first; the token, the target and its policy before the `426`; the brake
//! of the mints and of the wrong tokens of one address.

mod ssh_harness;

use pod_relay_core::token::{self, Scope, Secret};
use pod_relay_serve::ssh::{Mint, now_ms};
use pod_ws::frame::OPCODE_BINARY;
use serde_json::Value;
use ssh_harness::{Role, greeting, next, refusal, token};

const LINE: &str = "SSH-2.0-minted\r\n";

/// The JSON of a mint's answer.
fn minted(body: &str) -> Value {
    serde_json::from_str(body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_minted_token_opens_the_forward_road_and_a_get_of_the_mint_is_405() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let (status, body) = role.http("POST", "/v1/mint", None).await;
    assert_eq!(status, 200, "{body}");
    let doc = minted(&body);
    assert_eq!(doc["scope"], "forward", "{body}");
    let minted_token = doc["token"].as_str().unwrap().to_string();
    assert!(minted_token.starts_with("ephm1.") && doc["expires"].as_u64() > Some(now_ms()), "{body}");
    let session = role.socket(&format!("/connect/127.0.0.1/{target}"), &minted_token).await.expect("the minted token");
    assert_eq!(next(&session).await, Some((OPCODE_BINARY, LINE.as_bytes().to_vec())));
    let (status, text) = role.raw("GET", "/v1/mint", "", "").await;
    assert_eq!(status, 405, "{text}");
    assert!(text.contains("\r\nAllow: POST\r\n"), "{text}");
    let big = "x".repeat(5000);
    assert_eq!(role.raw("POST", "/v1/mint", "", &big).await.0, 413, "a body past 4096 bytes");
}

/// A page reads the token, each refusal with its wait, and the pool.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_page_can_read_the_mint_its_refusals_and_the_pool() {
    const READS: &str = "\r\nAccess-Control-Allow-Origin: *\r\n";
    let page = "Origin: https://pages.example\r\n";
    let role = Role::start(|_| {}).await;
    let table = [
        ("POST", "/v1/mint", "{}", 200),
        ("POST", "/v1/mint?once=1", "{}", 200),
        ("GET", "/v1/mint", "", 405),
        ("GET", "/relays.json", "", 200),
        ("GET", "/connect/example.com/22", "", 403),
    ];
    for (method, path, body, wanted) in table {
        let (status, text) = role.raw(method, path, page, body).await;
        assert_eq!((status, text.matches(READS).count()), (wanted, 1), "{method} {path}: {text}");
    }
    let nobody = Role::start(|ssh| ssh.mint = Mint::Nobody).await;
    let (status, text) = nobody.raw("POST", "/v1/mint", page, "{}").await;
    assert_eq!((status, text.contains(READS)), (503, true), "{text}");
    // The wait of the brake is a field that a page reads only when it is named.
    while role.raw("POST", "/v1/mint", page, "{}").await.0 != 429 {}
    let (_, text) = role.raw("POST", "/v1/mint", page, "{}").await;
    assert!(text.contains(READS) && text.contains("\r\nRetry-After: "), "{text}");
    assert!(text.contains("\r\nAccess-Control-Expose-Headers: Retry-After\r\n"), "{text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_of_one_session_takes_one_upgrade() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let (status, body) = role.http("POST", "/v1/mint?once=1", None).await;
    assert_eq!(status, 200, "{body}");
    let doc = minted(&body);
    assert_eq!((doc["once"].as_bool(), doc["scope"].as_str()), (Some(true), Some("forward")), "{body}");
    let once = doc["token"].as_str().unwrap().to_string();
    let path = format!("/connect/127.0.0.1/{target}");
    let first = role.socket(&path, &once).await.expect("the one upgrade");
    assert_eq!(next(&first).await, Some((OPCODE_BINARY, LINE.as_bytes().to_vec())));
    let (status, body) = refusal(role.socket(&path, &once).await);
    assert_eq!(status, 403, "a second upgrade: {body}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_name_of_the_iroh_relay_mints_its_scope_where_the_road_keys_it_and_nobody_mints_503() {
    let iroh = Secret::new(b"test-iroh-secret-0123456789abcdef").unwrap();
    let role = Role::start(move |ssh| ssh.iroh = vec![iroh]).await;
    let (status, text) = role.raw("POST", "/v1/mint", "Host: mw-lax-1.iroh.relay.example\r\n", "{}").await;
    assert_eq!(status, 200, "{text}");
    let doc = minted(text.split_once("\r\n\r\n").unwrap().1);
    assert_eq!(doc["scope"], "iroh", "{text}");
    let iroh = Secret::new(b"test-iroh-secret-0123456789abcdef").unwrap();
    assert!(token::verify(&[iroh], Scope::Iroh, doc["token"].as_str().unwrap(), now_ms()).is_ok());
    let nobody = Role::start(|ssh| ssh.mint = Mint::Nobody).await;
    assert_eq!(nobody.http("POST", "/v1/mint", None).await.0, 503);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_token_is_read_from_its_header_its_query_and_the_path_form_the_header_first() {
    let target = greeting(LINE).await;
    let role = Role::private().await;
    let good = token();
    let (status, text) = role.upgrade(&format!("/connect/127.0.0.1/{target}?token={good}"), "").await;
    assert_eq!(status, 101, "?token=: {text}");
    let (status, text) = role.upgrade(&format!("/t/{good}/connect/127.0.0.1/{target}"), "").await;
    assert_eq!(status, 101, "/t/<token>/: {text}");
    let wrong = "X-Relay-Token: wrong\r\n";
    let (status, text) = role.upgrade(&format!("/connect/127.0.0.1/{target}?token={good}"), wrong).await;
    assert_eq!((status, text.contains("forward: missing or wrong token")), (403, true), "the header wins: {text}");
    let (status, text) = role.upgrade(&format!("/t/{good}/connect/127.0.0.1/{target}"), wrong).await;
    assert_eq!(status, 403, "the header wins over the path form: {text}");
    let (status, _) = role.http("GET", &format!("/t/a%zz/connect/127.0.0.1/{target}"), None).await;
    assert_eq!(status, 400, "a broken encoding of the path form");
    let (status, text) = role.upgrade(&format!("/connect/127.0.0.1/{target}"), "").await;
    assert_eq!(status, 403, "no token: {text}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_token_the_target_and_its_policy_come_before_the_426() {
    let target = greeting(LINE).await;
    let role = Role::start(|_| {}).await;
    let good = token();
    let (status, _) = role.http("GET", &format!("/connect/127.0.0.1/{target}"), Some("wrong")).await;
    assert_eq!(status, 403, "a wrong token before the 426");
    let (status, body) = role.http("GET", "/connect/127.0.0.1/22", Some(&good)).await;
    assert_eq!(status, 400, "a bad target before the 426: {body}");
    let (status, body) = role.http("GET", "/connect/example.com/22", Some(&good)).await;
    assert_eq!(status, 426, "a GET with no upgrade asks no resolver: {body}");
    let (status, _) = role.http("GET", "/connect/140.82.112.3/22", Some(&good)).await;
    assert_eq!(status, 426, "a public address with no upgrade");
    // An absolute form routes by its path.
    let (status, _) = role.http("GET", "http://relay.example/connect/example.com/22", Some(&good)).await;
    assert_eq!(status, 426, "the absolute form");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_brake_counts_the_mints_and_the_wrong_tokens_of_one_address() {
    let role = Role::start(|_| {}).await;
    let limit = role.ssh.brake.limit();
    for n in 0..limit {
        assert_eq!(role.http("POST", "/v1/mint", None).await.0, 200, "mint {n}");
    }
    let (status, text) = role.raw("POST", "/v1/mint", "", "{}").await;
    assert_eq!(status, 429, "{text}");
    assert!(text.contains("\r\nRetry-After: "), "{text}");
    role.until_said("/v1/mint: braked").await;
    // The wrong tokens of another road: the strike fills the minute, and a
    // good token then waits too.
    let struck = Role::start(|_| {}).await;
    for _ in 0..struck.ssh.brake.limit() {
        assert_eq!(struck.http("GET", "/connect/example.com/22", Some("wrong")).await.0, 403);
    }
    assert_eq!(struck.http("GET", "/connect/example.com/22", Some(&token())).await.0, 429);
}
