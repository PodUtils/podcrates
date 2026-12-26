//! The forward opener over plain `ws://` to stand-in relays on the loopback
//! (T-234, feature `plain-ws`), as podnet's tests of its forward road run
//! it: a session through a stand-in relay to an echo server, a refused
//! token, the next host after a dead one, and the refusals of the plain
//! wire. The names of podnet's tests are kept where a test here takes one
//! of them.
#![cfg(feature = "plain-ws")]

mod support;

use std::net::SocketAddr;
use std::time::Duration;

use pod_relay::failover::Mode;
use pod_relay::open::{Failure, OpenError, Opened};
use pod_relay::relay::{RelayList, forward_path, parse_relay_list, select_relays};
use pod_relay::{Context, Relay, Request, Settings, open_on_loopback, stream};
use pod_testkit::refused::refused;
use pod_ws::frame::OPCODE_BINARY;
use pod_ws::{ConnectError, Trust};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The made-up token that the stand-in takes, and another.
const GOOD: &str = "testonly-good-token-0001";
const BAD: &str = "testonly-bad-token-00001";
const LIMIT: Duration = Duration::from_secs(20);

/// A context with `token` as the given relay token.
fn with_token(token: Option<&str>) -> Context {
    support::context().with_settings(Settings { token: token.map(str::to_string), ..Settings::default() })
}

/// A forward session to `target` through `relays` on the plain wire.
async fn open(ctx: &Context, relays: &RelayList, target: SocketAddr) -> Result<Opened, Failure> {
    open_noted(ctx, relays, target).await.0
}

/// [`open`], with the notes of the run.
async fn open_noted(ctx: &Context, relays: &RelayList, target: SocketAddr) -> (Result<Opened, Failure>, Vec<String>) {
    let path = forward_path(&target.ip().to_string(), target.port()).unwrap();
    let shown = target.to_string();
    let trust = Trust::Default;
    // One host at a time: Windows refuses a connect after 2 s, which is the
    // time after which a staggered open starts the next host beside it.
    let request =
        Request { ctx, relays, path: &path, trust: &trust, target: &shown, rounds: 1, failover: Mode::Serial };
    let mut notes = Vec::new();
    let mut note = |line: &str| notes.push(line.to_string());
    let opened = open_on_loopback(&request, &mut note);
    let opened = tokio::time::timeout(LIMIT, opened).await.expect("an answer in time");
    (opened, notes)
}

/// A server that echoes each byte, on the loopback.
async fn echo_server() -> SocketAddr {
    let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let at = echo.local_addr().unwrap();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = echo.accept().await {
            tokio::spawn(async move {
                let (mut r, mut w) = socket.split();
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
        }
    });
    at
}

/// A stand-in relay on the loopback: it takes the upgrade at the forward
/// path of `target` with the token [`GOOD`], opens TCP to `target` and copies
/// the bytes both ways, with an empty message after each of the client's, as
/// the relay's keepalive. Any other upgrade gets `403`. Its port.
async fn stand_in(target: SocketAddr) -> u16 {
    let relay = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = relay.local_addr().unwrap().port();
    let expected = format!("/connect/{}/{}", target.ip(), target.port());
    tokio::spawn(async move {
        while let Ok((socket, _)) = relay.accept().await {
            tokio::spawn(serve(socket, expected.clone(), target));
        }
    });
    port
}

async fn serve(mut socket: TcpStream, expected: String, target: SocketAddr) {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if socket.read_exact(&mut byte).await.is_err() {
            return;
        }
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head).to_string();
    let header = |name: &str| {
        head.lines()
            .find_map(|l| l.split_once(':').filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim()))
    };
    // A relay that does not know an option ignores the query.
    let path = head.split(' ').nth(1).and_then(|target| target.split('?').next());
    let (Some(key), true, Some(GOOD)) =
        (header("sec-websocket-key"), path == Some(expected.as_str()), header("x-relay-token"))
    else {
        let body = "missing or wrong token";
        let answer =
            format!("HTTP/1.1 403 Forbidden\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
        let _ = socket.write_all(answer.as_bytes()).await;
        return;
    };
    socket.write_all(&pod_ws::server::switching(key)).await.unwrap();
    let session = pod_ws::server::session(socket, Vec::new(), None);
    let (mut tcp_r, mut tcp_w) = TcpStream::connect(target).await.unwrap().into_split();
    let session = &session;
    let to_target = async {
        while let Ok(message) = session.read_frame().await {
            if message.opcode != OPCODE_BINARY || session.send_binary(&[]).await.is_err() {
                break;
            }
            if tcp_w.write_all(&message.payload).await.is_err() {
                break;
            }
        }
    };
    let from_target = async {
        let mut buf = vec![0u8; 64 * 1024];
        while let Ok(n @ 1..) = tcp_r.read(&mut buf).await {
            if session.send_binary(&buf[..n]).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        _ = to_target => {}
        _ = from_target => {}
    }
}

/// podnet's test: a relay on the loopback takes the WebSocket at
/// /connect/IP/PORT with the right token, opens TCP to an echo server, and
/// copies the bytes. 1 MiB goes there and back. A wrong token is refused
/// with 403 first, and the client mints no token (it is given). A list
/// whose first host does not answer goes to the next one, and a host named
/// twice is one host.
#[tokio::test]
async fn bytes_go_through_a_local_relay() {
    pod_testkit::need_loopback!();
    let echo = echo_server().await;
    let url = format!("http://127.0.0.1:{}", stand_in(echo).await);
    let relays = select_relays(Some(&url), None, &[]).unwrap();

    let failure = open(&with_token(Some(BAD)), &relays, echo).await.expect_err("a wrong token is refused");
    assert!(matches!(failure.last(), OpenError::Connect { error: ConnectError::Refused { status: 403, .. }, .. }));
    let lines = failure.lines(&echo.to_string()).join("\n");
    assert!(lines.contains("403") && !lines.contains(BAD), "{lines}");

    let opened = open(&with_token(Some(GOOD)), &relays, echo).await.expect("a session");
    assert_eq!(opened.relay, relays.hosts[0]);
    let (mut r, mut w) = tokio::io::split(stream::of(opened.session));
    let data: Vec<u8> = (0..(1u32 << 20)).map(|i| (i * 7 % 251) as u8).collect();
    let sent = data.clone();
    let writer = tokio::spawn(async move {
        w.write_all(&sent).await.unwrap();
        w
    });
    let mut got = vec![0u8; data.len()];
    tokio::time::timeout(LIMIT, r.read_exact(&mut got)).await.expect("the echo in time").unwrap();
    assert!(got == data, "the bytes changed on the way");
    drop(writer.await.unwrap());

    // A list: the first host does not answer, the next one carries the
    // session.
    let (_held, dead) = refused();
    let list = select_relays(Some(&format!("http://{dead},{url}")), None, &[]).unwrap();
    assert_eq!(list.hosts.len(), 2);
    let opened = open(&with_token(Some(GOOD)), &list, echo).await.expect("the second host carries the session");
    assert_eq!(opened.relay, list.hosts[1]);
    let mut io = stream::of(opened.session);
    io.write_all(b"ping").await.unwrap();
    let mut back = [0u8; 4];
    tokio::time::timeout(LIMIT, io.read_exact(&mut back)).await.expect("the echo in time").unwrap();
    assert_eq!(&back, b"ping");

    assert_eq!(parse_relay_list(&format!("{url},{url}/")).unwrap().len(), 1, "the same host once");
}

/// The plain wire goes to the loopback only: a host elsewhere is refused
/// before any connection, with the token of the settings, so no token leaves
/// this host in clear.
#[tokio::test]
async fn a_relay_off_the_loopback_is_refused_before_any_connection() {
    let relays = RelayList { hosts: vec![Relay { host: "relay.example".into(), port: 80 }], explicit: true };
    let target: SocketAddr = "192.0.2.1:22".parse().unwrap();
    let failure = open(&with_token(Some(GOOD)), &relays, target).await.expect_err("refused");
    let OpenError::Connect { error: ConnectError::Config(why), .. } = failure.last() else {
        panic!("{:?}", failure.last());
    };
    assert!(why.contains("loopback"), "{why}");
}

/// A stand-in relay mints no token: with none given, kept by the run or in
/// the cache, the attempt ends at its token, before any connection.
#[tokio::test]
async fn the_plain_wire_takes_a_given_token_and_mints_none() {
    let relays = RelayList { hosts: vec![Relay { host: "127.0.0.1".into(), port: 9 }], explicit: true };
    let target: SocketAddr = "127.0.0.1:22".parse().unwrap();
    let failure = open(&with_token(None), &relays, target).await.expect_err("no token");
    let OpenError::Token(pod_relay::token::TokenError::Connect(ConnectError::Config(why))) = failure.last() else {
        panic!("{:?}", failure.last());
    };
    assert!(why.contains("token of the settings"), "{why}");
}

/// Each attempt that a note said is marked, so that an embedder that showed
/// the notes drops its line with no match of words (PodUtils/podssh#389):
/// two dead hosts are both noted, and their lines are the notes; a host
/// that ends the run, or the one host of a list, has no note and stays.
#[tokio::test]
async fn an_attempt_that_a_note_said_is_noted() {
    pod_testkit::need_loopback!();
    let echo = echo_server().await;
    let shown = echo.to_string();
    let list = |ports: &[u16]| {
        let urls: Vec<String> = ports.iter().map(|p| format!("http://127.0.0.1:{p}")).collect();
        select_relays(Some(&urls.join(",")), None, &[]).unwrap()
    };
    let stand_in = stand_in(echo).await;
    // Both dead ports stay held: another test cannot take one of them.
    let held = [refused(), refused()];
    let dead = held.each_ref().map(|(_, at)| at.port());
    let (opened, notes) = open_noted(&with_token(Some(GOOD)), &list(&dead), echo).await;
    let failure = opened.expect_err("no host answers");
    assert_eq!(failure.attempts.len(), 2, "{failure:?}");
    assert!(failure.attempts.iter().all(|t| t.noted), "{failure:?}");
    let lines = failure.lines(&shown);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().all(|line| notes.contains(line)), "each line is a note: {lines:?} {notes:?}");
    assert!(failure.lines_unsaid(&shown).is_empty(), "{:?}", failure.lines_unsaid(&shown));

    let (opened, notes) = open_noted(&with_token(Some(BAD)), &list(&[dead[0], stand_in]), echo).await;
    let failure = opened.expect_err("a wrong token is refused");
    let noted: Vec<bool> = failure.attempts.iter().map(|t| t.noted).collect();
    assert_eq!(noted, [true, false], "the refusal ends the run with no note: {notes:?}");
    let unsaid = failure.lines_unsaid(&shown);
    assert!(unsaid[0].starts_with("127.0.0.1: ") && unsaid[0].contains("403"), "{unsaid:?}");
    assert!(!notes.contains(&unsaid[0]), "{notes:?}");
    assert_eq!(failure.lines(&shown).len(), unsaid.len() + 1);

    let (opened, notes) = open_noted(&with_token(Some(GOOD)), &list(&dead[..1]), echo).await;
    let failure = opened.expect_err("the one host is dead");
    assert!(!failure.attempts[0].noted && notes.is_empty(), "{notes:?}");
    assert_eq!(failure.lines_unsaid(&shown), failure.lines(&shown));
}

/// The open names no egress on the plain wire of a stand-in (T-869): its
/// connection does not take the dialer of the word of the caller, so no
/// word proves its proxy: none with no word, none with a word for another
/// port, none with a word for its own port. (The TLS wire: `rank_list`
/// tests, `proven_egress`.)
#[tokio::test]
async fn the_open_names_no_egress_that_it_did_not_prove() {
    pod_testkit::need_loopback!();
    let echo = echo_server().await;
    let url = format!("http://127.0.0.1:{}", stand_in(echo).await);
    let relays = select_relays(Some(&url), None, &[]).unwrap();
    let proxy: pod_relay::context::ProxyOf =
        std::sync::Arc::new(|_: &str| pod_proxy::Proxy::parse("http://192.0.2.8:3128").ok());
    let ctx = with_token(Some(GOOD)).with_proxy_of(proxy);
    let opened = open(&ctx, &relays, echo).await.expect("a session");
    assert_eq!(opened.egress, None, "no word that the proxy is fixed");
    let opened = open(&ctx.clone().with_fixed_proxy(Some(443)), &relays, echo).await.expect("a session");
    assert_eq!(opened.egress, None, "a relay on another port than the word");
    let port = relays.hosts[0].port;
    let fixed = ctx.clone().with_fixed_proxy(Some(port));
    let opened = open(&fixed, &relays, echo).await.expect("a session");
    assert_eq!(opened.egress, None, "the plain wire, also with a word for its port");
    let again: pod_relay::context::ProxyOf =
        std::sync::Arc::new(|_: &str| pod_proxy::Proxy::parse("http://192.0.2.8:3128").ok());
    let opened = open(&fixed.with_proxy_of(again), &relays, echo).await.expect("a session");
    assert_eq!(opened.egress, None, "a new selector ends the word");
}

/// A stand-in relay at `ip`, as [`stand_in`] serves, that notes the name of
/// each connection that it takes in `log`. Its port.
/// `None` where the host cannot bind `ip`: macOS has 127.0.0.1 alone on its
/// loopback.
async fn logged_stand_in(ip: &str, port: u16, target: SocketAddr, log: Log) -> Option<u16> {
    let relay = match TcpListener::bind(format!("{ip}:{port}")).await {
        Err(e) if e.kind() == std::io::ErrorKind::AddrNotAvailable => {
            eprintln!("skip: {ip} cannot be bound here: {e}");
            return None;
        }
        relay => relay.unwrap(),
    };
    let port = relay.local_addr().unwrap().port();
    let expected = format!("/connect/{}/{}", target.ip(), target.port());
    let name = format!("{ip}:{port}");
    tokio::spawn(async move {
        while let Ok((socket, _)) = relay.accept().await {
            log.lock().unwrap().push(name.clone());
            tokio::spawn(serve(socket, expected.clone(), target));
        }
    });
    Some(port)
}

type Log = std::sync::Arc<std::sync::Mutex<Vec<String>>>;

/// The connections of one open of the default list `hosts` (not named by
/// the user) through one proxy of the caller, with its word for the port
/// `fixed`, the data paths `paths` (by name, in ms, a minute old, confirmed)
/// and the record of failures `records` in a new cache.
async fn dials(
    hosts: &[Relay],
    echo: SocketAddr,
    log: &Log,
    (fixed, paths): (Option<u16>, &[(&str, f64)]),
    records: pod_relay::failures::Records,
) -> Vec<String> {
    use pod_relay::rank_path::{PathSample, pair, record};
    let dir = pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-relay-dials").unwrap();
    let proxy: pod_relay::context::ProxyOf =
        std::sync::Arc::new(|_: &str| pod_proxy::Proxy::parse("http://192.0.2.8:3128").ok());
    let settings = Settings { token: Some(GOOD.into()), adaptive_order: true, ..Settings::default() };
    let ctx =
        support::context_in(vec![dir.clone()]).with_settings(settings).with_proxy_of(proxy).with_fixed_proxy(fixed);
    let egress = pod_relay::rank::egress(Some(("192.0.2.8", 3128)));
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64 - 60_000;
    let wait = pod_relay::rank_store::Wait::Up(pod_relay::rank_store::LOCK_WAIT);
    pod_relay::rank_store::update(&ctx.cache, wait, |rank| {
        for (i, (name, ms)) in paths.iter().enumerate() {
            record(
                &mut rank.paths,
                &pair(name, &egress),
                PathSample { at_ms: at, ms: *ms, id: i as u64 + 1, held: false },
            );
        }
    })
    .unwrap();
    records.store(&ctx.cache);
    log.lock().unwrap().clear();
    let list = RelayList { hosts: hosts.to_vec(), explicit: false };
    let opened = open(&ctx, &list, echo).await.expect("a session");
    drop(opened);
    let _ = std::fs::remove_dir_all(dir);
    log.lock().unwrap().clone()
}

/// The relay that the open dials first on the plain wire of stand-ins
/// (T-869): the plain wire reads no data path, with a word of the caller
/// for the port of the relays or with none, so the first host of the list
/// is dialed, once; a host that the list does not have is never dialed.
/// The order by the data path on the TLS wire: `rank_list` tests
/// (`run_order`).
#[tokio::test]
async fn the_first_dial_follows_the_data_path() {
    pod_testkit::need_loopback!();
    let echo = echo_server().await;
    let log: Log = Default::default();
    // One port on three addresses of the loopback: the word of the caller
    // is for the port of each relay of the list.
    let port = logged_stand_in("127.0.0.1", 0, echo, log.clone()).await.unwrap();
    let mut hosts = vec![Relay { host: "127.0.0.1".into(), port }];
    for ip in ["127.0.0.2", "127.0.0.3"] {
        if logged_stand_in(ip, port, echo, log.clone()).await.is_none() {
            return;
        }
        hosts.push(Relay { host: ip.into(), port });
    }
    let name: Vec<String> = hosts.iter().map(pod_relay::token::relay_name).collect();
    let (a, b, c) = (name[0].as_str(), name[1].as_str(), name[2].as_str());
    let clean = pod_relay::failures::Records::default;
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64;
    let w = Some(port);
    let fast = [(a, 300.0), (b, 20.0), (c, 25.0)];
    assert_eq!(dials(&hosts, echo, &log, (w, &fast), clean()).await, [a], "a word for the port of the relays");
    assert_eq!(dials(&hosts, echo, &log, (None, &fast), clean()).await, [a], "no word");
    let mut failed = clean();
    failed.update(pod_relay::failures::WEBSOCKET, &[("127.0.0.1".into(), "refused".into())], None, now);
    assert_eq!(dials(&hosts, echo, &log, (w, &fast), failed).await, [b], "the first host failed lately: the next");
    let unlisted = [(a, 300.0), ("127.0.0.9:9", 1.0)];
    assert_eq!(dials(&hosts, echo, &log, (w, &unlisted), clean()).await, [a], "a host that the list does not have");
}
