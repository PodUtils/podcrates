use std::sync::Arc;

use pod_ws::frame::{OPCODE_BINARY, OPCODE_PING, Role, encode_slice};
use pod_ws::url::Stream as Road;
use pod_ws::{RelaySession, server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, DuplexStream};

use super::*;
use crate::testing::{Dir, Host, Road as Way, Served, client, login, settings, soon, until};
use crate::{Stream, Target};

/// A stream over a road in memory, whose clock a test moves, and the far end.
fn over(dir: &Dir, room: usize, stall: Duration) -> (Target, Stream, DuplexStream) {
    let (target, _) = client(dir, "127.0.0.1:9".parse().unwrap());
    let (near, far) = tokio::io::duplex(room);
    let session = RelaySession::new(Road::Carried(Box::new(near)), Vec::new(), None, stall);
    let session = session.with_limits(pod_ws::Limits { message: 1 << 20, frame: 1 << 20 });
    let stream = Stream::start(target.0.clone(), (Arc::new(session), None), false);
    (target, stream, far)
}

/// The target stands still for ten minutes while the server pings: the upload
/// waits, and each byte arrives.
#[tokio::test(start_paused = true)]
async fn a_target_that_stands_still_does_not_end_the_stream() {
    let dir = Dir::new("watch-still");
    let (_target, mut stream, mut far) = over(&dir, 4096, crate::target::STALL);
    let sent = vec![7; 200_000];
    stream.write_all(&sent).await.unwrap();
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_secs(20)).await;
        far.write_all(&encode_slice(true, OPCODE_PING, b"", Role::Server, [0; 4])).await.unwrap();
    }
    assert_eq!(stream.end().get(), None, "the server lives");
    let session = server::session(far, Vec::new(), None);
    let mut got = Vec::new();
    while got.len() < sent.len() {
        got.extend(session.read_frame().await.unwrap().payload);
    }
    assert!(got == sent);
}

/// A server that is silent is dead after its time, with a write that waits and
/// with none, and gets pings before. A caller that takes no bytes makes the
/// silence itself.
#[tokio::test(start_paused = true)]
async fn a_silent_server_ends_the_stream_within_its_time() {
    let dir = Dir::new("watch-silent");
    for bytes in [0, 200_000] {
        let (_target, mut stream, _far) = over(&dir, 4096, crate::target::STALL);
        stream.write_all(&vec![7; bytes]).await.unwrap();
        let start = Instant::now();
        let e = stream.read_u8().await.unwrap_err();
        let e = Error::of(&e).expect("an error of the crate");
        assert_eq!((e.word(), e.exit_code()), ("lost", 75), "{e}");
        assert!((60..=66).contains(&start.elapsed().as_secs()), "{bytes}: {:?}", start.elapsed());
    }

    let (_target, mut stream, mut far) = over(&dir, 4 << 20, crate::target::STALL);
    let message = encode_slice(true, OPCODE_BINARY, &vec![7; 600_000], Role::Server, [0; 4]);
    far.write_all(&message).await.unwrap();
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert_eq!(stream.end().get(), None, "nobody listened");
    stream.read_exact(&mut vec![0; 600_000]).await.unwrap();
    assert!(stream.read_u8().await.is_err());
}

/// A stream that is quiet both ways sends pings, and each pong is a sign of life.
/// The answer behind the first message is not forgotten among them.
#[tokio::test(start_paused = true)]
async fn a_quiet_stream_pings_and_lives() {
    let dir = Dir::new("watch-quiet");
    let (_target, mut stream, far) = over(&dir, 1 << 20, crate::target::STALL);
    stream.write_all(b"GET /").await.unwrap();
    let session = Arc::new(server::session(far, Vec::new(), None));
    let answers = session.clone();
    let reader = tokio::spawn(async move { while answers.read_frame().await.is_ok() {} });
    tokio::time::sleep(Duration::from_secs(3 * 3600)).await;
    assert_eq!(stream.end().get(), None);
    assert!(session.frames_received() > 500, "{}", session.frames_received());
    reader.abort();
    let _ = reader.await;
    drop(session);
    let e = stream.read_u8().await.unwrap_err();
    assert_eq!(Error::of(&e).unwrap().sent().known(), Some(true), "the first pong was hours ago");
}

/// The caller drops a stream whose target takes nothing: the connection ends
/// soon, and not with the stall.
#[tokio::test(start_paused = true)]
async fn a_dropped_stream_leaves_no_connection() {
    let dir = Dir::new("watch-dropped");
    let (_target, mut stream, mut far) = over(&dir, 4096, crate::target::STALL);
    stream.write_all(&vec![7; 200_000]).await.unwrap();
    let end = stream.end();
    drop(stream);
    let start = Instant::now();
    while end.get().is_none() {
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert!(start.elapsed() < Duration::from_secs(30), "the connection is still there");
    }
    // The road is closed.
    let mut rest = Vec::new();
    far.read_to_end(&mut rest).await.unwrap();
}

/// A write waits as long as the route says, and a server that sends text is not a
/// `podportal`.
#[tokio::test]
async fn a_write_that_waits_ends_with_the_time_of_the_route() {
    pod_testkit::need_loopback!();
    assert_eq!(crate::target::STALL, Duration::from_secs(900));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (dir, at) = (Dir::new("watch-stall"), listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut each = Vec::new();
        while let Ok((mut tcp, _)) = listener.accept().await {
            let bounds = pod_core::http1::Bounds::DEFAULT;
            let read = pod_proxy::http::request::read_request_within(&mut tcp, Vec::new(), bounds).await;
            let key = server::check_upgrade(&read.map_err(drop).unwrap().0).map_err(drop).unwrap();
            tcp.write_all(&server::switching_with(&key, &[])).await.unwrap();
            each.push(tcp);
        }
    });
    let (mut target, _) = client(&dir, at);
    Arc::get_mut(&mut target.0).unwrap().route.stall = Duration::from_millis(500);
    let mut stream = target.open().await.unwrap();
    // More than the buffers of the two sockets.
    let send = async { while stream.write_all(&[7; 1 << 16]).await.is_ok() {} };
    soon("the end of the write", send).await;
    let e = stream.end().get().unwrap().unwrap_err();
    assert!(e.word() == "lost" && e.to_string().contains("stalled"), "{e}");
}

/// Real servers: a road that carries nothing more is found with no end of TCP.
#[tokio::test]
async fn a_road_that_carries_nothing_ends_the_stream() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("watch-road"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let road = Way::to(served.at).await;
    let (mut target, _) = client(&dir, road.at);
    Arc::get_mut(&mut target.0).unwrap().route.idle = Some(Duration::from_secs(2));
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    tokio::time::sleep(Duration::from_secs(4)).await;
    assert_eq!(stream.end().get(), None, "the pings of the server are a sign of life");
    road.stop();
    until("the end", || stream.end().get().is_some()).await;
    assert!(stream.end().get().unwrap().unwrap_err().to_string().contains("silent"));
}
