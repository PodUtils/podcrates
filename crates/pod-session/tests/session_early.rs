//! The first bytes of a session, which go with its `OPEN` (T-4658): the far
//! end's application gets them once and first, also when the link was lost
//! before they came; a far end that refuses gives them to nobody; and a far
//! end with no layer gets them as they are.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_session::client::{self, ClientError, Found};
use pod_session::early::EARLY_DATA;
use pod_session::held::{self, Held};
use pod_session::keep::Keeper;
use pod_session::record::HEADER;
use pod_session::resume::{self, Next};
use pod_session::{Ask, HandshakeError, OsEntropy, RefuseCode, Role, Sessions, Settings, far};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream, ReadHalf, WriteHalf, duplex};
use tokio::sync::mpsc;

const PIPE: usize = 256 * 1024;
const LIMIT: Duration = Duration::from_secs(20);
const FIRST: &[u8] = b"SSH-2.0-client\r\n";

/// The next whole record, its head included.
async fn record(from: &mut ReadHalf<DuplexStream>) -> Vec<u8> {
    let mut head = [0u8; HEADER];
    from.read_exact(&mut head).await.unwrap();
    let mut body = vec![0u8; u32::from_be_bytes(head[1..].try_into().unwrap()) as usize];
    from.read_exact(&mut body).await.unwrap();
    [&head[..], &body].concat()
}

async fn pass(from: &mut ReadHalf<DuplexStream>, to: &mut WriteHalf<DuplexStream>) {
    let record = record(from).await;
    to.write_all(&record).await.unwrap();
}

/// A road that ends the first link once the `ACCEPT` passed, and drops what
/// came behind the `OPEN`; it gives each other link as it is.
fn road(links: mpsc::UnboundedSender<DuplexStream>, lossy: bool) -> DuplexStream {
    let ((client, near), (relay, far)) = (duplex(PIPE), duplex(PIPE));
    links.send(far).unwrap();
    tokio::spawn(async move {
        let ((mut near_r, mut near_w), (mut far_r, mut far_w)) = (tokio::io::split(near), tokio::io::split(relay));
        if lossy {
            pass(&mut far_r, &mut near_w).await;
            pass(&mut near_r, &mut far_w).await;
            let behind = record(&mut near_r).await;
            assert!(behind.ends_with(FIRST), "the first bytes come behind the OPEN");
            pass(&mut far_r, &mut near_w).await;
            return;
        }
        let up = tokio::io::copy(&mut near_r, &mut far_w);
        let down = tokio::io::copy(&mut far_r, &mut near_w);
        let _ = tokio::join!(up, down);
    });
    client
}

/// A far end whose new targets go to the receiver.
fn far_end() -> (mpsc::UnboundedSender<DuplexStream>, mpsc::UnboundedReceiver<DuplexStream>) {
    let (links_tx, mut links) = mpsc::unbounded_channel::<DuplexStream>();
    let (targets_tx, targets) = mpsc::unbounded_channel();
    let keeper = Arc::new(Keeper::new(Duration::from_secs(60)));
    tokio::spawn(async move {
        while let Some(link) = links.recv().await {
            let (keeper, targets) = (keeper.clone(), targets_tx.clone());
            tokio::spawn(async move {
                let open = || async move {
                    let (target, app) = duplex(PIPE);
                    targets.send(app).map(|()| target).map_err(|_| "the test ended".to_string())
                };
                far::serve(link, Role::NODE, Settings::default(), &keeper, 64 << 20, open).await;
            });
        }
    });
    (links_tx, targets)
}

/// The target gets the first bytes, then the application's, each once, on
/// the first link and after the loss of a link that did not give them.
#[tokio::test(start_paused = true)]
async fn the_first_bytes_reach_the_target_once_and_first() {
    for lossy in [false, true] {
        let (links, mut targets) = far_end();
        let first = road(links.clone(), lossy);
        let settings = Settings::default();
        let client = client::start_early(first, settings, &mut OsEntropy, FIRST).await.unwrap();
        let (mut user, app) = duplex(PIPE);
        let connect = move |_: &pod_session::Ended| {
            let link = road(links.clone(), false);
            async move { Next::Link(link) }
        };
        tokio::spawn(resume::run(client, app, connect, |_| {}, Box::leak(Box::new(OsEntropy))));
        user.write_all(b"then the rest").await.unwrap();
        let mut target = tokio::time::timeout(LIMIT, targets.recv()).await.unwrap().unwrap();
        let mut got = vec![0u8; FIRST.len() + 13];
        tokio::time::timeout(LIMIT, target.read_exact(&mut got)).await.unwrap().unwrap();
        assert_eq!(got, [FIRST, b"then the rest"].concat(), "with a loss: {lossy}");
        target.write_all(b"the answer").await.unwrap();
        let mut answer = [0u8; 10];
        tokio::time::timeout(LIMIT, user.read_exact(&mut answer)).await.unwrap().unwrap();
        assert_eq!(&answer, b"the answer");
        user.shutdown().await.unwrap();
        let mut rest = Vec::new();
        tokio::time::timeout(LIMIT, target.read_to_end(&mut rest)).await.unwrap().unwrap();
        assert!(rest.is_empty(), "bytes came twice: {rest:?}");
        assert!(targets.try_recv().is_err(), "one session, one target");
    }
}

/// A far end with no room refuses the session in the handshake: the client
/// hears why, and its first bytes go to nobody.
#[tokio::test(start_paused = true)]
async fn a_far_end_with_no_room_drops_the_first_bytes() {
    let (link, far_link) = duplex(PIPE);
    let far = tokio::spawn(async move {
        let sessions = Mutex::new(Sessions::new());
        let full = |_: &pod_session::SessionId| Err("no room here".to_string());
        let settings = Settings::default();
        far::accept_with_room(far_link, Role::NODE, settings, &sessions, &mut OsEntropy, Some(&full)).await.is_err()
    });
    let started = client::start_early(link, Settings::default(), &mut OsEntropy, FIRST).await;
    let Err(ClientError::Handshake(HandshakeError::Refused { code, reason })) = started else {
        panic!("the far end has no room")
    };
    assert_eq!((code, reason.as_str()), (RefuseCode::BUSY, "no room here"));
    assert!(tokio::time::timeout(LIMIT, far).await.unwrap().unwrap(), "the far end took the session");
}

/// More first bytes than the bound, and first bytes of a resume, are the
/// caller's error, and no byte goes out for them.
#[tokio::test(start_paused = true)]
async fn too_many_first_bytes_are_refused_here() {
    let session = Settings::default();
    let small = Settings { replay_capacity: 8, ..session };
    let resumes = || Ask::Resume {
        id: pod_session::SessionId([1; 16]),
        secret: pod_session::Secret::from_bytes([2; 32]),
        received: 0,
    };
    let rows = [
        (Ask::New, session, vec![0; EARLY_DATA + 1]),
        (Ask::New, small, FIRST.to_vec()),
        (resumes(), session, FIRST.to_vec()),
    ];
    for (ask, settings, first) in rows {
        let (links, _targets) = far_end();
        let greeted = client::greeted(road(links, false)).await.unwrap();
        match greeted.start_early(ask, settings, &mut OsEntropy, &first).await {
            Err(ClientError::Io(e)) => assert_eq!(e.kind(), std::io::ErrorKind::InvalidInput, "{e}"),
            Err(e) => panic!("another error: {e}"),
            Ok(_) => panic!("the session took {} bytes", first.len()),
        }
    }
}

/// A held link whose replay buffer is smaller than what its application has at
/// the start: the session starts with what the buffer keeps.
#[tokio::test(start_paused = true)]
async fn a_small_replay_buffer_takes_a_part_of_the_first_bytes() {
    let (links, mut targets) = far_end();
    let (mut user, app) = duplex(PIPE);
    user.write_all(FIRST).await.unwrap();
    let held = Held { settings: Settings { replay_capacity: 8, ..Held::settings() }, ..Held::default() };
    let dial = move || std::future::ready(Ok(road(links.clone(), false)));
    let run = tokio::spawn(async move { held::run(&held, dial, app, |_| {}).await });
    let Ok(Some(mut target)) = tokio::time::timeout(LIMIT, targets.recv()).await else {
        panic!("the session did not start: {:?}", run.await)
    };
    let mut got = vec![0u8; FIRST.len()];
    tokio::time::timeout(LIMIT, target.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(got, FIRST);
}

/// A far end with no layer gets the first bytes as they are, before the
/// application's.
#[tokio::test(start_paused = true)]
async fn a_far_end_with_no_layer_gets_the_first_bytes_first() {
    let (link, mut server) = duplex(PIPE);
    server.write_all(b"SSH-2.0-server\r\n").await.unwrap();
    let client = client::start_early(link, Settings::default(), &mut OsEntropy, FIRST).await.unwrap();
    assert_eq!(client.found(), &Found::Plain { first: Some(b'S') });
    let (mut user, app) = duplex(PIPE);
    tokio::spawn(client.run(app));
    user.write_all(b"then the rest").await.unwrap();
    let mut got = vec![0u8; FIRST.len() + 13];
    tokio::time::timeout(LIMIT, server.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(got, [FIRST, b"then the rest"].concat());
    let mut line = [0u8; 16];
    user.read_exact(&mut line).await.unwrap();
    assert_eq!(&line, b"SSH-2.0-server\r\n");
}
