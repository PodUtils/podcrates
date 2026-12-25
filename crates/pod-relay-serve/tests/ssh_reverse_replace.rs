//! A node that takes the name of an older socket (`?replace=1`), on raw
//! sockets of the contract and with `pod-relay`'s own node: the older socket
//! hears `1001 node replaced`, its operators `1011 node disconnected` alone; a
//! second replacement within 5 s gets `429`; a `409` names the age of the
//! socket that holds the name. A stream of the resumable layer goes on whole
//! when the link of its node dies with no word and the node takes its own
//! socket's place. Two nodes of one pair that both may replace, for a minute
//! of a paused clock, end with one of them.

mod relays_harness;

use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::BoxFuture;
use pod_relay::pair::{OperatorPart, Pair};
use pod_relay::reverse::wire::{Carrier, Door as WireDoor};
use pod_relay::reverse::{self, Exit, Handler, NodeConfig, Settings, Wire};
use pod_relay_core::contract::ssh::reverse::{NODE_AGE_HEADER, REPLACE, REPLACE_EVERY_MS};
use pod_relay_serve::ssh::Ssh;
use pod_session::resume::Note;
use pod_ws::Trust;
use pod_ws::client::ConnectError;
use pod_ws::frame::OPCODE_BINARY;
use pod_ws::session::RelaySession;
use relays_harness::reverse_harness::{Role, closed, context, echo, next, next_text};
use relays_harness::{
    Bytes, Door, LIMIT, LOSS, Lines, SHORT, assert_ended_well, layer, over, sessions, start, stream_counted, until_line,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};
use tokio::net::TcpStream;
use tokio::sync::watch;
use tokio::time::Instant;

type Socket = RelaySession<TcpStream>;

/// The path of a node of `pair` that takes the name of an older socket.
fn replacing(pair: &Pair) -> String {
    format!("/v1/node/{}?{REPLACE}", pair.name)
}

/// A node's socket at `path`, after its `hello`.
async fn node_at(role: &Role, path: &str, pair: &Pair) -> Socket {
    let node = role.socket(path, pair.node_token()).await.unwrap_or_else(|e| panic!("{path}: {e}"));
    assert_eq!(next_text(&node).await["type"], "hello", "{path}");
    node
}

/// An operator of `pair` whose session `node` readied: its socket and the id.
async fn operator_on(role: &Role, node: &Socket, pair: &Pair) -> (Socket, String) {
    let path = format!("/v1/connect/{}", pair.name);
    let operator = role.socket(&path, pair.connect_token()).await.expect("the operator's socket");
    let open = next_text(node).await;
    assert_eq!(open["type"], "open", "{open}");
    let id = open["id"].as_str().expect("an id").to_string();
    node.send_text(&format!(r#"{{"type":"ready","id":"{id}"}}"#)).await.unwrap();
    assert_eq!(next_text(&operator).await["type"], "ready");
    (operator, id)
}

/// The head of the answer to a node's upgrade that the role refuses.
async fn refused(role: &Role, path: &str, pair: &Pair) -> String {
    let mut tcp = TcpStream::connect(("127.0.0.1", role.relay.port)).await.unwrap();
    let ask = format!(
        "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nX-Relay-Token: {}\r\nUpgrade: websocket\r\n\
         Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
        pair.node_token()
    );
    tcp.write_all(ask.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(LIMIT, tcp.read_to_end(&mut answer)).await.expect("an answer in time").unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

/// The value of the header `name` of `head`.
fn header(head: &str, name: &str) -> Option<String> {
    let of =
        |line: &str| line.split_once(": ").filter(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, v)| v.to_string());
    head.lines().find_map(of)
}

/// The plain stream of an operator: its bytes that came before stay, then it
/// hears a node that went, never the `1001` of the older node, which a
/// released client takes for the end of its session.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_replacement_closes_the_older_node_and_its_operators_hear_a_node_that_went() {
    let role = Role::start().await;
    let pair = role.pair();
    let older = node_at(&role, &format!("/v1/node/{}", pair.name), &pair).await;
    let (operator, id) = operator_on(&role, &older, &pair).await;
    older.send_binary(&[id.as_bytes(), b"before"].concat()).await.unwrap();
    assert_eq!(next(&operator).await, Some((OPCODE_BINARY, b"before".to_vec())));

    let newer = node_at(&role, &replacing(&pair), &pair).await;
    assert_eq!(closed(&operator).await, (Some(1011), "node disconnected".to_string()), "the operator");
    assert_eq!(closed(&older).await, (Some(1001), "node replaced".to_string()), "the older node");
    role.assert_named("reverse node replaced", &[("client", "127.0.0.1"), ("pair", pair.name.as_str())]);

    // The new node serves, and the end of the older socket does not touch it.
    drop(older);
    role.until_said("reverse node gone").await;
    let (operator, id) = operator_on(&role, &newer, &pair).await;
    newer.send_binary(&[id.as_bytes(), b"after"].concat()).await.unwrap();
    assert_eq!(next(&operator).await, Some((OPCODE_BINARY, b"after".to_vec())));
}

/// A node with no ask is refused as before, with the age of the socket that
/// holds the name in a header.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_that_does_not_ask_gets_409_with_the_age_of_the_older_socket() {
    let role = Role::start().await;
    let pair = role.pair();
    let path = format!("/v1/node/{}", pair.name);
    let _older = node_at(&role, &path, &pair).await;
    for path in [path.clone(), format!("{path}?replace=0"), format!("{path}?x=replace=1")] {
        let head = refused(&role, &path, &pair).await;
        assert!(head.starts_with("HTTP/1.1 409 "), "{path}: {head}");
        let age = header(&head, NODE_AGE_HEADER).and_then(|age| age.parse::<u64>().ok());
        assert!(age.is_some_and(|age| age <= LIMIT.as_secs()), "{path}: {head}");
    }
    assert!(!role.said("reverse node replaced"), "{:?}", role.events.lock().unwrap());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_second_replacement_within_5_s_gets_429_and_the_node_stays() {
    let role = Role::start().await;
    let pair = role.pair();
    // A name with no node is free: this takes nobody's place.
    let _first = node_at(&role, &replacing(&pair), &pair).await;
    let second = node_at(&role, &replacing(&pair), &pair).await;
    let head = refused(&role, &replacing(&pair), &pair).await;
    assert!(head.starts_with("HTTP/1.1 429 "), "{head}");
    let wait = header(&head, "Retry-After").and_then(|wait| wait.parse::<u64>().ok());
    assert!(wait.is_some_and(|wait| (1..=REPLACE_EVERY_MS / 1000).contains(&wait)), "{head}");
    // The client reads the same wait.
    match role.socket(&replacing(&pair), pair.node_token()).await {
        Err(e) => assert!(e.retry_after().is_some_and(|wait| wait <= Duration::from_millis(REPLACE_EVERY_MS)), "{e}"),
        Ok(_) => panic!("a third node took the name"),
    }
    operator_on(&role, &second, &pair).await;
    assert_eq!(role.lines("reverse node replaced").len(), 1);
}

/// `pod-relay`'s node for `pair`, with its lines into `lines`, until `stop`.
async fn node<H: Handler>(
    pair: Pair,
    handler: H,
    (wire, settings): (Wire, Settings),
    lines: Lines,
    mut stop: watch::Receiver<bool>,
) -> Exit {
    let (trust, ctx) = (Trust::Default, context());
    let say = move |line: String| lines.lock().unwrap().push(line);
    let mut config = NodeConfig {
        pair,
        label: None,
        trust: &trust,
        ctx: &ctx,
        timeout: LIMIT,
        settings,
        repair: None,
        wire,
        say: Some(&say),
    };
    let stopped = async move {
        let _ = stop.wait_for(|stop| *stop).await;
    };
    Box::pin(reverse::run(&mut config, Arc::new(handler), stopped)).await
}

/// A link that dies before the relay answered a Ping: the node has no Pong to
/// miss yet, and finds the silence all the same.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_goes_on_whole_when_the_link_of_its_node_dies_before_the_first_pong() {
    // The first Ping goes after 1 s, and half of 1 MiB takes less.
    goes_on_past_a_dead_link(SHORT, Duration::ZERO, Path::Dead).await;
}

/// A link that dies after the relay answered a Ping.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_goes_on_whole_when_its_node_takes_the_place_of_its_own_dead_socket() {
    goes_on_past_a_dead_link(LOSS, Duration::from_millis(2_500), Path::Dead).await;
}

/// The role hears that the node left its silent socket, so the name can be
/// free before the node asks for it: the stream goes on in either order.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_goes_on_whole_when_the_role_hears_that_the_node_left() {
    goes_on_past_a_dead_link(SHORT, Duration::ZERO, Path::Tells).await;
}

/// What the role hears of a silent link that its node left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Path {
    /// Nothing, as on a path that is dead.
    Dead,
    /// The end of the socket.
    Tells,
}

/// The bound on the stream whose node takes the place of its own socket.
const INNER: Duration = Duration::from_secs(40);

/// The link of the node goes silent in the middle of a stream of `size` bytes
/// each way, `after` its half. On a dead path the role holds its socket: the node
/// finds that in 3 s, takes the place of its own socket, and the stream goes
/// on, each byte once, long before the role finds the silence (30 s to 40 s).
async fn goes_on_past_a_dead_link(size: usize, after: Duration, path: Path) {
    let role = Role::start().await;
    let pair = role.pair();
    let way = Door::before(role.relay.port).await;
    let several = over([OperatorPart::of(&pair)]);
    let lines = Lines::default();
    let (stop, stopped) = watch::channel(false);
    let settings = Settings { ping_every: Duration::from_secs(1), pings_allowed: 2, ..Settings::default() };
    let (bytes, steps, trace) = (Bytes::default(), Arc::new(Mutex::new(Vec::new())), Mutex::new(Vec::new()));
    let begun = Instant::now();
    let mark = |what: String| trace.lock().unwrap().push(format!("{:>7} ms {what}", begun.elapsed().as_millis()));
    let test = async {
        until_line(&lines, "online").await;
        mark("the node is online".into());
        let session = start(&several, layer()).await;
        mark("the session started".into());
        let mut silent = None;
        let heard = steps.clone();
        let hear = move |note: &Note| heard.lock().unwrap().push(format!("{note:?}"));
        let half = async || {
            tokio::time::sleep(after).await;
            match path {
                Path::Dead => way.silence_open(),
                Path::Tells => way.silence_open_until_left(),
            }
            silent = Some(Instant::now());
            mark(format!("the way is silent, with {} connection(s) of the node", way.opened().len()));
        };
        let carried = stream_counted(session, size, &bytes, half, hear).await;
        mark("the stream ended".into());
        let _ = stop.send(true);
        (carried, silent.expect("the time of the silence"))
    };
    // What each part says, with the time of it, until [`INNER`].
    let watch = async {
        let (mut node, mut role_said, mut stream, mut last) = (0, 0, 0, (0, 0, 0));
        while begun.elapsed() < INNER {
            let now = |all: &Mutex<Vec<String>>, seen: &mut usize| {
                let new = all.lock().unwrap()[*seen..].to_vec();
                *seen += new.len();
                new
            };
            now(&lines, &mut node).into_iter().for_each(|line| mark(format!("node: {line}")));
            now(&role.events, &mut role_said).into_iter().for_each(|line| mark(format!("role: {line}")));
            now(&steps, &mut stream).into_iter().for_each(|line| mark(format!("stream: {line}")));
            let count = (bytes.written.load(Ordering::SeqCst), bytes.read.load(Ordering::SeqCst), way.opened().len());
            if count != last {
                last = count;
                mark(format!("{} bytes written, {} bytes back, {} connections of the node", count.0, count.1, count.2));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    };
    let node =
        node(way.pair(pair), sessions(echo(Arc::default())), (Wire::PlainLoopback, settings), lines.clone(), stopped);
    let ended = tokio::select! {
        both = async { tokio::join!(test, node) } => Some(both),
        () = watch => None,
    };
    let trace = trace.lock().unwrap().join("\n");
    let Some(((carried, silent), exit)) = ended else { panic!("no end within {INNER:?}:\n{trace}") };

    assert_ended_well(&carried);
    if path == Path::Dead {
        assert!(role.said("reverse node replaced"), "{trace}");
    }
    assert!(carried.losses() >= 1 && carried.resumes() >= 1, "a loss, then a resume: {:?}", carried.notes);
    let took = carried.resumed_at().duration_since(silent);
    assert!(took < Duration::from_secs(10), "the stream resumed after {took:?}:\n{trace}");
    for (_, note) in &carried.notes {
        if let Note::Lost { why } = note {
            assert!(!why.contains("1001") && !why.contains("node replaced"), "the operator hears 1011 alone: {why}");
        }
    }
    assert!(matches!(exit, Exit::Stopped), "{exit:?}");
}

/// The wire of a node to the role in this process: a pipe for each socket, so
/// that a paused clock moves only when nobody has work.
struct Pipe {
    ssh: Arc<Ssh>,
    token: String,
}

impl WireDoor for Pipe {
    fn open<'a>(
        &'a self,
        path: &'a str,
        limit: Duration,
    ) -> BoxFuture<'a, Result<RelaySession<DuplexStream>, ConnectError>> {
        Box::pin(async move {
            let (near, far) = tokio::io::duplex(256 * 1024);
            tokio::spawn(pod_relay_serve::ssh::request::serve_connection(far, self.ssh.clone(), None, None));
            let (near, pending) = pod_ws::client::upgrade(near, "relay.test", path, &self.token).await?;
            Ok(RelaySession::new(near, pending, None, limit))
        })
    }

    fn label(&self) -> String {
        "a pipe to the role".into()
    }
}

/// Two programs with one pair, each told that an older socket is its own: the
/// second one takes the name, and the first one says so once, waits as after
/// a `409`, and ends.
#[tokio::test(start_paused = true)]
async fn two_nodes_that_both_may_replace_end_with_one_of_them() {
    let role = Role::start().await;
    let pair = role.pair();
    let wire = Wire::Carrier(Carrier::of(Pipe { ssh: role.ssh.clone(), token: pair.node_token().to_string() }));
    let settings = Settings { replace: true, ..Settings::default() };
    let same = pair.with_expiry(pair.expires_ms);
    let (first, second) = (Lines::default(), Lines::default());
    let (stop, stopped) = watch::channel(false);
    let a = node(pair, echo(Arc::default()), (wire, settings.clone()), first.clone(), stopped.clone());
    let b = async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        node(same, echo(Arc::default()), (wire, settings), second.clone(), stopped).await
    };
    let minute = async {
        tokio::time::sleep(Duration::from_secs(60)).await;
        let _ = stop.send(true);
    };
    let (a, b, ()) = tokio::join!(a, b, minute);

    let (first, second) = (first.lock().unwrap().clone(), second.lock().unwrap().clone());
    assert!(matches!(a, Exit::NameInUse), "the first node: {a:?} {first:?}");
    assert!(matches!(b, Exit::Stopped), "the second node: {b:?} {second:?}");
    assert_eq!(role.lines("reverse node replaced").len(), 1, "{:?}", role.events.lock().unwrap());
    let count = |lines: &[String], words: &str| lines.iter().filter(|line| line.contains(words)).count();
    assert_eq!(count(&first, "does not take it back"), 1, "{first:?}");
    assert_eq!((count(&first, "online"), count(&second, "online")), (1, 1), "{first:?} {second:?}");
    assert!(count(&first, "(409)") >= 1, "{first:?}");
}
