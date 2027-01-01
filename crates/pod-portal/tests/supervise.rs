//! `serve --supervise`: the parent that starts the server again, its port, its
//! signals, and what it does not hold.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use std::io::{Read as _, Seek as _, SeekFrom};
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use common::{TOKEN, ask, echo, good, soon};
use server::{Dir, Server, answers, made, podportal, run};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

/// A supervisor whose server ends with the test too.
struct Supervised(Server);

impl Supervised {
    fn new(args: &[&str]) -> Supervised {
        Supervised(Server::new(&[args, &["--supervise"]].concat(), &[("PODPORTAL_TOKEN", TOKEN)]))
    }

    fn after(at: SocketAddr, args: &[&str]) -> Supervised {
        Supervised(Server::after(at, &[args, &["--supervise"]].concat()))
    }

    fn pid(&self) -> u32 {
        self.0.child.id()
    }

    /// The status of the server that this supervisor started after `before`.
    async fn next(&self, socket: &str, before: u32) -> pod_portal::Status {
        soon("the next server", async {
            loop {
                let (code, json, _) = run(&["status", "--socket", socket, "--json"]);
                if code == Some(0) {
                    let status: pod_portal::Status = serde_json::from_str(&json).unwrap();
                    if status.started.supervisor == Some(self.pid()) && status.pid != before {
                        return status;
                    }
                }
                tokio::time::sleep(Duration::from_millis(2)).await;
            }
        })
        .await
    }
}

impl Drop for Supervised {
    fn drop(&mut self) {
        let end = Instant::now() + Duration::from_secs(5);
        while self.0.child.try_wait().is_ok_and(|status| status.is_none()) && Instant::now() < end {
            // The second signal cuts the drain.
            kill(self.0.child.id(), libc::SIGTERM);
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

fn kill(pid: u32, signal: i32) {
    // SAFETY: a signal to a process that this test started.
    unsafe { libc::kill(pid as i32, signal) };
}

/// One login on a connection that must not be refused: false when its server was
/// killed before the banner.
async fn login(at: SocketAddr) -> bool {
    let mut tcp = TcpStream::connect(at).await.expect("no connection is refused");
    let _ = tcp.write_all(format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good()).as_bytes()).await;
    let mut got = Vec::new();
    let mut chunk = [0; 1024];
    while !got.ends_with(b"hello") {
        match soon("an answer or an end", tcp.read(&mut chunk)).await {
            Ok(0) | Err(_) => return false,
            Ok(bytes) => got.extend_from_slice(&chunk[..bytes]),
        }
    }
    assert!(got.starts_with(b"HTTP/1.1 101"));
    true
}

/// Kill the server `count` times, each time `after` its start, under a load of
/// logins with no pause.
async fn kills(count: u32, after: Duration) {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-supervise-kills");
    let (socket, log) = (dir.path("status.sock"), dir.path("log"));
    let target = format!("vm={}", echo("hello").await);
    let supervised = Supervised::new(&["--target", &target, "--status-socket", &socket, "--log-file", &log]);
    let at = supervised.0.at;
    let over = Arc::new(AtomicBool::new(false));
    let (good, cut) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let mut clients = Vec::new();
    for _ in 0..4 {
        let (over, good, cut) = (over.clone(), good.clone(), cut.clone());
        clients.push(tokio::spawn(async move {
            while !over.load(Ordering::SeqCst) {
                if login(at).await { &good } else { &cut }.fetch_add(1, Ordering::SeqCst);
            }
        }));
    }
    let mut status = supervised.next(&socket, 0).await;
    let mut gaps = Vec::new();
    for n in 1..=count {
        tokio::time::sleep(after).await;
        let start = Instant::now();
        kill(status.pid, libc::SIGKILL);
        status = supervised.next(&socket, status.pid).await;
        gaps.push(start.elapsed().as_millis());
        assert_eq!(status.started.starts_before, n);
    }
    assert!(login(at).await);
    over.store(true, Ordering::SeqCst);
    for client in clients {
        client.await.expect("no connection is refused");
    }
    gaps.sort_unstable();
    let (good, cut) = (good.load(Ordering::SeqCst), cut.load(Ordering::SeqCst));
    println!("{count} kills: 0 refused, {good} logins, {cut} cut by a kill, the next server after {gaps:?} ms");
    assert!(good > count as usize);
    // Each kill cuts at most the logins of that moment.
    assert!(cut <= 4 * count as usize, "{cut}");
    assert_eq!(std::fs::read_to_string(&log).unwrap().matches("\"portal.starts_again\"").count(), count as usize);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_connection_is_refused_while_a_killed_server_starts_again() {
    kills(5, Duration::from_millis(50)).await;
}

/// The mark: 100 kills.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "it takes two minutes"]
async fn no_connection_is_refused_in_100_kills() {
    kills(100, Duration::from_millis(1100)).await;
}

/// The memory, the environment and the command line of a supervisor have no
/// token, and its descriptors no connection. Its name and the one of its server
/// are the one of the program.
#[tokio::test]
async fn a_supervisor_holds_no_token_and_no_connection() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("the memory is the one of qemu-user");
        return;
    }
    let dir = Dir::new("portal-supervise-token");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let supervised = Supervised::new(&["--target", &target, "--status-socket", &socket]);
    let client = ask(supervised.0.at, "/ws", &good()).await.expect("the token of the variable opens");
    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
    let (pid, server) = (supervised.pid(), supervised.next(&socket, 0).await.pid);
    let has = |bytes: &[u8]| bytes.windows(TOKEN.len()).any(|part| part == TOKEN.as_bytes());
    for file in ["environ", "cmdline"] {
        assert!(!has(&std::fs::read(format!("/proc/{pid}/{file}")).unwrap()), "the token is in {file}");
    }
    let mut memory = std::fs::File::open(format!("/proc/{pid}/mem")).unwrap();
    let mut looked = 0;
    for line in std::fs::read_to_string(format!("/proc/{pid}/maps")).unwrap().lines() {
        let mut fields = line.split_whitespace();
        let (range, rights) = (fields.next().unwrap(), fields.next().unwrap());
        let (from, to) = range.split_once('-').unwrap();
        let [from, to] = [from, to].map(|end| u64::from_str_radix(end, 16).unwrap());
        let mut bytes = Vec::new();
        if rights.starts_with("rw") && memory.seek(SeekFrom::Start(from)).is_ok() {
            // A page that cannot be read ends its part.
            let _ = (&mut memory).take(to - from).read_to_end(&mut bytes);
        }
        looked += bytes.len();
        assert!(!has(&bytes), "the token is in the memory at {line}");
    }
    assert!(looked > 100_000, "{looked} bytes");
    let table = std::fs::read_to_string("/proc/net/tcp").unwrap();
    let open: Vec<String> = table
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|fields| fields[3] != "0A" && fields[9] != "0")
        .map(|fields| format!("socket:[{}]", fields[9]))
        .collect();
    let holds = |pid: u32| {
        let links = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten();
        let links = links.filter_map(|fd| std::fs::read_link(fd.path()).ok()?.into_os_string().into_string().ok());
        links.filter(|link| open.contains(link)).count()
    };
    assert_eq!((holds(pid), holds(server)), (0, 2), "the supervisor and the server");
    for pid in [pid, server] {
        assert_eq!(std::fs::read_to_string(format!("/proc/{pid}/comm")).unwrap(), "podportal\n");
    }
    let resident = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    println!("{}", resident.lines().filter(|line| line.starts_with("Rss")).collect::<Vec<_>>().join(", "));
}

/// One signal to the supervisor frees the port at once and keeps the drain; the
/// second one ends both. The code is the one of the server.
#[tokio::test]
async fn a_signal_to_the_supervisor_ends_both() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-supervise-signal");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let args = ["--target", &target, "--status-socket", &socket, "--drain", "1h"];
    let mut supervised = Supervised::new(&args);
    let server = supervised.next(&socket, 0).await.pid;
    let client = ask(supervised.0.at, "/ws", &good()).await.unwrap();
    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
    supervised.0.signal(libc::SIGTERM);
    soon("the free port", async {
        while TcpStream::connect(supervised.0.at).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    client.send_binary(b"still here").await.unwrap();
    assert_eq!(soon("the echo", client.read_frame()).await.unwrap().payload, b"still here");
    supervised.0.signal(libc::SIGINT);
    let (code, log) = supervised.0.end();
    assert_eq!(code, Some(0), "{log}");
    assert!(!std::path::Path::new(&format!("/proc/{server}")).exists(), "the server ended first");
    assert!(!log.contains("portal.starts_again"), "{log}");
}

/// SIGHUP to the supervisor opens the log file again in both.
#[tokio::test]
async fn a_hangup_opens_the_log_of_both_again() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-supervise-hangup");
    let (socket, log, old) = (dir.path("status.sock"), dir.path("log"), dir.path("log.1"));
    let target = format!("vm={}", echo("hello").await);
    let supervised = Supervised::new(&["--target", &target, "--status-socket", &socket, "--log-file", &log]);
    let server = supervised.next(&socket, 0).await.pid;
    std::fs::rename(&log, &old).unwrap();
    supervised.0.signal(libc::SIGHUP);
    let has = async |event: &str| {
        soon(event, async {
            while !std::fs::read_to_string(&log).unwrap_or_default().contains(event) {
                assert!(login(supervised.0.at).await);
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    };
    has("\"portal.open\"").await;
    kill(server, libc::SIGKILL);
    has("\"portal.starts_again\"").await;
    assert!(!std::fs::read_to_string(&old).unwrap().contains("portal.starts_again"));
}

/// A server that cannot start ends its supervisor with its own code, and a
/// server that stops ends it with 0.
#[tokio::test]
async fn a_start_that_fails_ends_the_supervisor() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-supervise-fails");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = held.local_addr().unwrap().to_string();
    let args = ["serve", "--supervise", "--listen", &listen, "--target", &target];
    let code = |more: &[&str], token: &str| {
        podportal(&args).args(more).env("PODPORTAL_TOKEN", token).output().unwrap().status.code()
    };
    assert_eq!(code(&[], TOKEN), Some(75), "port_in_use");
    assert_eq!(code(&[], "short"), Some(78));
    assert_eq!(code(&["--token-file", "/dev/null"], TOKEN), Some(64), "two tokens");
    assert_eq!(code(&["--supervised"], TOKEN), Some(64));
    let mut supervised = Supervised::new(&["--target", &target, "--status-socket", &socket]);
    kill(supervised.next(&socket, 0).await.pid, libc::SIGTERM);
    assert_eq!(supervised.0.end().0, Some(0), "a stop of the server is the stop of both");
}

/// A supervised server is replaced by the next one, whose death within the
/// stand-by starts it again and not the old one. When the new supervisor dies too,
/// the old server serves again, and its supervisor holds the port again.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn supervised_servers_replace_each_other() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-supervise-replace");
    let (socket, log) = (dir.path("status.sock"), dir.path("log"));
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--log-file", &log];
    let mut first = Supervised::new(&args);
    let at = first.0.at;
    let one = first.next(&socket, 0).await.pid;
    let mut second = Supervised::after(at, &args);
    let two = second.next(&socket, 0).await.pid;
    kill(two, libc::SIGKILL);
    let again = second.next(&socket, two).await;
    assert_eq!(again.started.starts_before, 1);
    assert!(login(at).await);
    assert!(!std::fs::read_to_string(&log).unwrap().contains("portal.serves_again"));
    // No holder of the stream lives: the first server is there within its time.
    kill(second.pid(), libc::SIGKILL);
    kill(again.pid, libc::SIGKILL);
    second.0.child.wait().unwrap();
    let back = answers(&socket, one).await;
    assert_eq!(back.started.supervisor, Some(first.pid()));
    assert!(login(at).await);
    soon("the supervisor holds the port again", async {
        kill(one, libc::SIGKILL);
        let next = first.next(&socket, one).await;
        assert_eq!(next.started.starts_before, 1);
    })
    .await;
    assert!(login(at).await);
    let third = Supervised::after(at, &args);
    third.next(&socket, 0).await;
    assert_eq!(first.0.end().0, Some(0), "a server that was replaced ends its supervisor");
    assert!(login(at).await);
}

/// A new server that dies again and again leaves the port to the old one.
#[tokio::test]
async fn a_new_server_that_cannot_live_gives_the_port_back() {
    pod_testkit::need_loopback!();
    // The supervisor counts a server that dies within one second. Under
    // qemu-user the start and the status of a server take longer than that.
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user starts no server within the second that counts");
        return;
    }
    let dir = Dir::new("portal-supervise-gives-up");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let args = ["--target", &target, "--status-socket", &socket, "--replace"];
    let old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let mut supervised = Supervised::after(old.at, &args);
    let mut pid = 0;
    for _ in 0..3 {
        pid = supervised.next(&socket, pid).await.pid;
        kill(pid, libc::SIGKILL);
    }
    let (code, log) = supervised.0.end();
    assert_eq!(code, Some(128 + libc::SIGKILL), "{log}");
    assert!(log.contains("\"portal.gives_up\""), "{log}");
    answers(&socket, old.child.id()).await;
    assert!(login(old.at).await);
}

/// The server of a supervisor hangs: the new one ends it, takes the port from the
/// next server of that supervisor, and the supervisor ends.
#[tokio::test]
async fn a_hung_server_of_a_supervisor_is_replaced() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("the command line of another process is the one of qemu-user");
        return;
    }
    let dir = Dir::new("portal-supervise-hung");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--kill-hung", "1s"];
    let mut old = Supervised::new(&args);
    let hung = old.next(&socket, 0).await.pid;
    kill(hung, libc::SIGSTOP);
    let new = Server::after(old.0.at, &args);
    assert_eq!(answers(&socket, new.child.id()).await.started.hung_ended, Some(hung));
    assert_eq!(old.0.end().0, Some(0));
    assert!(login(new.at).await);
}
