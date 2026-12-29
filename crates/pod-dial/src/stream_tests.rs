use std::net::SocketAddr;

use pod_ws::server;
use tokio::io::AsyncReadExt as _;
use tokio::net::TcpListener;

use super::*;
use crate::Target;
use crate::testing::{BANNER, Dir, HELLO, Host, Served, Told, client, login, settings, soon, talk};

/// What a scripted server does at the first data of a connection that waited.
#[derive(Clone, Copy)]
enum Play {
    Close(u16, &'static str),
    /// The end of TCP, with no Close.
    Cut,
    /// No answer, no pong either.
    Mute,
}

/// A server that plays `play` on each connection ahead. Each other one gets the
/// banner after its first message, which it keeps.
async fn scripted(play: Play) -> (SocketAddr, Arc<Mutex<Vec<Vec<u8>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (at, first) = (listener.local_addr().unwrap(), Arc::new(Mutex::new(Vec::new())));
    let seen = first.clone();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            let seen = seen.clone();
            tokio::spawn(async move {
                let bounds = pod_core::http1::Bounds::DEFAULT;
                let read = pod_proxy::http::request::read_request_within(&mut tcp, Vec::new(), bounds).await;
                let (head, pending) = read.map_err(drop).unwrap();
                let key = server::check_upgrade(&head).map_err(drop).unwrap();
                let lazy = head.target.ends_with("?dial=lazy");
                let header: &[(&str, &str)] = if lazy { &[("X-Podportal-Dial", "lazy")] } else { &[] };
                tcp.write_all(&server::switching_with(&key, header)).await.unwrap();
                let session = server::session(tcp, pending, None);
                match play {
                    Play::Mute if lazy => std::future::pending::<()>().await,
                    _ if session.first_data().await.is_err() => return,
                    Play::Close(code, reason) if lazy => {
                        session.send_close(code, reason).await.unwrap();
                        // A socket that closes with unread bytes is reset, and the
                        // client could lose the Close: podportal reads them too.
                        while session.read_frame().await.is_ok_and(|frame| frame.opcode != OPCODE_CLOSE) {}
                        return;
                    }
                    Play::Cut if lazy => return,
                    _ => {}
                }
                let got = session.read_frame().await.unwrap().payload;
                seen.lock().unwrap().push(got);
                session.send_binary(BANNER).await.unwrap();
                while let Ok(frame) = session.read_frame().await {
                    if frame.opcode == OPCODE_CLOSE || session.send_binary(&frame.payload).await.is_err() {
                        return;
                    }
                }
            });
        }
    });
    (at, first)
}

/// A client of a scripted server, with a connection that waits.
async fn waiting(name: &str, play: Play) -> (Dir, Target, Told, crate::Held, Arc<Mutex<Vec<Vec<u8>>>>) {
    let dir = Dir::new(name);
    let (at, first) = scripted(play).await;
    let (target, told) = client(&dir, at);
    let held = target.hold();
    told.until(event::WAITING, 1).await;
    (dir, target, told, held, first)
}

/// Each Close that says that the target got nothing: the stream dials one time
/// more, and the target gets the same first bytes, one time.
#[tokio::test]
async fn a_close_before_the_first_byte_is_one_more_dial_with_the_same_bytes() {
    pod_testkit::need_loopback!();
    for (code, reason) in [(1001, "ahead_over"), (1013, "busy"), (1013, "owner_changed"), (1001, "the server stops")] {
        let (_dir, target, told, _held, first) = waiting("close", Play::Close(code, reason)).await;
        let mut stream = target.open().await.unwrap();
        assert_eq!(told.count(event::TAKEN), 1, "{reason}");
        login(&mut stream).await;
        assert_eq!(*first.lock().unwrap(), [HELLO], "{reason}");
        assert_eq!(told.count(event::AGAIN), 1, "{reason}: {}", told.text());
    }
}

/// With no word of the server, the target can have the bytes. An SSH client can
/// send its first ones again, and no other client can.
#[tokio::test]
async fn a_lost_connection_is_dialed_again_for_ssh_alone() {
    pod_testkit::need_loopback!();
    let (_dir, target, told, _held, first) = waiting("lost-ssh", Play::Cut).await;
    login(&mut target.open().await.unwrap()).await;
    assert_eq!((first.lock().unwrap().len(), told.count(event::AGAIN)), (1, 1));

    let (_dir, target, told, _held, first) = waiting("lost-other", Play::Cut).await;
    let mut stream = target.open().await.unwrap();
    stream.write_all(b"POST /pay HTTP/1.1\r\n").await.unwrap();
    let e = soon("the end", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.exit_code(), e.sent()), ("lost", 75, Sent::Unknown), "{e}");
    assert_eq!(stream.end().get(), Some(Err(e.clone())));
    assert_eq!((first.lock().unwrap().len(), told.count(event::AGAIN)), (0, 0));
}

/// A stream keeps 64 KiB. After more bytes than that, the Close is the end.
#[tokio::test]
async fn more_bytes_than_are_kept_have_no_second_dial() {
    pod_testkit::need_loopback!();
    let early = Early(Mutex::new(Some(Vec::new())));
    let over = || Ended::Closed(Some(1001), OVER.into());
    early.keep(&[1; KEPT - 1]);
    early.keep(&[2]);
    assert_eq!(early.again(&over()).map(|first| first.len()), Some(KEPT));
    let early = Early(Mutex::new(Some(Vec::new())));
    early.keep(&[1; KEPT]);
    early.keep(&[2]);
    early.keep(b"later");
    assert_eq!(early.again(&over()), None, "a part of the bytes is worse than none");

    let (_dir, target, told, _held, first) = waiting("many", Play::Close(1001, "ahead_over")).await;
    let mut stream = target.open().await.unwrap();
    let _ = stream.write_all(&vec![7; 3 * KEPT]).await;
    let e = soon("the end", stream.read_u8()).await.unwrap_err();
    // The Close can come before the bytes over the bound: then each is kept.
    match Error::of(&e) {
        Some(e) => {
            assert_eq!((e.word(), e.sent(), first.lock().unwrap().len()), ("closed", Sent::No, 0), "{e}");
        }
        None => assert_eq!(told.count(event::AGAIN), 1),
    }
}

/// A server that answers nothing on a connection that waited is dead.
#[tokio::test]
async fn a_mute_server_is_left_after_its_time() {
    pod_testkit::need_loopback!();
    let (_dir, target, told, _held, first) = waiting("mute", Play::Mute).await;
    let start = std::time::Instant::now();
    login(&mut target.open().await.unwrap()).await;
    assert!(start.elapsed() >= ANSWER, "{:?}", start.elapsed());
    assert_eq!((first.lock().unwrap().len(), told.count(event::AGAIN)), (1, 1));
}

/// Real servers: a connection that waited too long, and a hand-over to a new
/// server, both after a caller took the connection and before its first byte.
#[tokio::test]
async fn a_real_server_ends_the_wait_and_the_login_goes_on() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("real-over"), Host::new().await);
    let short = pod_portal::Settings { ahead_life: Duration::from_millis(400), ..settings(host.at) };
    let served = Served::new(short).await;
    let (target, told) = client(&dir, served.at);
    let held = target.hold();
    told.until(event::WAITING, 1).await;
    let mut stream = target.open().await.unwrap();
    drop(held);
    told.until(event::AGAIN, 1).await;
    assert!(told.text().contains("ahead_over"), "{}", told.text());
    login(&mut stream).await;

    let held = target.hold();
    told.until(event::WAITING, 2).await;
    let mut stream = target.open().await.unwrap();
    drop(held);
    let served = served.replaced(settings(host.at)).await;
    told.until(event::AGAIN, 2).await;
    login(&mut stream).await;
    assert_eq!((host.logins(), served.portal.status().open), (2, 1));
}

/// A full server refuses the first byte with `busy`, and the second dial too:
/// the reader gets the word and the exit code.
#[tokio::test]
async fn a_full_server_is_the_word_busy() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("busy"), Host::new().await);
    let served = Served::new(pod_portal::Settings { max_connections: 1, ..settings(host.at) }).await;
    let (target, told) = client(&dir, served.at);
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    let _full = target.dial().await.unwrap();
    let mut stream = target.open().await.unwrap();
    stream.write_all(HELLO).await.unwrap();
    let e = soon("the refusal", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.exit_code(), told.count(event::AGAIN)), ("busy", 75, 1), "{e}");
    assert_eq!(e.sent().known(), Some(false), "both refusals came before the target");
    assert_eq!(target.dial().await.unwrap_err().word(), "busy");
}

/// The end of each side, with each byte before it.
#[tokio::test]
async fn an_end_of_one_side_keeps_the_bytes_before_it() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("ends"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let (target, _) = client(&dir, served.at);
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    let sent: Vec<u8> = (0..3_000_000u32).map(|n| n as u8).collect();
    let (mut read, mut write) = tokio::io::split(stream);
    let send = async {
        write.write_all(&sent).await.unwrap();
        write.shutdown().await.unwrap();
    };
    let mut got = Vec::new();
    let (_, read) = soon("the echo", async { tokio::join!(send, read.read_to_end(&mut got)) }).await;
    read.unwrap();
    assert!(got == sent, "{} of {} bytes", got.len(), sent.len());
    // A stream that is dropped frees its slot.
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    drop(stream);
    crate::testing::until("a free slot", || served.portal.status().open == 0).await;
}

/// The first bytes are kept for a connection that waited alone: a direct one
/// has its target already.
#[tokio::test]
async fn a_direct_connection_has_no_second_dial() {
    pod_testkit::need_loopback!();
    let (dir, host) = (Dir::new("direct"), Host::new().await);
    let served = Served::new(settings(host.at)).await;
    let road = crate::testing::Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    let mut stream = target.open().await.unwrap();
    talk({
        stream.write_all(HELLO).await.unwrap();
        &mut stream
    })
    .await;
    road.cut();
    let e = soon("the end", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.sent().known()), ("lost", Some(true)), "the target has the bytes: {e}");
    assert_eq!((told.count(event::DIALED), told.count(event::AGAIN)), (1, 0));
}

/// What an error says of the bytes of the caller: no byte given, bytes given
/// with no word of the server, and a target that got them and is silent.
#[tokio::test]
async fn an_error_says_whether_the_target_got_a_byte() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dir = Dir::new("sent");
    let served = Served::new(settings(listener.local_addr().unwrap())).await;
    let road = crate::testing::Road::to(served.at).await;
    let (target, _) = client(&dir, road.at);
    for (bytes, stopped, want) in [
        (&b""[..], false, Sent::No),
        (b"GET / HTTP/1.1\r\n", false, Sent::Yes),
        (b"GET / HTTP/1.1\r\n", true, Sent::Unknown),
    ] {
        let mut stream = target.open().await.unwrap();
        let (mut silent, _) = soon("the connection of the target", listener.accept()).await.unwrap();
        if stopped {
            road.stop();
        }
        stream.write_all(bytes).await.unwrap();
        if want == Sent::Yes {
            soon("the bytes", silent.read_exact(&mut vec![0; bytes.len()])).await.unwrap();
        }
        // The word of the server comes back, or never.
        tokio::time::sleep(Duration::from_millis(300)).await;
        road.cut();
        let e = soon("the end", stream.read_u8()).await.unwrap_err();
        assert_eq!(Error::of(&e).unwrap().sent(), want, "{bytes:?} {stopped}");
    }
}
