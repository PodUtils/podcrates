use std::net::SocketAddr;

use pod_portal::Settings as Server;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpListener;

use super::*;
use crate::stream::Stream;
use crate::testing::{Dir, HELLO, Host, Road, Served, Told, client, login, settings as server, soon, talk, until};
use crate::{Sent, Target};

/// A server that keeps a session for `time`, behind a road that a test cuts.
pub(super) async fn keeping(name: &str, vm: SocketAddr, time: Duration) -> (Dir, Served, Road, Target, Told) {
    let dir = Dir::new(name);
    let served = Served::new(Server { resume: time, ..server(vm) }).await;
    let road = Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    (dir, served, road, target, told)
}

const MINUTES: Duration = Duration::from_secs(600);

fn away(served: &Served) -> usize {
    served.portal.status().away
}

/// The byte at `at` of a stream that has no period of a power of two.
pub(super) fn byte(at: usize) -> u8 {
    (at % 251) as u8 ^ (at >> 16) as u8
}

/// `bytes` each way over one stream, cut each time that a part went.
async fn both_ways(bytes: usize, cuts: usize, cut_for: Duration) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vm = listener.local_addr().unwrap();
    let (_dir, served, road, target, told) = keeping(&format!("session-bulk-{cuts}"), vm, MINUTES).await;
    let send = move |mut to: Box<dyn tokio::io::AsyncWrite + Send + Unpin>| async move {
        let mut at = 0;
        while at < bytes {
            let part: Vec<u8> = (at..(at + 50_000).min(bytes)).map(byte).collect();
            to.write_all(&part).await.unwrap();
            at += part.len();
            // Slow enough that each cut comes in the middle.
            tokio::time::sleep(Duration::from_millis(3)).await;
        }
        to.shutdown().await.unwrap();
    };
    let count = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = count.clone();
    let receive = move |mut from: Box<dyn tokio::io::AsyncRead + Send + Unpin>| {
        let seen = seen.clone();
        async move {
            let (mut at, mut part) = (0, vec![0; 1 << 16]);
            loop {
                let n = from.read(&mut part).await.unwrap();
                if n == 0 {
                    return at;
                }
                let good = part[..n].iter().enumerate().all(|(i, got)| *got == byte(at + i));
                assert!(good, "another byte after {at}");
                at += n;
                seen.fetch_add(n, Ordering::SeqCst);
            }
        }
    };
    let stream = target.open().await.unwrap();
    let (tcp, _) = soon("the target", listener.accept()).await.unwrap();
    let (near_read, near_write) = tokio::io::split(stream);
    let (far_read, far_write) = tcp.into_split();
    let near = tokio::spawn(receive.clone()(Box::new(near_read)));
    let far = tokio::spawn(receive(Box::new(far_read)));
    let sends = [tokio::spawn(send(Box::new(near_write))), tokio::spawn(send(Box::new(far_write)))];
    for cut in 1..=cuts {
        until("a part of the bytes", || count.load(Ordering::SeqCst) >= 2 * bytes * cut / (cuts + 1)).await;
        road.block();
        until("the client is away", || away(&served) == 1).await;
        tokio::time::sleep(cut_for).await;
        assert_eq!(served.portal.status().open, 1, "the session keeps its slot");
        road.open();
        told.until(event::BACK, cut).await;
    }
    let limit = pod_testkit::host::scaled(Duration::from_secs(120));
    let got = tokio::time::timeout(limit, async { (near.await.unwrap(), far.await.unwrap()) }).await;
    assert_eq!(got.expect("in time"), (bytes, bytes), "{}", told.text());
    for sent in sends {
        sent.await.unwrap();
    }
    until("a free slot", || served.portal.status().open == 0).await;
}

/// Some cuts in the middle of 8 MiB each way: each byte, and the end of each
/// direction.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cuts_in_the_middle_lose_no_byte() {
    pod_testkit::need_loopback!();
    both_ways(8 << 20, 3, Duration::from_millis(300)).await;
}

/// The mark of the entry: a cut of 45 s in the middle of 64 MiB each way.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "takes a minute"]
async fn a_cut_of_45_s_in_64_mib_each_way_loses_no_byte() {
    pod_testkit::need_loopback!();
    both_ways(64 << 20, 1, Duration::from_secs(45)).await;
}

/// A login over a session, one that waited ahead too, goes on after a cut, and the
/// target sees one connection.
#[tokio::test]
async fn a_login_goes_on_after_a_cut() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let (_dir, served, road, target, told) = keeping("session-login", host.at, MINUTES).await;
    let held = target.hold();
    told.until(event::WAITING, 1).await;
    assert_eq!((served.portal.status().ahead, host.logins()), (1, 0), "nothing is dialed yet");
    let mut waited = target.open().await.unwrap();
    drop(held);
    login(&mut waited).await;
    let mut now = target.dial().await.unwrap();
    login(&mut now).await;
    until("no place ahead", || served.portal.status().ahead == 0).await;
    road.cut();
    told.until(event::BACK, 2).await;
    for stream in [&mut waited, &mut now] {
        echo(stream).await;
    }
    assert_eq!((host.logins(), served.portal.status().open, away(&served)), (2, 2, 0));
    // The drop of a caller ends the session: nothing waits for it.
    drop((waited, now));
    until("free slots", || served.portal.status().open == 0).await;
}

async fn echo(stream: &mut Stream) {
    stream.write_all(b"again").await.unwrap();
    let mut got = [0; 5];
    soon("the echo", stream.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"again");
}

/// A caller that is gone, with a target that never ends: the session ends at the
/// server at once. One that ended its side before keeps nobody dialing.
#[tokio::test]
async fn a_dropped_session_ends_though_its_target_does_not() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vm = listener.local_addr().unwrap();
    let (_dir, served, road, target, told) = keeping("session-dropped", vm, MINUTES).await;
    let mut stream = target.open().await.unwrap();
    stream.write_all(b"bytes").await.unwrap();
    let (_silent, _) = soon("the target", listener.accept()).await.unwrap();
    drop(stream);
    until("a free slot", || served.portal.status().open == 0).await;

    let mut layer = target.0.dial(Asks::Now).await.unwrap().layer.expect("the server keeps a session");
    let (mut silent, _) = soon("the target", listener.accept()).await.unwrap();
    // The first bytes go before the answer to the opening: a byte of the target
    // says that both ends have the session.
    silent.write_all(b"b").await.unwrap();
    soon("the open session", layer.pipe.read_u8()).await.unwrap();
    layer.pipe.shutdown().await.unwrap();
    let mut done = layer.done.clone();
    road.block();
    told.until(event::AWAY, 1).await;
    drop(layer);
    soon("the end of the tries", ended(&mut done)).await.unwrap();
}

/// A caller that ended its side and then left: the session ends at the server though
/// its target does not, and nothing holds the slot for the time of `--resume`.
#[tokio::test]
async fn a_caller_that_ended_its_side_and_left_gives_the_slot_back() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let vm = listener.local_addr().unwrap();
    let (_dir, served, _road, target, _) = keeping("session-left", vm, MINUTES).await;
    let mut stream = target.open().await.unwrap();
    stream.write_all(b"bytes").await.unwrap();
    let (mut silent, _) = soon("the target", listener.accept()).await.unwrap();
    stream.shutdown().await.unwrap();
    let mut got = Vec::new();
    soon("the end of the caller's side", silent.read_to_end(&mut got)).await.unwrap();
    assert_eq!(got, b"bytes");
    drop(stream);
    until("a free slot", || served.portal.status().open == 0).await;
}

/// The server refuses the sign-in of a client that comes back: its command still runs,
/// so the client tries on, and a new sign-in within the time of the session saves it.
#[tokio::test]
async fn a_refused_sign_in_does_not_end_a_session() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let (dir, served, road, target, told) = keeping("session-sign-in", host.at, MINUTES).await;
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    dir.file("token", "a-token-that-ended\n");
    road.cut();
    told.until(event::REFUSED, 1).await;
    assert_eq!((stream.end().get(), away(&served)), (None, 1), "{}", told.text());
    dir.file("token", &format!("{}\n", crate::testing::TOKEN));
    told.until(event::BACK, 1).await;
    echo(&mut stream).await;
    assert_eq!(host.logins(), 1);
}

/// A server that took the place of another one does not know its sessions, or keeps none:
/// the client hears it at once, and that the target had its bytes.
#[tokio::test]
async fn a_new_server_says_at_once_that_it_does_not_know_a_session() {
    pod_testkit::need_loopback!();
    for (resume, words) in [(MINUTES, "no longer knows the session"), (Duration::ZERO, "keeps no session")] {
        let host = Host::new().await;
        let (_dir, served, road, target, _) = keeping("session-replaced", host.at, MINUTES).await;
        let mut stream = target.open().await.unwrap();
        login(&mut stream).await;
        let _new = served.beside(Server { resume, ..server(host.at) });
        echo(&mut stream).await;
        road.cut();
        let start = Instant::now();
        let e = soon("the end", stream.read_u8()).await.unwrap_err();
        let e = Error::of(&e).expect("an error of the crate");
        assert_eq!((e.word(), e.exit_code(), e.sent()), ("lost", 75, Sent::Yes), "{e}");
        assert!(e.to_string().contains(words) && start.elapsed() < Duration::from_secs(3), "{e}");
    }
}

/// A server that answers one upgrade with `headers`, and greets as one that keeps the
/// session.
async fn greeting(listener: &TcpListener, headers: &[(&str, &str)]) -> pod_ws::RelaySession<tokio::net::TcpStream> {
    use pod_session::{FarHandshake, Role};
    use pod_ws::server;
    let (mut tcp, _) = listener.accept().await.unwrap();
    let bounds = pod_core::http1::Bounds::DEFAULT;
    let read = pod_proxy::http::request::read_request_within(&mut tcp, Vec::new(), bounds).await;
    let (head, pending) = read.map_err(drop).unwrap();
    let key = server::check_upgrade(&head).map_err(drop).unwrap();
    tcp.write_all(&server::switching_with(&key, headers)).await.unwrap();
    let session = server::session(tcp, pending, None);
    let (_, greeting) = FarHandshake::start(Role::NODE, &["replay.v1"], &mut OsEntropy).unwrap();
    session.send_binary(&greeting.to_bytes().unwrap()).await.unwrap();
    session
}

/// An entry that takes the header of the answer away: its caller gets an error that
/// says so, and no byte of the layer.
#[tokio::test]
async fn an_entry_that_takes_the_header_away_is_said() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (dir, at) = (Dir::new("session-header"), listener.local_addr().unwrap());
    let far = tokio::spawn(async move { greeting(&listener, &[]).await });
    let (target, _) = client(&dir, at);
    let mut stream = target.open().await.unwrap();
    stream.write_all(HELLO).await.unwrap();
    let e = soon("the end", stream.read_u8()).await.expect_err("no byte of the layer");
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.sent()), ("config", Sent::No), "{e}");
    assert!(e.to_string().contains(HEADER.0), "{e}");
    drop(far);
}

/// The first bytes of a caller go with the opening of its session, before the
/// server accepted it: no round trip more than over a plain connection.
#[tokio::test]
async fn the_first_bytes_go_with_the_opening() {
    pod_testkit::need_loopback!();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let (dir, at) = (Dir::new("session-first"), listener.local_addr().unwrap());
    let far = tokio::spawn(async move {
        let session = greeting(&listener, &[HEADER]).await;
        // No ACCEPT: whatever comes, comes without it.
        let mut got = Vec::new();
        while !got.windows(HELLO.len()).any(|part| part == HELLO) {
            got.extend(session.read_frame().await.expect("the first bytes").payload);
        }
    });
    let (target, _) = client(&dir, at);
    let mut stream = target.open().await.unwrap();
    stream.write_all(HELLO).await.unwrap();
    soon("the first bytes", far).await.unwrap();
}

/// A session of a client that does not come back ends after its time, and gives
/// its slot back. The client that comes later hears it.
#[tokio::test]
async fn a_session_that_waited_for_its_time_is_gone() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let (_dir, served, road, target, _) = keeping("session-over", host.at, Duration::from_secs(2)).await;
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    road.block();
    until("the client is away", || away(&served) == 1).await;
    until("a free slot", || served.portal.status().open == 0).await;
    assert_eq!(away(&served), 0);
    road.open();
    let e = soon("the end", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.exit_code(), e.sent()), ("lost", 75, Sent::Yes), "{e}");
}

/// A session that waits takes no place of a login, and comes back to a full
/// server.
#[tokio::test]
async fn a_session_that_waits_keeps_no_login_out() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let dir = Dir::new("session-full");
    let served = Served::new(Server { resume: MINUTES, max_connections: 1, ..server(host.at) }).await;
    let road = Road::to(served.at).await;
    let (target, told) = client(&dir, road.at);
    let (other, _) = client(&dir, served.at);
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    // What a caller asks that gave the stream away.
    let end = stream.end();
    assert_eq!((end.resumes(), end.away()), (true, None));
    road.block();
    until("the client is away", || away(&served) == 1 && end.away().is_some()).await;
    let waits = end.away().unwrap();
    assert_eq!((waits.until - waits.since, end.away()), (MINUTES, Some(waits)), "one value for one wait");
    let _here = other.dial().await.expect("a login beside a session that waits");
    assert_eq!(other.dial().await.unwrap_err().word(), "busy");
    road.open();
    told.until(event::BACK, 1).await;
    echo(&mut stream).await;
    assert_eq!((end.resumes(), end.away(), end.get()), (true, None, None));
}

/// The words of a server and the first bytes: a full one at the first byte, one
/// whose target is not there, and one that ends a wait.
#[tokio::test]
async fn the_words_of_the_server_are_those_of_a_plain_connection() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let dir = Dir::new("session-words");
    let served = Served::new(Server { resume: MINUTES, max_connections: 1, ..server(host.at) }).await;
    let (target, told) = client(&dir, served.at);
    let _held = target.hold();
    told.until(event::WAITING, 1).await;
    let _full = target.dial().await.unwrap();
    let mut stream = target.open().await.unwrap();
    stream.write_all(HELLO).await.unwrap();
    let e = soon("the refusal", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), e.exit_code(), e.sent(), told.count(event::AGAIN)), ("busy", 75, Sent::No, 1), "{e}");

    let short = Server { resume: MINUTES, ahead_life: Duration::from_millis(400), ..server(host.at) };
    let served = Served::new(short).await;
    let (target, told) = client(&dir, served.at);
    let held = target.hold();
    told.until(event::WAITING, 1).await;
    let mut stream = target.open().await.unwrap();
    drop(held);
    told.until(event::AGAIN, 1).await;
    assert!(told.text().contains("ahead_over"), "{}", told.text());
    login(&mut stream).await;
    assert_eq!(host.logins(), 1);
}

/// A server with no `--resume`, and a client that does not ask: each is a plain
/// connection, as before.
#[tokio::test]
async fn an_end_with_no_layer_works_as_before() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let (_dir, served, road, mut target, told) = keeping("session-plain", host.at, MINUTES).await;
    Arc::get_mut(&mut target.0).unwrap().route.resume = false;
    let mut stream = target.open().await.unwrap();
    assert!(!stream.end().resumes());
    login(&mut stream).await;
    road.cut();
    assert!(soon("the end", stream.read_u8()).await.is_err());
    until("a free slot", || served.portal.status().open == 0).await;
    assert_eq!((told.count(event::BACK), away(&served)), (0, 0));

    let dir = Dir::new("session-none");
    let served = Served::new(server(host.at)).await;
    let (target, _) = client(&dir, served.at);
    let mut stream = target.open().await.unwrap();
    stream.write_all(HELLO).await.unwrap();
    talk(&mut stream).await;
}

/// A stop of the server ends the session at once: no new server knows it.
#[tokio::test]
async fn a_stop_ends_a_session_and_the_client_does_not_come_back() {
    pod_testkit::need_loopback!();
    let host = Host::new().await;
    let (_dir, served, _road, target, told) = keeping("session-stop", host.at, MINUTES).await;
    let mut stream = target.open().await.unwrap();
    login(&mut stream).await;
    assert!(soon("the stop", served.portal.stop()).await, "each connection ended in time");
    let e = soon("the end", stream.read_u8()).await.unwrap_err();
    let e = Error::of(&e).expect("an error of the crate");
    assert_eq!((e.word(), told.count(event::BACK)), ("closed", 0), "{e}");
    assert!(e.to_string().contains("the server stops"), "{e}");
}
