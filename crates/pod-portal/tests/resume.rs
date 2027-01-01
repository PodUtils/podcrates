//! A session that outlives its WebSocket, with a client of the layer that a test
//! writes itself: who can take a session, what a resume needs, and the log.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::{Served, UPGRADE, ask, echo, good, limit, settings, soon};
use pod_portal::Settings;
use pod_session::client::{self, Client, ClientError};
use pod_session::ws_link::Link;
use pod_session::{Ask, End, HandshakeError, OsEntropy, RefuseCode, Secret, SessionId};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// A server that keeps a session for some minutes.
async fn keeping() -> Served {
    let settings = settings(&[format!("vm={}", echo("hello").await), format!("host={}", echo("other").await)]);
    Served::new(Settings { resume: Duration::from_secs(600), ..settings }).await
}

/// The handshake for `asks` on a new WebSocket of `path`.
async fn shaken(served: &Served, path: &str, asks: Ask) -> Result<Client<Link>, ClientError> {
    let session = ask(served.at, path, &good()).await.expect("an upgrade");
    let link = Link::start_shared(Arc::new(session), Vec::new(), "the server");
    let settings = pod_session::Settings { require_layer: true, ..pod_session::Settings::default() };
    soon("the handshake", client::start(link, asks, settings, &mut OsEntropy)).await
}

/// The id and the secret of a new session, whose WebSocket is lost.
async fn lost(served: &Served) -> (SessionId, [u8; 32]) {
    let client = shaken(served, "/ws/vm?session=new", Ask::New).await.unwrap();
    let established = client.established().expect("a session");
    let known = (established.id, *established.secret.bytes());
    assert!(!established.resumed);
    assert_eq!(established.peer_deadline, Some(Duration::from_secs(600)));
    drop(client);
    served.until("the client is away", |status| status.away == 1).await;
    known
}

fn resume(id: SessionId, secret: [u8; 32]) -> Ask {
    Ask::Resume { id, secret: Secret::from_bytes(secret), received: 0 }
}

/// Only the client that has the secret takes a session, and a good token alone is
/// not enough. A client with another secret does not disturb the session.
#[tokio::test]
async fn a_session_is_taken_by_its_secret_alone() {
    pod_testkit::need_loopback!();
    let served = keeping().await;
    let (id, secret) = lost(&served).await;
    let mut other = secret;
    other[0] ^= 1;
    let refused = shaken(&served, "/ws/vm?session=resume", resume(id, other)).await.map(drop).unwrap_err();
    let bad = matches!(&refused, ClientError::Handshake(HandshakeError::Refused { code: RefuseCode::BAD_PROOF, .. }));
    assert!(bad, "{refused}");
    assert_eq!((served.portal.status().away, served.portal.status().open), (1, 1));

    let client = shaken(&served, "/ws/vm?session=resume", resume(id, secret)).await.unwrap();
    assert!(client.established().is_some_and(|established| established.resumed));
    // The banner that the target sent before the loss comes now.
    let (mut near, app) = tokio::io::duplex(1 << 16);
    let run = tokio::spawn(client.run(app));
    let mut got = [0; 5];
    soon("the banner", near.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"hello");
    near.write_all(b"key").await.unwrap();
    soon("the echo", near.read_exact(&mut got[..3])).await.unwrap();
    assert_eq!(&got[..3], b"key");
    drop(near);
    soon("the end", run).await.unwrap();
    served.until("a free slot", |status| status.open == 0 && status.away == 0).await;
    soon("the last line", async {
        while !served.log().contains("portal.close") {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let log = served.log();
    for event in ["portal.open", "portal.away", "portal.back", "portal.close"] {
        assert_eq!(log.matches(event).count(), 1, "{event}: {log}");
    }
    assert!(log.contains("bytes_in=3") && log.contains("bytes_out=8"), "each byte counts one time: {log}");
}

/// A resume of a session that nobody knows, and a new session where a resume was
/// asked for, are refused and take no slot. Each WebSocket needs the token.
#[tokio::test]
async fn a_resume_needs_a_session_and_the_token() {
    pod_testkit::need_loopback!();
    let served = keeping().await;
    let (_, secret) = lost(&served).await;
    let unknown = resume(SessionId([7; 16]), secret);
    let refused = shaken(&served, "/ws/vm?session=resume", unknown).await.map(drop).unwrap_err();
    let wanted = RefuseCode::UNKNOWN_SESSION;
    assert!(matches!(&refused, ClientError::Handshake(HandshakeError::Refused { code, .. }) if *code == wanted));
    let refused = shaken(&served, "/ws/vm?session=resume", Ask::New).await.map(drop).unwrap_err();
    let wanted = RefuseCode::BUSY;
    assert!(matches!(&refused, ClientError::Handshake(HandshakeError::Refused { code, .. }) if *code == wanted));
    assert_eq!((served.portal.status().open, served.portal.status().opened_total), (1, 1));
    let answer = ask(served.at, "/ws/vm?session=resume", UPGRADE).await.map(drop).unwrap_err();
    assert_eq!((answer.status, answer.code()), (403, "forbidden"));
}

/// A client that does not ask has a plain connection at a server that keeps
/// sessions, and one that asks has one at a server that does not.
#[tokio::test]
async fn a_plain_connection_is_as_before() {
    pod_testkit::need_loopback!();
    let served = keeping().await;
    let plain = Served::new(settings(&[format!("vm={}", echo("hello").await)])).await;
    for (at, path) in [(served.at, "/ws/vm"), (plain.at, "/ws/vm?session=new"), (plain.at, "/ws?session=resume")] {
        let client = ask(at, path, &good()).await.unwrap();
        assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello", "{path}");
        client.send_close(1000, "").await.unwrap();
    }
    served.until("a free slot", |status| status.open == 0).await;
    plain.until("a free slot", |status| status.open == 0).await;
    assert_eq!((served.portal.status().away, plain.portal.status().resume_seconds), (0, 0));
}

/// A new server takes the listener between the 101 and the handshake: the session
/// still opens at the old one, and has its time.
#[tokio::test]
async fn a_hand_over_lets_a_session_open() {
    pod_testkit::need_loopback!();
    let settings = settings(&[format!("vm={}", echo("hello").await)]);
    let (resume, drain) = (Duration::from_secs(600), Duration::from_secs(600));
    let served = Served::new(Settings { resume, drain, ..settings }).await;
    let session = ask(served.at, "/ws/vm?session=new", &good()).await.unwrap();
    let portal = served.portal.clone();
    let old = tokio::spawn(async move { portal.hand_over().await });
    served.until("the hand-over", |status| status.draining).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let link = Link::start_shared(Arc::new(session), Vec::new(), "the server");
    let settings = pod_session::Settings { require_layer: true, ..pod_session::Settings::default() };
    let client = soon("the handshake", client::start(link, Ask::New, settings, &mut OsEntropy)).await.unwrap();
    let (mut near, app) = tokio::io::duplex(1 << 16);
    let run = tokio::spawn(client.run(app));
    let mut got = [0; 5];
    soon("the banner", near.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"hello");
    drop(near);
    soon("the end", run).await.unwrap();
    assert!(soon("the end of the old server", old).await.unwrap());
}

/// Clients that ask for a resume and say nothing more hold no slot, and at most 64
/// of them wait.
#[tokio::test]
async fn resumes_that_prove_nothing_have_places_of_their_own() {
    pod_testkit::need_loopback!();
    let served = keeping().await;
    let mut held = Vec::new();
    for _ in 0..64 {
        held.push(ask(served.at, "/ws/vm?session=resume", &good()).await.unwrap());
    }
    let answer = ask(served.at, "/ws/vm?session=resume", &good()).await.map(drop).unwrap_err();
    assert_eq!((answer.status, answer.code()), (429, "busy"));
    let client = ask(served.at, "/ws/vm", &good()).await.expect("a slot is free");
    assert_eq!(served.portal.status().open, 1);
    drop((client, held));
    let again = async {
        while ask(served.at, "/ws/vm?session=resume", &good()).await.is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(limit(), again).await.expect("the places come back");
}

/// The sessions of clients that left keep no login out, and a client that comes
/// back to a full server has its session. With one more away than the limit, the
/// one that is away the longest ends.
#[tokio::test]
async fn a_session_that_waits_for_its_client_keeps_no_login_out() {
    pod_testkit::need_loopback!();
    let settings = settings(&[format!("vm={}", echo("hello").await)]);
    let served = Served::new(Settings { resume: Duration::from_secs(600), max_connections: 2, ..settings }).await;
    let first = lost(&served).await;
    let second = shaken(&served, "/ws/vm?session=new", Ask::New).await.unwrap();
    let known = second.established().map(|e| (e.id, *e.secret.bytes())).expect("a session");
    drop(second);
    served.until("two are away", |status| status.away == 2).await;

    let here = [
        shaken(&served, "/ws/vm?session=new", Ask::New).await.expect("a login beside two that wait"),
        shaken(&served, "/ws/vm?session=new", Ask::New).await.expect("one more"),
    ];
    assert_eq!((served.portal.status().open, served.portal.status().away), (4, 2));
    let answer = ask(served.at, "/ws/vm?session=new", &good()).await.map(drop).unwrap_err();
    assert_eq!((answer.status, answer.code()), (429, "busy"), "the limit holds for those who are here");

    let back = shaken(&served, "/ws/vm?session=resume", resume(known.0, known.1)).await.expect("a full server");
    served.until("one is away", |status| status.away == 1).await;
    drop(back);
    served.until("two are away again", |status| status.away == 2).await;
    drop(here);
    served.until("the longest ones ended", |status| (status.open, status.away) == (2, 2)).await;
    // The id of a session that ended stays: its client hears why in the last word.
    let gone = shaken(&served, "/ws/vm?session=resume", resume(first.0, first.1)).await.expect("the id is known");
    let (_near, app) = tokio::io::duplex(64);
    let client::Outcome::Layer(ended) = soon("the last word", gone.run(app)).await else { panic!("no layer") };
    assert!(matches!(&ended.end, End::Closed(why) if why == "away_full"), "{:?}", ended.end);
}
