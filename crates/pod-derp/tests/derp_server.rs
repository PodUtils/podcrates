//! The server road (`pod_derp::server`, the feature `server`) over pipes in
//! memory: this crate's client through it over the WebSocket form, two
//! clients of derper's raw form (`Upgrade: DERP`) with a packet, a ping and
//! a newer login of one key, a refused key (`1008 not authorized`), a
//! member's node admitted by its Ed25519 key and reached by it, a copy
//! of a feed that admits nobody before its first answer and keeps its keys
//! after a failure, the three probes, and a planned stop: DERP's restart
//! frame, then the close `1012 relay restarting`. A node whose home stops so
//! connects again to the same home once it is back, after more failed tries
//! than move a node of a lost home; the planted node, which counts each try,
//! moves to the next server of its list.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use pod_core::entropy::OsEntropy;
use pod_core::{Class, Event, Events};
use pod_derp::conn::Setup;
use pod_derp::dial::{Dial, Dialing};
use pod_derp::far::{self, Roam};
use pod_derp::frame::{self, Decoder, Frame, NONCE};
use pod_derp::server::feed::{Answer, STALE};
use pod_derp::server::feed_task::{FeedTask, Fetch};
use pod_derp::server::{Admission, DerpServer, Feed};
use pod_derp::{Conn, Key, Names, Node, Secret, Server};
use pod_identity::Identity;
use pod_proxy::http::request::read_request;
use pod_session::Settings;
use pod_session::keep::Keeper;
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

const LIMIT: Duration = Duration::from_secs(20);
/// The failed tries while the home restarts: more than move a node.
const DOWN_TRIES: usize = far::MOVE_AFTER as usize + 1;

fn events() -> Arc<dyn Events> {
    Arc::new(|event: Event| eprintln!("server: {event}"))
}

fn server(admission: Admission) -> Arc<DerpServer> {
    let secret = Secret::random(&mut OsEntropy).unwrap();
    DerpServer::new(secret, admission, events(), Box::new(OsEntropy))
}

/// A server whose key is `seed`'s: the same after a restart.
fn server_of(seed: u8) -> Arc<DerpServer> {
    DerpServer::new(Secret::from_bytes([seed; 32]), Admission::Open, events(), Box::new(OsEntropy))
}

/// A pipe to `derp`, which reads the request's head and serves it.
fn connect(derp: &Arc<DerpServer>) -> DuplexStream {
    let (ours, mut theirs) = tokio::io::duplex(1 << 20);
    let derp = derp.clone();
    tokio::spawn(async move {
        let Ok((head, pending)) = read_request(&mut theirs, Vec::new()).await else { return };
        derp.request(theirs, &head, pending).await;
    });
    ours
}

/// A new empty directory of this test.
fn dir() -> PathBuf {
    pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-derp-server").expect("a temp dir")
}

/// A file that only its owner reads, as a bearer's.
fn secret_file(path: &std::path::Path, text: &str) {
    let _ = std::fs::remove_file(path);
    pod_core::files::replace(path, text.as_bytes(), pod_core::files::Mode::Private).unwrap();
}

fn nodekey(key: &Key) -> String {
    format!("nodekey:{}\n", key.hex())
}

/// A client of this crate over the WebSocket form.
async fn conn(derp: &Arc<DerpServer>, secret: Secret, serves: bool) -> Result<Conn, pod_core::Failure> {
    let setup = Setup { secret: Arc::new(secret), serves, events: events(), names: Names::default() };
    let server = Server::new("derp.test", 443).unwrap();
    Conn::start(server, Box::new(connect(derp)), setup).await
}

/// A client of derper's raw form, after its handshake.
struct Raw {
    io: DuplexStream,
    decoder: Decoder,
}

impl Raw {
    /// The upgrade and the handshake of `secret`; `None` when the server
    /// ends the connection before its info.
    async fn login(derp: &Arc<DerpServer>, secret: &Secret) -> Option<Raw> {
        let mut io = connect(derp);
        io.write_all(b"GET /derp HTTP/1.1\r\nHost: derp.test\r\nUpgrade: DERP\r\nConnection: Upgrade\r\n\r\n")
            .await
            .unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            let mut byte = [0u8; 1];
            io.read_exact(&mut byte).await.unwrap();
            head.push(byte[0]);
        }
        let head = String::from_utf8(head).unwrap();
        assert!(head.starts_with("HTTP/1.1 101 ") && head.contains(&derp.public().hex()), "{head}");
        let mut raw = Raw { io, decoder: Decoder::new() };
        let Some(Frame::ServerKey { key }) = raw.frame().await else { panic!("the server's key") };
        assert_eq!(key, derp.public().0);
        let sealed = secret.seal(&Key(key), br#"{"version":2}"#, [5; NONCE]);
        raw.io.write_all(&frame::client_info(&secret.public().0, &sealed)).await.unwrap();
        let Some(Frame::ServerInfo { sealed }) = raw.frame().await else { return None };
        assert_eq!(secret.open(&Key(key), &sealed).unwrap(), br#"{"version":2}"#);
        Some(raw)
    }

    /// The next frame; `None` at the end of the connection.
    async fn frame(&mut self) -> Option<Frame> {
        let mut chunk = [0u8; 4096];
        loop {
            if let Some(frame) = self.decoder.decode().unwrap() {
                return Some(frame);
            }
            let n = tokio::time::timeout(LIMIT, self.io.read(&mut chunk)).await.expect("within the limit").ok()?;
            if n == 0 {
                return None;
            }
            self.decoder.push(&chunk[..n]);
        }
    }
}

#[tokio::test]
async fn a_client_of_this_crate_reaches_a_node_through_the_websocket_form() {
    let (node_secret, client_secret) = (Secret::from_bytes([1; 32]), Secret::from_bytes([2; 32]));
    let dir = dir();
    let file = dir.join("keys");
    std::fs::write(&file, nodekey(&node_secret.public()) + &nodekey(&client_secret.public())).unwrap();
    let derp = server(Admission::File(file));
    let node_key = node_secret.public();
    let node = conn(&derp, node_secret, true).await.expect("the node logs in");
    let client = conn(&derp, client_secret, false).await.expect("the client logs in");
    assert_eq!(client.server_key(), derp.public());
    assert_eq!(derp.connected(), 2);
    let mut link = client.open_link(node_key, &mut OsEntropy).unwrap();
    let accepting = async { tokio::time::timeout(LIMIT, node.accept()).await.unwrap().expect("a link") };
    let (mut far, opened) = tokio::join!(accepting, tokio::time::timeout(LIMIT, link.opened()));
    opened.unwrap().unwrap();
    link.write_all(b"hello over derp").await.unwrap();
    let mut got = [0u8; 15];
    tokio::time::timeout(LIMIT, far.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"hello over derp");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_client_with_only_a_member_s_ed25519_key_reaches_its_node_and_a_stranger_node_is_refused() {
    // Made-up seeds: the member, a node that is not a member, the client.
    let (member, stranger) = (Identity::from_seed(&[5; 32]), Identity::from_seed(&[6; 32]));
    let client_secret = Secret::from_bytes([2; 32]);
    let dir = dir();
    let file = dir.join("keys");
    let list = format!("{} node://lab\n{}", member.public().openssh(), nodekey(&client_secret.public()));
    std::fs::write(&file, list).unwrap();
    let derp = server(Admission::File(file));
    let refused = conn(&derp, Secret::of_node(&stranger), true).await.err().expect("a refusal");
    assert!(refused.to_string().contains("1008 not authorized"), "{refused}");
    let node = conn(&derp, Secret::of_node(&member), true).await.expect("the member's node logs in");
    let client = conn(&derp, client_secret, false).await.expect("the client logs in");
    // The client has the member's Ed25519 key alone, as the net's document
    // names it.
    let to = Key::of_member(&member.public()).expect("a key of the curve");
    let mut link = client.open_link(to, &mut OsEntropy).unwrap();
    let accepting = async { tokio::time::timeout(LIMIT, node.accept()).await.unwrap().expect("a link") };
    let (mut far, opened) = tokio::join!(accepting, tokio::time::timeout(LIMIT, link.opened()));
    opened.unwrap().unwrap();
    link.write_all(b"member").await.unwrap();
    let mut got = [0u8; 6];
    tokio::time::timeout(LIMIT, far.read_exact(&mut got)).await.unwrap().unwrap();
    assert_eq!(&got, b"member");
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn a_key_that_the_list_does_not_name_is_closed_with_1008_not_authorized() {
    let dir = dir();
    let file = dir.join("keys");
    std::fs::write(&file, "# nobody\n").unwrap();
    let derp = server(Admission::File(file.clone()));
    let refused = conn(&derp, Secret::from_bytes([3; 32]), false).await.err().expect("a refusal");
    assert_eq!(refused.class, Class::Refused, "{refused}");
    assert!(refused.to_string().contains("1008 not authorized"), "{refused}");
    assert!(Raw::login(&derp, &Secret::from_bytes([3; 32])).await.is_none(), "the raw form ends with no word");
    // A key added to the file goes in with no restart.
    std::fs::write(&file, nodekey(&Secret::from_bytes([3; 32]).public())).unwrap();
    assert!(Raw::login(&derp, &Secret::from_bytes([3; 32])).await.is_some());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn two_clients_of_the_raw_form_exchange_a_packet_and_a_ping() {
    let derp = server(Admission::Open);
    let (a, b) = (Secret::from_bytes([4; 32]), Secret::from_bytes([5; 32]));
    let mut ra = Raw::login(&derp, &a).await.unwrap();
    let mut rb = Raw::login(&derp, &b).await.unwrap();
    ra.io.write_all(&frame::send_packet(&b.public().0, b"wireguard")).await.unwrap();
    assert_eq!(rb.frame().await, Some(Frame::RecvPacket { src: a.public().0, packet: b"wireguard".to_vec() }));
    rb.io.write_all(&frame::ping(*b"12345678")).await.unwrap();
    assert_eq!(rb.frame().await, Some(Frame::Pong(*b"12345678")));
    // A newer login of A takes its key; the older connection ends.
    let mut newer = Raw::login(&derp, &a).await.unwrap();
    assert_eq!(ra.frame().await, None, "the older connection of the key ends");
    rb.io.write_all(&frame::send_packet(&a.public().0, b"to the newer")).await.unwrap();
    assert_eq!(newer.frame().await, Some(Frame::RecvPacket { src: b.public().0, packet: b"to the newer".to_vec() }));
}

#[tokio::test]
async fn a_planned_stop_sends_the_restart_frame_then_closes_each_form_with_1012() {
    use pod_relay_core::stop::derp::{RECONNECT_MS, TRY_MS};
    let derp = server(Admission::Open);
    let ws = conn(&derp, Secret::from_bytes([8; 32]), false).await.expect("the WebSocket form logs in");
    let mut raw = Raw::login(&derp, &Secret::from_bytes([9; 32])).await.expect("the raw form logs in");
    assert_eq!(derp.connected(), 2);
    let clients = async {
        let restarting = Frame::Restarting { reconnect_ms: RECONNECT_MS, total_ms: TRY_MS };
        assert_eq!(raw.frame().await, Some(restarting));
        assert_eq!(raw.frame().await, None, "the raw form ends after the frame, with no word");
        drop(raw);
        let why = tokio::time::timeout(LIMIT, ws.ended()).await.expect("within the limit");
        assert!(why.contains("restarts") && why.contains(&format!("{RECONNECT_MS} ms")), "{why}");
        ws.close();
    };
    let (ended, ()) = tokio::join!(derp.stop(LIMIT), clients);
    assert!(ended, "each link ended within the wait");
    assert_eq!(derp.connected(), 0);
    let late = conn(&derp, Secret::from_bytes([10; 32]), false).await.err().expect("a login after the stop began");
    assert!(late.to_string().contains("1012 relay restarting"), "{late}");
}

/// Until `done`, within the limit.
async fn until(what: &str, done: impl Fn() -> bool) {
    let wait = async {
        while !done() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    tokio::time::timeout(LIMIT, wait).await.unwrap_or_else(|_| panic!("{what} within the limit"));
}

/// The home of a node, a.test, stops with the restart frame; its new
/// process takes no connection for more tries than move a node, then takes
/// them. The node connects again to a.test, and b.test of its list sees no
/// try.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_node_whose_home_restarts_connects_again_to_it_and_does_not_move() {
    let (old, b) = (server_of(0x11), server_of(0x12));
    let home: Arc<Mutex<Option<Arc<DerpServer>>>> = Arc::new(Mutex::new(Some(old.clone())));
    let (refused, at_b) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let dial: Dial = {
        let (home, refused, at_b, b) = (home.clone(), refused.clone(), at_b.clone(), b.clone());
        Arc::new(move |server: &Server| -> Dialing {
            let io = if server.host == "b.test" {
                at_b.fetch_add(1, Ordering::SeqCst);
                Ok(Box::new(connect(&b)) as pod_derp::dial::BoxIo)
            } else if let Some(derp) = home.lock().unwrap().as_ref() {
                Ok(Box::new(connect(derp)) as pod_derp::dial::BoxIo)
            } else {
                refused.fetch_add(1, Ordering::SeqCst);
                Err(pod_core::Failure::new(pod_core::Stage::Connect, Class::Unavailable, "a.test: connection refused"))
            };
            Box::pin(async move { io })
        })
    };
    let online = Arc::new(AtomicUsize::new(0));
    let sink: Arc<dyn Events> = {
        let online = online.clone();
        Arc::new(move |event: Event| {
            if event.kind == far::ONLINE {
                online.fetch_add(1, Ordering::SeqCst);
            }
            eprintln!("node: {event}");
        })
    };
    let (at_a, b_server) = (Server::new("a.test", 443).unwrap(), Server::new("b.test", 443).unwrap());
    let secret = Arc::new(Secret::from_bytes([0x13; 32]));
    let node = Node { secret, server: at_a.clone(), dial, events: sink, names: Names::default() };
    let first = far::connect(&node).await.expect("the node at a.test");
    let (moved, mut heard) = tokio::sync::mpsc::unbounded_channel();
    let roam = Roam {
        servers: vec![at_a, b_server],
        moved: Arc::new(move |server: &Server| {
            let _ = moved.send(server.clone());
        }),
    };
    let settings = Settings { features: pod_derp::FEATURES, ..Settings::default() };
    let keeper = Arc::new(Keeper::new(settings.resume_deadline));
    let open = || async { Ok::<_, String>(tokio::io::duplex(1024).0) };
    let serving = tokio::spawn(far::serve_roaming(node, roam, Some(first), settings, 1 << 20, open, keeper));
    until("the node online", || online.load(Ordering::SeqCst) == 1).await;
    *home.lock().unwrap() = None;
    assert!(old.stop(LIMIT).await, "the node ended within the wait");
    let tried = || refused.load(Ordering::SeqCst) >= DOWN_TRIES || at_b.load(Ordering::SeqCst) > 0;
    until("the failed tries, or a move", tried).await;
    *home.lock().unwrap() = Some(server_of(0x11));
    until("the node online again", || online.load(Ordering::SeqCst) >= 2).await;
    assert!(heard.try_recv().is_err(), "the node moved from a home that restarts");
    assert_eq!(at_b.load(Ordering::SeqCst), 0, "the node tried b.test");
    serving.abort();
}

/// The headers of one ask.
type Headers = Vec<(&'static str, String)>;

/// A fetch that gives the answers of `answers` in turn, then fails.
fn fetch_of(answers: Vec<Result<Answer, String>>) -> (Fetch, Arc<Mutex<Vec<Headers>>>) {
    let queue = Arc::new(Mutex::new(answers.into_iter()));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let fetch: Fetch = Arc::new(move |headers| {
        seen.lock().unwrap().push(headers);
        let next = queue.lock().unwrap().next().unwrap_or_else(|| Err("no more answers".into()));
        Box::pin(async move { next })
    });
    (fetch, asked)
}

#[tokio::test]
async fn a_feed_s_copy_admits_nobody_before_its_first_answer_and_keeps_its_keys_after_a_failure() {
    let dir = dir();
    let (file, token) = (dir.join("keys"), dir.join("bearer"));
    secret_file(&token, "bearer-of-test\n");
    let a = Secret::from_bytes([6; 32]);
    let derp = server(Admission::Fetched { file: file.clone(), stale: STALE });
    assert!(!derp.ready(), "fail closed until the first answer");
    assert!(Raw::login(&derp, &a).await.is_none());
    let list = Answer { status: 200, reason: "OK".into(), headers: vec![], body: nodekey(&a.public()).into_bytes() };
    let gone = Answer { status: 503, reason: "Service Unavailable".into(), ..Answer::default() };
    let (fetch, asked) = fetch_of(vec![Ok(list), Ok(gone)]);
    let task = FeedTask { feed: Arc::new(Mutex::new(Feed::new("https://ts.test/...", STALE))), file, token, fetch };
    assert!(task.once().await.say.is_some());
    assert!(derp.ready());
    assert!(Raw::login(&derp, &a).await.is_some(), "the first answer admits its key");
    // The bearer is read again for each ask.
    secret_file(&task.token, "another-bearer-of-test\n");
    let failed = task.once().await;
    assert!(failed.say.unwrap().text.contains("HTTP 503"));
    assert!(Raw::login(&derp, &a).await.is_some(), "a 503 keeps the copy");
    let asked = asked.lock().unwrap();
    assert!(asked[0].contains(&("Authorization", "Bearer bearer-of-test".into())));
    assert!(asked[1].contains(&("Authorization", "Bearer another-bearer-of-test".into())));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_three_probes_answer_on_the_server_road() {
    let derp = server(Admission::Open);
    for (path, status) in [("/derp/probe", "200"), ("/derp/latency-check", "200"), ("/generate_204", "204")] {
        let mut io = connect(&derp);
        io.write_all(format!("GET {path} HTTP/1.1\r\nHost: derp.test\r\n\r\n").as_bytes()).await.unwrap();
        let mut answer = String::new();
        tokio::time::timeout(LIMIT, io.read_to_string(&mut answer)).await.unwrap().unwrap();
        assert!(answer.starts_with(&format!("HTTP/1.1 {status} ")), "{path}: {answer}");
    }
}
