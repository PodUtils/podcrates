//! The delegated credential of a covered daemon (podssh's
//! `relay_serve_cover.rs` and `relay_serve_cover_credential.rs`): a token
//! gets a credential of the same name, bound to the exporter of its
//! connection; the pair's mint and the live upgrade take it; another key,
//! another name, a lapsed window and a replay each get the site's 404.

#![cfg(unix)]

mod cover_rig;

use cover_rig::{ROLE, SEED, SERVER, Tree, ask_on, credential_for, exporter, signed, start, target, token, upgrade_on};
use pod_cover::{CredentialError, wire};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn now() -> i64 {
    i64::try_from(pod_relay_serve::ssh::now_ms() / 1000).unwrap()
}

/// A token gets a temporary credential of the same name, bound to the
/// exporter of the connection, which the client checks against the issuer
/// key of the answer; another name, a lapsed window and another exporter are
/// refused by name; no token gets the site.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_gets_a_credential_of_the_same_chain_and_name() {
    let rig = start("deleg", Tree::new("deleg")).await;
    let mut tls = rig.visit().await;
    let exporter = exporter(&tls);
    let subject = ed25519_dalek::SigningKey::from_bytes(&[3; 32]).verifying_key().to_bytes();
    let body = wire::subject_body(subject);
    let request = format!(
        "POST /v1/delegate HTTP/1.1\r\nHost: {ROLE}\r\nX-Relay-Token: {}\r\nContent-Length: {}\r\n\
         Connection: close\r\n\r\n{body}",
        token(),
        body.len()
    );
    tls.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(cover_rig::LIMIT, tls.read_to_end(&mut answer)).await;
    let (status, head, body) = cover_rig::split(&answer);
    assert_eq!(status, 200, "{head}");
    let (credential, issuer) = wire::decode_with_issuer(&body).expect("the credential's JSON");
    assert_eq!(issuer, rig.cover.issuer().pinned(), "the issuer key of the answer is the pinned one");
    assert_eq!(issuer, wire::issuer_signing_key(&SEED).verifying_key());
    assert_eq!((credential.issuer.as_str(), credential.name.as_str()), (ROLE, ROLE));
    assert_eq!(credential.subject_key, subject);
    assert!(credential.exporter.is_some(), "bound to the exporter");
    let now = now();
    assert_eq!(credential.verify(ROLE, now, Some(&exporter), &issuer), Ok(()));
    let refused = credential.verify("other.example", now, Some(&exporter), &issuer).unwrap_err();
    assert!(refused.to_string().contains("another name"), "{refused}");
    let refused = credential.verify(ROLE, credential.not_after + 1, Some(&exporter), &issuer).unwrap_err();
    assert!(refused.to_string().contains("expired"), "{refused}");
    let refused = credential.verify(ROLE, now, Some(b"another connection"), &issuer);
    assert_eq!(refused, Err(CredentialError::WrongBinding));
    assert!(rig.events.lock().unwrap().iter().any(|line| line == &format!("delegate {ROLE}")));
    // No token: the site, never a credential.
    let (status, _, body) = rig.ask(ROLE, "POST", "/v1/delegate", "Content-Length: 2\r\n\r\n{}").await;
    assert_eq!(status, 404, "{body}");
    assert!(body.contains("<h1>Not here</h1>"), "{body}");
}

/// `POST /v1/pair` makes nothing without the cover credential, and a
/// credential of the connection makes one pair.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_pair_mint_takes_the_cover_credential() {
    let rig = start("pair", Tree::new("pair")).await;
    let (status, _, body) = rig.ask(ROLE, "POST", "/v1/pair", "Content-Length: 2\r\n\r\n{}").await;
    assert_eq!(status, 404, "{body}");
    assert!(body.contains("<h1>Not here</h1>"), "{body}");

    let tls = rig.visit().await;
    let credential = credential_for(&rig.cover, &exporter(&tls));
    let extra = format!("X-Cover-Credential: {credential}\r\nContent-Length: 2\r\n\r\n{{}}");
    let (status, head, body) = ask_on(tls, ROLE, "POST", "/v1/pair", &extra).await;
    assert_eq!(status, 200, "{head} {body}");
    let made: serde_json::Value = serde_json::from_str(&body).expect("the pair's JSON");
    assert!(made["name"].as_str().is_some_and(|name| name.starts_with("p-")), "{body}");
    assert!(made["connect_token"].is_string() && made["node_token"].is_string(), "{body}");
}

/// The cover credential is checked on the live upgrade. A credential of
/// this connection, its key and name opens the tunnel; another key, another
/// name, a lapsed window, none at all and a replay each get the site's 404.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_live_upgrade_refuses_each_wrong_credential() {
    let rig = start("live", Tree::new("live")).await;
    let path = format!("/connect/127.0.0.1/{}", target().await);
    let now = now();

    let tls = rig.visit().await;
    let good = credential_for(&rig.cover, &exporter(&tls));
    let (status, head) = upgrade_on(tls, &token(), Some(&good), &path).await;
    assert_eq!(status, 101, "{head}");

    // Each case on a connection of its own, bound to its exporter.
    type Made = fn(i64, &[u8; 32]) -> Option<String>;
    let cases: [(&str, Made); 4] = [
        ("another key", |now, at| Some(signed([0x44; 32], ROLE, now - 5, now + 300, at))),
        ("another name", |now, at| Some(signed(SEED, "another.example", now - 5, now + 300, at))),
        ("a lapsed window", |now, at| Some(signed(SEED, ROLE, now - 300, now - 1, at))),
        ("no credential", |_, _| None),
    ];
    for (what, made) in cases {
        let tls = rig.visit().await;
        let credential = made(now, &exporter(&tls));
        let (status, head) = upgrade_on(tls, &token(), credential.as_deref(), &path).await;
        assert_eq!(status, 404, "{what}: {head}");
        assert!(head.contains(SERVER), "{what}: {head}");
    }
    // The credential that opened the first tunnel, on a fresh connection:
    // its exporter is another, and its signature is spent.
    let tls = rig.visit().await;
    let (status, head) = upgrade_on(tls, &token(), Some(&good), &path).await;
    assert_eq!(status, 404, "a replayed credential is refused: {head}");
    // A credential spent on its own connection is refused there too.
    let tls = rig.visit().await;
    let once = credential_for(&rig.cover, &exporter(&tls));
    let spent = wire::decode_wire(&once).unwrap();
    assert_eq!(rig.cover.admit(&spent, &exporter(&tls), now, Some(ROLE)), Ok(()));
    let (status, head) = upgrade_on(tls, &token(), Some(&once), &path).await;
    assert_eq!(status, 404, "a spent credential: {head}");
}

/// The client's side of the credential (`pod_relay::cover`, podssh's
/// `request_and_verify`): a token gets a credential on the authenticated
/// connection, which the client checks, and the upgrade on that same
/// connection opens the tunnel with it. A wrong token is the site's 404,
/// with no word of the token.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_client_s_credential_opens_the_upgrade_on_its_own_connection() {
    let rig = start("client", Tree::new("client")).await;
    let path = format!("/connect/127.0.0.1/{}", target().await);
    let mut tls = rig.visit().await;
    let token = token();
    let (credential, issuer) = pod_relay::cover::request_and_verify(&mut tls, &token, [9; 32], ROLE, now())
        .await
        .expect("the credential over the same chain");
    assert_eq!(issuer, rig.cover.issuer().pinned(), "the issuer key of the answer is the pinned one");
    assert_eq!((credential.name.as_str(), credential.subject_key), (ROLE, [9; 32]));
    let (status, head) = upgrade_on(tls, &token, Some(&wire::encode_wire(&credential)), &path).await;
    assert_eq!(status, 101, "{head}");
    let mut tls = rig.visit().await;
    let refused = pod_relay::cover::request_and_verify(&mut tls, "wrong-token-of-the-test", [9; 32], ROLE, now()).await;
    match refused {
        Err(pod_cover::delegate::DelegatedError::Refused { status: 404, body }) => {
            assert!(body.contains("<h1>Not here</h1>") && !body.contains("wrong-token"), "{body}");
        }
        other => panic!("{other:?}"),
    }
}

/// `pod_relay::cover::connect` (podssh-ws `connect_with_cover`): the
/// credential of the caller's key and the upgrade on one connection open a
/// session to the target. A wrong token gets the site's 404 as a refusal of
/// the credential, and no session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn connect_opens_a_session_with_the_credential_of_its_own_key() {
    let rig = start("connect", Tree::new("connect")).await;
    let config = pod_ws::WsClientConfig {
        endpoint: pod_ws::Endpoint {
            host: "127.0.0.1".into(),
            port: rig.port,
            path: format!("/connect/127.0.0.1/{}", target().await),
        },
        trust: pod_tls::Trust::caller(rig.client_config()).expect("no ALPN"),
        server_name: ROLE.into(),
        timeout: cover_rig::LIMIT,
        idle_timeout: Some(cover_rig::LIMIT),
        way: way(),
        limits: pod_ws::Limits::RELAY,
    };
    let session = pod_relay::cover::connect(&config, &token(), [9; 32]).await.expect("a covered session");
    let mut said = Vec::new();
    while !said.starts_with(b"SSH-2.0-") {
        let frame =
            tokio::time::timeout(cover_rig::LIMIT, session.read_frame()).await.expect("in time").expect("a frame");
        said.extend_from_slice(&frame.payload);
    }
    match pod_relay::cover::connect(&config, "wrong-token-of-the-test", [9; 32]).await {
        Err(pod_relay::cover::CoverError::Credential(pod_cover::delegate::DelegatedError::Refused {
            status: 404,
            body,
        })) => assert!(!body.contains("wrong-token"), "{body}"),
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("a session with a wrong token"),
    }
}

/// A direct way out with the TLS context of a test.
fn way() -> pod_ws::Way {
    let settings = pod_proxy::Settings::new("pod-relay-serve", pod_proxy::ProxyChoice::Direct);
    let dialer =
        std::sync::Arc::new(pod_proxy::Dialer::new(settings, std::sync::Arc::new(pod_proxy::resolve::System::new())));
    let provider = std::sync::Arc::new(pod_tls::crypto::ring_classical());
    let words = pod_tls::Settings::new(pod_tls::Words::new("pod-relay"));
    pod_ws::Way::new(std::sync::Arc::new(pod_tls::Context::new(provider, words)), dialer, "pod-relay-serve/test")
}
