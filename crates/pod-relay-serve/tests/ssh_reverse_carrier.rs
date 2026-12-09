//! A carrier: `pod-relay`'s own node (`reverse::serve`) on one end of a pair
//! of pipes, and the road's side of its socket in the process of the
//! carrier's client on the other, with each operator's leg a pipe to that
//! role. Two sessions of 2 MiB each way carry their bytes whole, and the
//! client's Close ends the node with 1000; a stream that the client was
//! given has one life, and one that it started is started again for the
//! next leg; the role tells when its node left the stream; a node that has
//! not read the stream gets no `open`, only the role's `hello`; and the
//! role takes no node's path. On a carrier's pipes, with no kernel between,
//! a node that reads nothing gets another operator's bytes before the
//! backlog of the first (the fair line). Ported from podssh's
//! `reverse_carrier.rs` and the fair line of `relay_serve_reverse.rs`.

mod reverse_harness;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::{Event, Events};
use pod_relay::relay::Relay;
use pod_relay::reverse::{self, End, Handler, Opening, OperatorConfig, OperatorLimits, Outcome, operator};
use pod_relay::reverse::{RelayClose, SessionId, Settings, Wire, wire::Carrier};
use pod_relay_core::ssh::said;
use pod_relay_serve::ssh::reverse::carrier::{self, Again, Door, Link, NAME, Role};
use pod_tls::Trust;
use pod_ws::client::ConnectError;
use pod_ws::frame::{Frame, OPCODE_BINARY, OPCODE_TEXT};
use pod_ws::session::RelaySession;
use reverse_harness::{LIMIT, context, pattern};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, DuplexStream};
use tokio::task::JoinHandle;

const MIB: usize = 1 << 20;
/// Each direction of the stream: small, so that it fills.
const STREAM: usize = 64 * 1024;

/// Each session echoes what it takes.
struct Echo;

impl Handler for Echo {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        Box::pin(async {
            // Room for each byte of a session: the node closes one whose
            // local side lets more than its queue wait, and a loaded host
            // may hold the echo's task back; this test is the carrier's.
            let (ours, theirs) = tokio::io::duplex(4 * MIB);
            tokio::spawn(async move {
                let (mut r, mut w) = tokio::io::split(theirs);
                let _ = tokio::io::copy(&mut r, &mut w).await;
            });
            Ok(ours)
        })
    }
}

/// Each session stays open: its local side never ends nor speaks, and
/// `opened` hears that the node opened it.
struct Hold {
    opened: Arc<tokio::sync::Notify>,
}

impl Handler for Hold {
    type Stream = DuplexStream;

    fn open(&self, _id: SessionId) -> Opening<DuplexStream> {
        let opened = self.opened.clone();
        Box::pin(async move {
            let (ours, theirs) = tokio::io::duplex(1024);
            tokio::spawn(async move {
                let _held = theirs;
                std::future::pending::<()>().await
            });
            opened.notify_one();
            Ok(ours)
        })
    }
}

/// `pod-relay`'s node on `stream`, as a node of a carrier runs it: its
/// first frame, then its sessions until the stream ends.
async fn node<S: AsyncRead + AsyncWrite + Send + 'static>(stream: S) -> End {
    node_with(stream, Arc::new(Echo)).await
}

/// [`node`] with the sessions of `handler`.
async fn node_with<S: AsyncRead + AsyncWrite + Send + 'static, H: Handler>(stream: S, handler: Arc<H>) -> End {
    let session = carrier::node_socket(stream);
    carrier::greet(&session).await.expect("the node's first frame");
    let mut stop = Box::pin(std::future::pending::<()>());
    reverse::serve(session, handler, Settings::default(), &mut stop).await
}

/// A node on a new pipe: its task, and the client's end of the pipe.
fn new_node() -> (JoinHandle<End>, Link) {
    let (near, far) = tokio::io::duplex(STREAM);
    let link: Link = Box::new(near);
    (tokio::spawn(node(far)), link)
}

/// The role over `link`, with what it says in `said`.
fn door_over(link: Link, again: Option<Again>, said: &Arc<Mutex<Vec<String>>>) -> Door {
    let said = said.clone();
    let events: Arc<dyn Events> = Arc::new(move |event: Event| said.lock().unwrap().push(event.text));
    let role = Role::new("a pipe of the test", again, Some(events)).expect("a role");
    role.attach(link).expect("the node's socket");
    Door::of(role)
}

/// An operator's session through `door`: `sent` goes up and as much comes
/// back, then the input ends. Its outcome, and what came back.
async fn operate(door: Door, sent: Vec<u8>, limit: Duration) -> (Result<Outcome, ConnectError>, Vec<u8>) {
    let relay = Relay { host: NAME.into(), port: 0 };
    let ctx = context();
    let config = OperatorConfig {
        relay: &relay,
        name: NAME,
        connect_token: "",
        trust: &Trust::Default,
        ctx: &ctx,
        timeout: limit,
        limits: OperatorLimits::default(),
        wire: Wire::Carrier(Carrier::of(door)),
    };
    let (app, leg) = tokio::io::duplex(64 * 1024);
    let (mut r, mut w) = tokio::io::split(app);
    let want = sent.len();
    let carry = async {
        let writing = async {
            // A leg that never opened takes nothing.
            let _ = w.write_all(&sent).await;
            w
        };
        let reading = async {
            let (mut got, mut buf) = (Vec::new(), vec![0u8; 16 * 1024]);
            while got.len() < want {
                match r.read(&mut buf).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                }
            }
            got
        };
        let (mut w, got) = tokio::join!(writing, reading);
        let _ = w.shutdown().await;
        got
    };
    tokio::join!(operator::run(&config, leg), carry)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_sessions_of_2_mib_each_way_cross_a_carrier_whole() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (node, link) = new_node();
    let door = door_over(link, None, &said);
    let ((a, got_a), (b, got_b)) = tokio::time::timeout(4 * LIMIT, async {
        tokio::join!(operate(door, pattern(2 * MIB, 1), LIMIT), operate(door, pattern(2 * MIB, 2), LIMIT))
    })
    .await
    .expect("in time");
    let (a, b) = (a.expect("leg a"), b.expect("leg b"));
    assert_eq!(Sha256::digest(&got_a), Sha256::digest(pattern(2 * MIB, 1)), "session a: {a:?}");
    assert_eq!(Sha256::digest(&got_b), Sha256::digest(pattern(2 * MIB, 2)), "session b: {b:?}");
    assert!(a.is_success() && b.is_success(), "{a:?} {b:?}");
    // The client's end: the node hears its Close, and ends with 1000.
    door.role().close(LIMIT).await;
    let end = tokio::time::timeout(LIMIT, node).await.expect("the node ends").expect("the node's task");
    assert!(matches!(&end, End::Closed(RelayClose { code: 1000, .. })), "{end:?}");
    let said = said.lock().unwrap();
    assert!(!said.iter().any(|l| l.starts_with("reverse node closed")), "no fault of the node: {said:?}");
    let opens: Vec<&String> = said.iter().filter(|l| said::words(l) == "reverse open").collect();
    assert_eq!(opens.len(), 2, "{said:?}");
    // A carrier's client is the process's own, so none is named; the pair is.
    for line in opens {
        assert_eq!(said::field(line, "client"), Some("-"), "{line}");
        assert!(said::field(line, "pair").is_some(), "{line}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_that_the_client_was_given_has_one_life() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (node, link) = new_node();
    let door = door_over(link, None, &said);
    let (first, got) = operate(door, pattern(64 * 1024, 3), LIMIT).await;
    assert!(first.expect("the first leg").is_success(), "{got:?}");
    // The stream ends: its node goes, and its end of the pipe with it.
    node.abort();
    let deadline = tokio::time::Instant::now() + LIMIT;
    let refused = loop {
        match operate(door, Vec::new(), LIMIT).await.0 {
            Err(e) => break e,
            Ok(_) => assert!(tokio::time::Instant::now() < deadline, "a leg still opened"),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    // Final, as a new leg would meet it again, with no relay and no HTTP.
    assert!(matches!(&refused, ConnectError::Ended(_)), "{refused:?}");
    let said = refused.to_string();
    assert!(said.contains("a pipe of the test"), "{said}");
    assert!(!said.contains("the relay") && !said.contains("HTTP 410"), "{said}");
}

/// The role says whether its node is joined, so that a client of a stream
/// with one life ends with it: at once after the attach, and no more once
/// the stream ended.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_role_says_when_its_node_left_the_stream() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (node, link) = new_node();
    let door = door_over(link, None, &said);
    assert!(door.role().joined(), "the node's socket, joined at the attach");
    node.abort();
    let left = tokio::time::timeout(Duration::from_secs(5), async {
        while door.role().joined() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(left.is_ok(), "the role tells the end of the stream: {:?}", said.lock().unwrap());
}

/// A node that goes while a session of it is open takes the stream with
/// it: the role sees the end, and the next leg meets the end of a stream of
/// one life, not a wait for a node that reads nothing.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_that_goes_with_a_session_open_ends_the_stream() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let opened = Arc::new(tokio::sync::Notify::new());
    let (near, far) = tokio::io::duplex(STREAM);
    let node = tokio::spawn(node_with(far, Arc::new(Hold { opened: opened.clone() })));
    let door = door_over(Box::new(near), None, &said);
    let leg = tokio::spawn(operate(door, Vec::new(), LIMIT));
    tokio::time::timeout(LIMIT, opened.notified()).await.expect("the node opens the session");
    node.abort();
    let gone = tokio::time::timeout(Duration::from_secs(5), async {
        while !said.lock().unwrap().iter().any(|l| said::words(l) == "reverse node gone") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(gone.is_ok(), "the role sees the stream end: {:?}", said.lock().unwrap());
    let refused = operate(door, Vec::new(), Duration::from_secs(5)).await.0;
    assert!(matches!(&refused, Err(ConnectError::Ended(_))), "{refused:?}");
    leg.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_stream_that_the_client_started_is_started_again_for_the_next_leg() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (first_node, link) = new_node();
    let starts = Arc::new(AtomicUsize::new(0));
    let again: Again = {
        let starts = starts.clone();
        Box::new(move || -> Result<Link, String> {
            starts.fetch_add(1, Ordering::SeqCst);
            // The new node's task goes on by itself.
            let (_node, link) = new_node();
            Ok(link)
        })
    };
    let door = door_over(link, Some(again), &said);
    let (first, _) = operate(door, pattern(64 * 1024, 4), LIMIT).await;
    assert!(first.expect("the first leg").is_success());
    first_node.abort();
    // The first leg that finds the stream ended starts it again; one that
    // crossed the end may fail, as a lost leg does, and the next one goes.
    let deadline = tokio::time::Instant::now() + LIMIT;
    let got = loop {
        let (outcome, got) = operate(door, pattern(MIB, 6), LIMIT).await;
        if starts.load(Ordering::SeqCst) > 0 && outcome.as_ref().is_ok_and(Outcome::is_success) {
            break got;
        }
        assert!(tokio::time::Instant::now() < deadline, "no leg on a new stream: {outcome:?}");
        tokio::time::sleep(Duration::from_millis(50)).await;
    };
    assert_eq!(Sha256::digest(&got), Sha256::digest(pattern(MIB, 6)));
    assert_eq!(starts.load(Ordering::SeqCst), 1, "one new stream for the one that ended");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_node_that_has_not_read_the_stream_gets_its_hello_and_no_open() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (near, mut far) = tokio::io::duplex(STREAM);
    let door = door_over(Box::new(near), None, &said);
    let (outcome, _) = operate(door, Vec::new(), Duration::from_millis(300)).await;
    let refused = outcome.expect_err("no node read the stream");
    assert!(matches!(&refused, ConnectError::Timeout { .. }), "{refused:?}");
    // What the role wrote to the stream: its hello alone, which offers none
    // of the road's extensions.
    let mut buf = vec![0u8; 4096];
    let n = tokio::time::timeout(LIMIT, far.read(&mut buf)).await.expect("the role's hello").expect("a read");
    let text = String::from_utf8_lossy(&buf[..n]);
    assert!(text.contains("\"type\":\"hello\""), "{text}");
    assert!(!text.contains("\"open\""), "{text}");
}

#[tokio::test]
async fn the_role_of_a_carrier_takes_no_node_s_path() {
    let said = Arc::new(Mutex::new(Vec::new()));
    let (near, _far) = tokio::io::duplex(STREAM);
    let door = door_over(Box::new(near), None, &said);
    let path = pod_relay::relay::node_path(NAME).unwrap();
    let refused = door.role().open(&path, LIMIT).await.expect_err("a node's path");
    assert!(matches!(&refused, ConnectError::Config(why) if why.contains("operators' legs alone")), "{refused:?}");
}

/// The turns of the other tasks that a still count waits through: each step
/// of a task on the test's one thread takes one.
const QUIET_TURNS: usize = 1000;

/// The node's next text or binary frame on its socket.
async fn node_frame(node: &RelaySession<DuplexStream>) -> Frame {
    loop {
        let f = tokio::time::timeout(LIMIT, node.read_frame()).await.expect("a frame in time").expect("a frame");
        if f.opcode == OPCODE_TEXT || f.opcode == OPCODE_BINARY {
            return f;
        }
    }
}

async fn node_text(node: &RelaySession<DuplexStream>) -> serde_json::Value {
    let f = node_frame(node).await;
    assert_eq!(f.opcode, OPCODE_TEXT, "{:?}", String::from_utf8_lossy(&f.payload));
    serde_json::from_slice(&f.payload).expect("JSON")
}

/// An operator's leg of the carrier's role, once the node readied its
/// session: the leg, and the session's id as the node heard it.
async fn leg(role: &Role, node: &RelaySession<DuplexStream>) -> (RelaySession<DuplexStream>, String) {
    let path = pod_relay::relay::operator_path(NAME).unwrap();
    let leg = role.open(&path, LIMIT).await.expect("an operator's leg");
    let open = node_text(node).await;
    let id = open["id"].as_str().expect("an open with its id").to_string();
    node.send_text(&format!(r#"{{"type":"ready","id":"{id}"}}"#)).await.unwrap();
    let ready = tokio::time::timeout(LIMIT, leg.read_frame()).await.expect("ready in time").expect("ready");
    assert_eq!(ready.opcode, OPCODE_TEXT, "the operator's ready");
    (leg, id)
}

/// Until `count` stays still while each other task of this thread runs: its
/// sender waits, as each queue on its way is full.
async fn until_still(count: &AtomicUsize) {
    let (mut last, mut still) = (count.load(Ordering::SeqCst), 0);
    while still < QUIET_TURNS {
        tokio::task::yield_now().await;
        let now = count.load(Ordering::SeqCst);
        (last, still) = if now == last { (last, still + 1) } else { (now, 0) };
    }
}

/// The road's side of a node's socket on pipes with no kernel between, and
/// a node that reads nothing while operator A uploads: A's frames fill the
/// road's line to the node. Operator B's four bytes then reach the node
/// before 512 KiB more of A's; one queue for all would hold 1 MiB of A ahead
/// of them.
#[tokio::test]
async fn an_operators_bytes_reach_a_slow_node_before_anothers_backlog() {
    let role = Role::new("a test's pipe", None, None).expect("the carrier's role");
    let (link, node_end) = tokio::io::duplex(64 * 1024);
    role.attach(Box::new(link)).expect("the node's socket");
    let node = carrier::node_socket(node_end);
    carrier::greet(&node).await.unwrap();
    assert_eq!(node_text(&node).await["type"], "hello");
    let (a, id_a) = leg(&role, &node).await;
    let (b, id_b) = leg(&role, &node).await;
    let (a, sent) = (Arc::new(a), Arc::new(AtomicUsize::new(0)));
    let flood = {
        let (a, sent) = (a.clone(), sent.clone());
        tokio::spawn(async move {
            let payload = vec![b'a'; 60_000];
            for _ in 0..64 {
                if a.send_binary(&payload).await.is_err() {
                    return;
                }
                sent.fetch_add(1, Ordering::SeqCst);
            }
        })
    };
    until_still(&sent).await;
    let waited = sent.load(Ordering::SeqCst);
    assert!(waited < 64, "A's sender never waited: the road took 3.8 MB for a node that reads nothing");
    b.send_binary(b"to b").await.unwrap();
    let mut before = 0;
    loop {
        let f = node_frame(&node).await;
        assert_eq!(f.opcode, OPCODE_BINARY);
        let (id, payload) = f.payload.split_at(32);
        if id == id_b.as_bytes() {
            assert_eq!(payload, b"to b");
            break;
        }
        assert_eq!(id, id_a.as_bytes());
        before += payload.len();
        assert!(before < 512 * 1024, "{before} bytes of A came before B's four");
    }
    flood.abort();
}
