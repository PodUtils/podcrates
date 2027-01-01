//! `podportal node` and `podportal connect`, each a process of its own, at a
//! relay of this test over TLS: the bytes over lost links, the owner of the
//! target at each session, the exit codes with their promise, the end of the
//! pair in the node's words, and no name of the relay in any of them.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::os::fd::OwnedFd;
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::limit;
use pod_relay::pair::{self, Pair, given};
use pod_relay::relay::Relay;
use pod_relay_core::ssh::pairs::{Made, Wish};
use pod_relay_serve::ssh::{Ssh, now_ms, request};
use serde_json::{Value, json};
use server::{Dir, podportal};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::{TcpListener, TcpStream};

const MIB: usize = 1 << 20;

/// A relay on the loopback, whose links the test can cut.
struct Road {
    dir: Dir,
    port: u16,
    ssh: Arc<Ssh>,
    links: Arc<Mutex<Vec<tokio::task::JoinHandle<()>>>>,
}

impl Road {
    async fn start(tag: &str) -> Road {
        let dir = Dir::new(tag);
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).unwrap();
        let mut params = rcgen::CertificateParams::new(vec!["relay.test".to_string()]).unwrap();
        params.subject_alt_names.push(rcgen::SanType::IpAddress([127, 0, 0, 1].into()));
        let cert = params.self_signed(&key).unwrap().pem();
        std::fs::write(dir.path("roots.pem"), &cert).unwrap();
        let pair = pod_tls::server::certified(cert.as_bytes(), key.serialize_pem().as_bytes()).unwrap();
        let served = pod_tls::server::Served::new(None);
        served.set(pair);
        let provider = Arc::new(pod_tls::crypto::ring_classical());
        let acceptor = pod_tls::server::acceptor_for(provider, served, &[pod_tls::server::HTTP1]).unwrap();
        let ssh = Arc::new(Ssh::new(Vec::new(), Arc::new(|_: pod_core::Event| {})).unwrap());
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (behind, road) = (listener.local_addr().unwrap(), ssh.clone());
        tokio::spawn(async move {
            while let Ok((tcp, from)) = listener.accept().await {
                let (acceptor, road) = (acceptor.clone(), road.clone());
                tokio::spawn(async move {
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        request::serve_connection(tls, road, None, Some(from.ip())).await;
                    }
                });
            }
        });
        // The way to it, whose links the test ends.
        let way = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (port, links) = (way.local_addr().unwrap().port(), Arc::new(Mutex::new(Vec::new())));
        let kept = links.clone();
        tokio::spawn(async move {
            while let Ok((mut near, _)) = way.accept().await {
                let link = tokio::spawn(async move {
                    if let Ok(mut far) = TcpStream::connect(behind).await {
                        let _ = tokio::io::copy_bidirectional(&mut near, &mut far).await;
                    }
                });
                kept.lock().unwrap().push(link);
            }
        });
        Road { dir, port, ssh, links }
    }

    /// End each link that is open, with no Close.
    fn cut(&self) {
        for link in self.links.lock().unwrap().drain(..) {
            link.abort();
        }
    }

    fn pair(&self, life_ms: Option<u64>) -> (Made, Pair) {
        let made = self.ssh.pairs.make_as(now_ms(), &Wish { life_ms, ..Wish::default() }, None).unwrap();
        let body = json!({ "name": made.name, "node_token": made.node, "connect_token": made.connect,
            "stop_token": made.stop, "expires": made.expires_ms });
        let relay = Relay { host: "127.0.0.1".into(), port: self.port };
        let pair = pair::parse(&relay, body.to_string().as_bytes(), now_ms() as i64).unwrap();
        (made, pair)
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut command = podportal(args);
        command.env("SSL_CERT_FILE", self.dir.path("roots.pem"));
        for name in ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"] {
            command.env_remove(name);
        }
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        command
    }

    /// A node of `pair`, which gets its part on the standard input, once it is
    /// ready: its lines come after.
    fn node(&self, pair: &Pair, args: &[&str]) -> Node {
        let file = PathBuf::from(self.dir.path(&format!("{}.node", pair.name)));
        given::write_node_file(&file, pair).unwrap();
        let part = std::fs::read(&file).unwrap();
        let mut child = self.command(&[&["node", "--pair-file", "-", "--json"], args].concat()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(&part).unwrap();
        let mut node = Node { lines: BufReader::new(child.stdout.take().unwrap()), child: Ended(child) };
        let ready = node.line();
        assert_eq!((&ready["event"], &ready["pair"]), (&json!("ready"), &json!(pair.name)), "{ready}");
        node
    }

    fn connect(&self, pair: &Pair, input: Stdio, flags: &[&str]) -> Ended {
        let file = PathBuf::from(self.dir.path("operator"));
        let _ = std::fs::remove_file(&file);
        pair::write_operator_file(&file, pair).unwrap();
        let mut command = self.command(&[&["connect", "--pair-file", file.to_str().unwrap()], flags].concat());
        Ended(command.stdin(input).spawn().unwrap())
    }
}

/// A child that ends with its test.
struct Ended(Child);

impl Ended {
    /// Its exit code and its error output, which names no relay.
    fn end(&mut self) -> (Option<i32>, String) {
        let until = Instant::now() + limit();
        let status = loop {
            if let Some(status) = self.0.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < until, "the program does not end");
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut said = String::new();
        self.0.stderr.take().unwrap().read_to_string(&mut said).unwrap();
        assert!(!said.contains("127.0.0.1") && !said.contains("operator.json"), "{said}");
        (status.code(), said)
    }
}

impl Drop for Ended {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Node {
    child: Ended,
    lines: BufReader<ChildStdout>,
}

impl Node {
    fn line(&mut self) -> Value {
        let mut line = String::new();
        self.lines.read_line(&mut line).unwrap();
        assert!(!line.contains("127.0.0.1"), "{line}");
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line:?}"))
    }

    /// The next line of `event`.
    fn until(&mut self, event: &str) -> Value {
        loop {
            let line = self.line();
            if line["event"] == event {
                return line;
            }
        }
    }
}

/// An echo of this process, and an owner file that names it.
async fn echo() -> (u16, Value) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = listener.accept().await {
            tokio::spawn(async move {
                let mut part = vec![0; 1 << 16];
                while let Ok(n @ 1..) = tcp.read(&mut part).await {
                    if tcp.write_all(&part[..n]).await.is_err() {
                        return;
                    }
                }
                let _ = tcp.shutdown().await;
            });
        }
    });
    let pid = std::process::id();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = pod_core::proc_stat::after_name(&stat).unwrap()[19].to_string();
    (port, json!({ "port": port, "pid": pid, "birth": start }))
}

fn emulated() -> bool {
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user writes a /proc/PID/stat of its own");
        return true;
    }
    false
}

/// Write the owner file whole, as its supervisor does.
fn owned_by(file: &str, owner: &Value) {
    pod_core::files::replace_private(file.as_ref(), owner.to_string().as_bytes(), 0o600, false).unwrap();
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len as u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect()
}

/// The exit code and the words of an operator of `pair` with the first line of
/// SSH on its input, and what it left there.
fn spent(road: &Road, pair: &Pair, flags: &[&str]) -> (Option<i32>, String, String) {
    let (mut reader, mut writer) = std::io::pipe().unwrap();
    writer.write_all(b"SSH-2.0-test\r\n").unwrap();
    drop(writer);
    let input: OwnedFd = reader.try_clone().unwrap().into();
    let mut operator = road.connect(pair, input.into(), flags);
    let mut out = Vec::new();
    operator.0.stdout.take().unwrap().read_to_end(&mut out).unwrap();
    assert!(out.is_empty());
    let (ended, said) = operator.end();
    let mut left = String::new();
    reader.read_to_string(&mut left).unwrap();
    (ended, said, left)
}

/// The bytes come back whole over cuts of each link, and exit 0 follows the end
/// of the input. A new owner of the target needs no new pair: the next session
/// has it, and a wrong owner gets none.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_whole_over_cuts_and_its_target_is_checked_each_time() {
    pod_testkit::need_loopback!();
    if emulated() {
        return;
    }
    let road = Road::start("portal-node-bytes").await;
    let (_, pair) = road.pair(None);
    let (port, owner) = echo().await;
    let (file, to) = (road.dir.path("owner.json"), format!("127.0.0.1:{port}"));
    owned_by(&file, &owner);
    let mut node = road.node(&pair, &["--to", &to, "--to-owner", &file, "--sessions", "4", "--keep", "60s"]);

    let mut operator = road.connect(&pair, Stdio::piped(), &[]);
    let (mut input, mut output) = (operator.0.stdin.take().unwrap(), operator.0.stdout.take().unwrap());
    let sent = pattern(24 * MIB);
    let all = sent.clone();
    let writer = std::thread::spawn(move || input.write_all(&all).map(|()| drop(input)));
    let mut back = vec![0; sent.len()];
    let (first, rest) = back.split_at_mut(4 * MIB);
    let mut read = |part: &mut [u8]| {
        if let Err(e) = output.read_exact(part) {
            panic!("{e}: {:?}", operator.end());
        }
    };
    read(first);
    for part in rest.chunks_mut(8 * MIB) {
        road.cut();
        read(part);
    }
    assert_eq!(output.read(&mut [0]).unwrap(), 0, "the end of the output");
    writer.join().unwrap().unwrap();
    assert!(back == sent, "the bytes differ");
    assert_eq!(operator.end(), (Some(0), String::new()));
    assert!(node.until("down")["why"].is_string());
    node.until("up");

    let mut gone = owner.clone();
    gone["birth"] = json!("1");
    for (wrong, code) in [
        (gone, "owner_changed"),
        (json!({}), "owner_file_bad"),
        (json!({ "port": 1, "pid": 1, "birth": "1" }), "owner_changed"),
    ] {
        owned_by(&file, &wrong);
        let mut operator = road.connect(&pair, Stdio::null(), &[]);
        let (ended, said) = operator.end();
        assert!(ended != Some(0) && said.contains(code), "{wrong}: {ended:?} {said}");
    }
    owned_by(&file, &owner);
    let mut operator = road.connect(&pair, Stdio::piped(), &[]);
    operator.0.stdin.take().unwrap().write_all(b"again").unwrap();
    let mut said = String::new();
    operator.0.stdout.take().unwrap().read_to_string(&mut said).unwrap();
    assert_eq!((said.as_str(), operator.end().0), ("again", Some(0)));
}

/// Each failure before the first byte has the code of its cause, with the input
/// untouched and no output. After it, the code is 74.
#[tokio::test(flavor = "multi_thread")]
async fn a_code_of_a_cause_says_that_no_byte_moved() {
    pod_testkit::need_loopback!();
    let road = Road::start("portal-connect-codes").await;
    let (port, _) = echo().await;
    let to = format!("127.0.0.1:{port}");
    let (_, absent) = road.pair(None);
    let (gone, stopped) = road.pair(None);
    road.ssh.pairs.end(&gone.name, 1001, "operator stopped reverse relay");
    let (_, mut nowhere) = road.pair(None);
    nowhere.relay.port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    for (pair, code, cause) in [(&absent, 75, "tempfail"), (&stopped, 77, "refused"), (&nowhere, 69, "unavailable")] {
        let (ended, said, left) = spent(&road, pair, &["--hold-stdin"]);
        assert_eq!((ended, left.as_str()), (Some(code), "SSH-2.0-test\r\n"), "the input is untouched: {said}");
        assert!(!said.contains("cause="), "{said}");
        // The line was read for the opening: the code makes no promise. A port
        // that refuses at once can be before the read.
        let (ended, said, left) = spent(&road, pair, &[]);
        if code == 69 && ended == Some(code) {
            assert_eq!(left, "SSH-2.0-test\r\n", "{said}");
        } else {
            assert_eq!((ended, left.as_str()), (Some(74), ""), "{said}");
            assert!(said.contains(&format!("cause={cause};")), "{said}");
        }
        // An input with no byte yet gave none.
        let mut idle = road.connect(pair, Stdio::piped(), &[]);
        let (_open, (ended, said)) = (idle.0.stdin.take(), idle.end());
        assert_eq!(ended, Some(code), "{said}");
    }
    let mut bad = road.command(&["connect"]);
    let mut bad = Ended(bad.env("PODPORTAL_PAIR", "{}").spawn().unwrap());
    assert_eq!(bad.end().0, Some(78));
    let mut bad = Ended(road.command(&["connect", "--pair-file", "-"]).spawn().unwrap());
    assert_eq!(bad.end().0, Some(64));

    let (made, pair) = road.pair(None);
    let mut node = road.node(&pair, &["--to", &to]);
    let mut operator = road.connect(&pair, Stdio::piped(), &[]);
    let mut input = operator.0.stdin.take().unwrap();
    input.write_all(b"one").unwrap();
    operator.0.stdout.as_mut().unwrap().read_exact(&mut [0; 3]).unwrap();
    road.ssh.pairs.end(&made.name, 1001, "operator stopped reverse relay");
    let (ended, said) = operator.end();
    assert!(ended == Some(74) && said.contains("cause=refused;"), "{ended:?} {said}");
    let (ended, said) = node.child.end();
    assert!(ended == Some(77) && said.contains("the owner ended the pair"), "{ended:?} {said}");
}

/// A signal ends the session at the node too: its one place is free for the next
/// operator at once, though the node keeps a lost one for 10 minutes.
#[tokio::test(flavor = "multi_thread")]
async fn a_signal_frees_the_place_of_the_session() {
    pod_testkit::need_loopback!();
    let road = Road::start("portal-connect-signal").await;
    let (_, pair) = road.pair(None);
    let (port, _) = echo().await;
    let _node = road.node(&pair, &["--to", &format!("127.0.0.1:{port}"), "--sessions", "1"]);
    for signal in [libc::SIGHUP, libc::SIGTERM, libc::SIGINT, 0] {
        let mut operator = road.connect(&pair, Stdio::piped(), &[]);
        let mut input = operator.0.stdin.take().unwrap();
        input.write_all(b"one").unwrap();
        let read = operator.0.stdout.as_mut().unwrap().read_exact(&mut [0; 3]);
        assert!(read.is_ok(), "{signal}: {:?}", operator.end());
        if signal == 0 {
            drop(input);
        } else {
            // SAFETY: a signal to a child that this test holds.
            assert_eq!(unsafe { libc::kill(operator.0.id() as i32, signal) }, 0);
        }
        assert_eq!(operator.end(), (Some(0), String::new()), "{signal}");
    }
}

/// The one place is free after a signal in the middle of a bulk copy, whose bytes
/// fill each buffer, and after one at any moment of the start.
#[tokio::test(flavor = "multi_thread")]
async fn a_signal_in_a_bulk_copy_or_in_the_start_frees_the_place() {
    pod_testkit::need_loopback!();
    let road = Road::start("portal-connect-signals").await;
    let (_, pair) = road.pair(None);
    let (port, _) = echo().await;
    let _node = road.node(&pair, &["--to", &format!("127.0.0.1:{port}"), "--sessions", "1"]);
    let signal = |operator: &Ended, signal| {
        // SAFETY: a signal to a child that this test holds.
        assert_eq!(unsafe { libc::kill(operator.0.id() as i32, signal) }, 0);
    };
    let free = |after: &str| {
        let mut next = road.connect(&pair, Stdio::piped(), &["--hold-stdin"]);
        next.0.stdin.take().unwrap().write_all(b"next").unwrap();
        let mut back = String::new();
        next.0.stdout.take().unwrap().read_to_string(&mut back).unwrap();
        assert_eq!((back.as_str(), next.end()), ("next", (Some(0), String::new())), "{after}");
    };
    for flags in [&[][..], &["--hold-stdin"]] {
        let zero = std::fs::File::open("/dev/zero").unwrap();
        let mut operator = road.connect(&pair, zero.into(), flags);
        let mut out = operator.0.stdout.take().unwrap();
        out.read_exact(&mut vec![0; 8 * MIB]).unwrap();
        let rest = std::thread::spawn(move || std::io::copy(&mut out, &mut std::io::sink()));
        // As at Ctrl-C: the terminal sends one, and then the SSH client.
        signal(&operator, libc::SIGINT);
        signal(&operator, libc::SIGHUP);
        // 74 on a slow host alone: its last bytes take more than 5 s.
        let (ended, said) = operator.end();
        assert!(ended == Some(0) || said.contains("did not end after the signal"), "{flags:?}: {ended:?} {said}");
        rest.join().unwrap().unwrap();
        free("a bulk copy");
    }
    for wait in 0..24 {
        let mut operator = road.connect(&pair, Stdio::piped(), &[]);
        let _ = operator.0.stdin.as_mut().unwrap().write_all(b"SSH-2.0-start\r\n");
        std::thread::sleep(Duration::from_millis(5 * wait));
        // No SIGHUP: under nohup it is ignored until the program takes it.
        signal(&operator, libc::SIGTERM);
        operator.end();
        free(&format!("a signal after {} ms", 5 * wait));
    }
}

/// A target that sends on, and an operator that ends: its reader goes, as that of
/// an SSH client that was killed, or a signal comes and nobody reads the output.
/// The node has the end each time, and its one place is free.
#[tokio::test(flavor = "multi_thread")]
async fn the_node_hears_the_end_of_a_session_whose_target_sends_on() {
    pod_testkit::need_loopback!();
    let road = Road::start("portal-connect-sends-on").await;
    let (_, pair) = road.pair(None);
    let source = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let to = format!("127.0.0.1:{}", source.local_addr().unwrap().port());
    tokio::spawn(async move {
        while let Ok((mut tcp, _)) = source.accept().await {
            tokio::spawn(async move { while tcp.write_all(&[7; 4096]).await.is_ok() {} });
        }
    });
    let _node = road.node(&pair, &["--to", &to, "--sessions", "1"]);
    for signal in [false, false, true, false] {
        let mut operator = road.connect(&pair, Stdio::piped(), &[]);
        let mut out = operator.0.stdout.take().unwrap();
        out.read_exact(&mut vec![0; 8 * MIB]).unwrap();
        if !signal {
            drop(out);
            assert_eq!(operator.end(), (Some(0), String::new()));
            continue;
        }
        // SAFETY: a signal to a child that this test holds.
        assert_eq!(unsafe { libc::kill(operator.0.id() as i32, libc::SIGTERM) }, 0);
        let (ended, said) = operator.end();
        assert!(ended == Some(74) && said.contains("did not end after the signal"), "{ended:?} {said}");
    }
}

/// The node says the end of its pair as it is now: a renewal moves it, and a
/// fixed one stays. The state file has it, and says at the end that no operator
/// reaches the node.
#[tokio::test(flavor = "multi_thread")]
async fn the_node_says_the_end_of_its_pair() {
    pod_testkit::need_loopback!();
    let road = Road::start("portal-node-state").await;
    let (port, _) = echo().await;
    let to = format!("127.0.0.1:{port}");
    let state = |file: &str| -> Value { serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap() };
    let (made, pair) = road.pair(Some(3_600_000));
    let file = road.dir.path("fixed.json");
    let mut node = road.node(&pair, &["--to", &to, "--status-file", &file]);
    let now = state(&file);
    assert_eq!((&now["expires"], &now["online"]), (&json!(made.expires_ms), &json!(true)), "{now}");
    assert_eq!(now["pid"], node.child.0.id());
    // SAFETY: a signal to a child that this test holds.
    assert_eq!(unsafe { libc::kill(node.child.0.id() as i32, libc::SIGTERM) }, 0);
    assert_eq!(node.child.end().0, Some(0));
    assert_eq!(state(&file)["online"], false);

    // A pair past the half of its life: the node renews it soon.
    let (made, pair) = road.pair(None);
    let pair = pair.with_expiry(now_ms() as i64 + 60_000);
    let file = road.dir.path("moved.json");
    let mut node = road.node(&pair, &["--to", &to, "--status-file", &file]);
    let renewed = node.until("renewed");
    assert!(renewed["expires"].as_u64().unwrap() >= made.expires_ms, "{renewed}");
    assert_eq!(state(&file)["expires"], renewed["expires"]);
}
