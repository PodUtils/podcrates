//! The failures of the cleartext road are attempts of the failure that
//! `open` returns: a `Tried` of the road `Cleartext`, with the error of the
//! step as a type, so that its class comes from the type and `lines_unsaid`
//! names the host once. The stand-in mints a token of one session, then
//! answers the upgrade with a refusal.

use std::time::{SystemTime, UNIX_EPOCH};

use pod_core::Class;
use pod_relay::open::{Failure, OpenError, Road, Tried};
use pod_relay::{Relay, cleartext};
use pod_ws::ConnectError;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod support;

const TOKEN: &str = "testonly-good-token-0001";

fn answer(status: u16, body: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status} X\r\nContent-Length: {}\r\n\r\n{body}", body.len()).into_bytes()
}

/// A relay in cleartext: a token of one session, then `status` with `body`
/// for the upgrade; a `mint` of 503 refuses the mint instead.
async fn relay(mint: u16, status: u16, body: &'static str) -> Relay {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let Ok((head, body_read)) = pod_proxy::http::request::read_request(&mut tcp, Vec::new()).await else {
                    return;
                };
                // The body too: a close with unread bytes resets the
                // connection, and Windows then drops the reply that the
                // client did not read yet.
                let length: usize = head.header("Content-Length").and_then(|n| n.parse().ok()).unwrap_or(0);
                let mut rest = vec![0u8; length.saturating_sub(body_read.len())];
                if tcp.read_exact(&mut rest).await.is_err() {
                    return;
                }
                let reply = if head.method == "POST" && mint == 200 {
                    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as i64;
                    answer(200, &format!("{{\"token\":\"{TOKEN}\",\"expires\":{},\"once\":true}}", now + 120_000))
                } else if head.method == "POST" {
                    answer(mint, "")
                } else {
                    answer(status, body)
                };
                let _ = tcp.write_all(&reply).await;
            });
        }
    });
    Relay { host: "127.0.0.1".into(), port }
}

/// The failure of a run whose TLS road failed at `host` and whose cleartext
/// road failed at it too.
async fn run(relay: Relay) -> (Failure, Vec<String>) {
    let ctx = support::context();
    let tls = Tried::unnoted(
        relay.host.clone(),
        OpenError::Connect {
            error: ConnectError::Tls("invalid peer certificate: UnknownIssuer".into()),
            origin: pod_relay::token::Origin::Minted,
        },
    );
    let mut notes = Vec::new();
    let (session, failed) = cleartext::over(
        &ctx,
        vec![(relay, "a certificate that no trusted CA signed".into())],
        "/connect/target.test/22",
        &mut |n: &str| notes.push(n.to_string()),
    )
    .await;
    assert!(session.is_none());
    let mut attempts = vec![tls];
    attempts.extend(failed);
    (Failure { attempts }, notes)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refused_upgrade_is_a_tried_of_the_cleartext_road_with_its_class() {
    pod_testkit::need_loopback!();
    let (failure, notes) = run(relay(200, 502, "relay: cannot reach target.test:22: Connection refused").await).await;
    let [tls, clear] = &failure.attempts[..] else { panic!("{failure:?}") };
    assert_eq!((tls.road, tls.noted), (Road::Tls, false));
    assert_eq!((clear.road, clear.noted), (Road::Cleartext, true));
    let OpenError::Connect { error: ConnectError::Refused { status: 502, body, .. }, .. } = &clear.error else {
        panic!("{clear:?}")
    };
    assert!(body.contains("Connection refused"), "{body}");
    assert_eq!(pod_core::Failure::from(&failure).class, Class::Unavailable);
    // The note said the line of the cleartext attempt: the TLS line stays.
    assert!(notes.iter().any(|n| n.contains("in cleartext: ")), "{notes:?}");
    let host = "127.0.0.1";
    let said = failure.lines("target.test:22");
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(said[1].starts_with(&format!("{host} in cleartext: the relay could not reach target.test:22")), "{said:?}");
    let unsaid = failure.lines_unsaid("target.test:22");
    assert_eq!(unsaid.iter().filter(|l| l.contains("in cleartext")).count(), 0, "{unsaid:?}");
    assert_eq!(unsaid.len(), 1, "{unsaid:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_policy_refusal_and_a_refused_mint_class_by_type() {
    pod_testkit::need_loopback!();
    let (failure, _) = run(relay(200, 403, "forward: target.test:22 not in the ALLOW list").await).await;
    let OpenError::Connect { error, .. } = failure.last() else { panic!("{failure:?}") };
    assert!(pod_relay::open::is_policy_refusal(match error {
        ConnectError::Refused { body, .. } => body,
        other => panic!("{other:?}"),
    }));
    assert_eq!(failure.attempts[1].road, Road::Cleartext);
    assert_eq!(pod_core::Failure::from(&failure).class, Class::Refused, "the class of the ConnectError");
    let (failure, _) = run(relay(503, 0, "").await).await;
    assert!(matches!(failure.last(), OpenError::Mint(cleartext::MintError::NotIssued)), "{failure:?}");
    assert_eq!(pod_core::Failure::from(&failure).class, Class::Unsupported);
}

/// A run with no cleartext road has no attempt of it.
#[tokio::test]
async fn no_cleartext_road_no_cleartext_tried() {
    let ctx = support::context();
    let (session, failed) = cleartext::over(&ctx, Vec::new(), "/connect/t/22", &mut |_: &str| {}).await;
    assert!(session.is_none() && failed.is_empty());
}
