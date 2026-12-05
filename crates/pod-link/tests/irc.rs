//! The irc carrier against its stand-in on the loopback: a byte stream of
//! 1 MiB in each direction, a link with streams over it, the `PONG` of the
//! client, the refusal of a nick in use, and the end of a session at a gap
//! of the sequence numbers or at a line over the limit (PodUtils/podnet#819,
//! ask 1).

use std::sync::Arc;
use std::time::Duration;

use pod_core::{BoxFuture, Class, Connected, Dial, Failure, Stage, Target};
use pod_link::irc::standin::Standin;
use pod_link::irc::{Irc, Session, wire};
use pod_link::{Carrier, Link, Role, Settings};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::time::timeout;

/// A way out that dials an address of the loopback.
struct Direct;

impl Dial for Direct {
    fn label(&self) -> String {
        "test-direct".into()
    }

    fn dial<'a>(&'a self, target: &'a Target, _: tokio::time::Instant) -> BoxFuture<'a, Result<Connected, Failure>> {
        Box::pin(async move {
            let Target::Addr(addr) = target else {
                return Err(Failure::new(Stage::Dns, Class::NotFound, format!("{target}: the test resolves no name")));
            };
            let tcp = TcpStream::connect(addr)
                .await
                .map_err(|e| Failure::new(Stage::Connect, Class::of_io(e.kind()), e.to_string()))?;
            Ok(Connected::new(Box::new(tcp)))
        })
    }
}

fn carrier() -> Irc {
    Irc::new(Arc::new(Direct))
}

fn session(nick: &str) -> Session {
    Session {
        nick: nick.into(),
        channel: "#road".into(),
        stream: 7,
        pace: Duration::ZERO,
        register_timeout: Duration::from_secs(5),
    }
}

fn bytes(len: usize, mul: usize, add: usize) -> Vec<u8> {
    (0..len).map(|i| ((i * mul + add) & 0xff) as u8).collect()
}

#[tokio::test]
async fn one_mib_each_way_through_the_standin() {
    pod_testkit::need_loopback!();
    let standin = Standin::start().await.unwrap();
    let address = format!("irc://{}/road?stream=7", standin.addr());
    let irc = carrier();
    let mut listener = irc.listen(&format!("{address}&nick=bob")).await.unwrap();
    let a = irc.dial(&format!("{address}&nick=alice")).await.unwrap();
    let b = listener.accept().await.unwrap();
    let (up, down) = (bytes(1 << 20, 31, 0), bytes(1 << 20, 17, 5));
    let (want_a, want_b) = (down.clone(), up.clone());
    let task_a = tokio::spawn(async move {
        let (mut r, mut w) = tokio::io::split(a);
        let send = async move {
            w.write_all(&up).await.unwrap();
            w.shutdown().await.unwrap();
        };
        let mut got = Vec::new();
        let recv = r.read_to_end(&mut got);
        let (_, n) = tokio::join!(send, recv);
        n.unwrap();
        got
    });
    let task_b = tokio::spawn(async move {
        let (mut r, mut w) = tokio::io::split(b);
        let send = async move {
            w.write_all(&down).await.unwrap();
            w.shutdown().await.unwrap();
        };
        let mut got = Vec::new();
        let recv = r.read_to_end(&mut got);
        let (_, n) = tokio::join!(send, recv);
        n.unwrap();
        got
    });
    let (got_a, got_b) = timeout(Duration::from_secs(60), async { (task_a.await.unwrap(), task_b.await.unwrap()) })
        .await
        .expect("the transfer in time");
    assert!(got_a == want_a, "alice got {} bytes, not the {} of bob", got_a.len(), want_a.len());
    assert!(got_b == want_b, "bob got {} bytes, not the {} of alice", got_b.len(), want_b.len());
    assert!(standin.pongs() >= 2, "each client answered the PING of the server");
}

#[tokio::test]
async fn a_link_runs_over_the_irc_carrier() {
    pod_testkit::need_loopback!();
    let standin = Standin::start().await.unwrap();
    let address = format!("{}/link", standin.addr());
    let irc = carrier();
    let mut listener = irc.listen(&address).await.unwrap();
    let near = irc.dial(&address).await.unwrap();
    let far = listener.accept().await.unwrap();
    let dialer = Link::new(near, Role::Dialer, Settings::default()).unwrap();
    let acceptor = Link::new(far, Role::Listener, Settings::default()).unwrap();
    let mut out = dialer.open().unwrap();
    let payload = bytes(100_000, 13, 1);
    // The window of a stream holds less than the payload: write and read
    // at the same time.
    let sent = payload.clone();
    let writer = tokio::spawn(async move {
        out.write_all(&sent).await.unwrap();
        out.shutdown().await.unwrap();
    });
    let mut inn = timeout(Duration::from_secs(10), acceptor.accept()).await.unwrap().unwrap();
    let mut got = Vec::new();
    timeout(Duration::from_secs(30), inn.read_to_end(&mut got)).await.unwrap().unwrap();
    writer.await.unwrap();
    assert!(got == payload, "the stream got {} bytes of {}", got.len(), payload.len());
}

#[tokio::test]
async fn a_gap_in_the_sequence_numbers_ends_the_session() {
    pod_testkit::need_loopback!();
    let standin = Standin::start().await.unwrap();
    let tcp = TcpStream::connect(standin.addr()).await.unwrap();
    let mut io = pod_link::irc::session::open(tcp, &session("bob")).await.unwrap();
    // A raw client sends the frames 0 and 2: frame 1 is lost.
    let mut raw = TcpStream::connect(standin.addr()).await.unwrap();
    let mut lines = wire::registration("mallory", "#road").unwrap();
    for (seq, chunk) in [(0, b"first".as_slice()), (2, b"third".as_slice())] {
        lines.push_str(&wire::data("#road", 7, seq, chunk).unwrap());
    }
    raw.write_all(lines.as_bytes()).await.unwrap();
    let mut got = Vec::new();
    let end = timeout(Duration::from_secs(10), io.read_to_end(&mut got)).await.expect("an end in time");
    let e = end.expect_err("a gap is an error, not an end of the stream");
    assert!(e.to_string().contains("a gap in the stream"), "{e}");
    assert_eq!(got, b"first", "no byte after the gap");
}

#[tokio::test]
async fn the_standin_refuses_a_line_over_512_bytes() {
    pod_testkit::need_loopback!();
    let standin = Standin::start().await.unwrap();
    let mut raw = TcpStream::connect(standin.addr()).await.unwrap();
    let long = format!("NICK {}\r\n", "a".repeat(wire::LINE_MAX));
    raw.write_all(long.as_bytes()).await.unwrap();
    let mut got = String::new();
    timeout(Duration::from_secs(10), raw.read_to_string(&mut got)).await.unwrap().unwrap();
    assert!(got.contains("ERROR :an IRC line of"), "{got}");
}

#[tokio::test]
async fn a_refusal_of_the_server_fails_the_join() {
    pod_testkit::need_loopback!();
    // A server that refuses each nick (433).
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let (mut s, _) = listener.accept().await.unwrap();
        s.write_all(b":srv 433 * alice :Nickname is already in use\r\n").await.unwrap();
        let _ = s.read(&mut [0; 512]).await;
    });
    let tcp = TcpStream::connect(addr).await.unwrap();
    let e = pod_link::irc::session::open(tcp, &session("alice")).await.map(drop).unwrap_err();
    assert!(e.to_string().contains("433"), "{e}");
}
