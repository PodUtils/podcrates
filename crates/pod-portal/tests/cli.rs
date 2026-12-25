//! The binary `podportal`: the token leaves its environment, the status
//! socket, the signals, the exit codes and the log.
#![cfg(target_os = "linux")]

mod common;

use std::io::Read as _;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use common::{TOKEN, UPGRADE, ask, echo, good, limit, soon};
use sha2::{Digest as _, Sha256};

const EXE: &str = env!("CARGO_BIN_EXE_podportal");

/// A directory of the test for its files and its socket, removed at the end.
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let dir = pod_testkit::host::socket_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    fn path(&self, leaf: &str) -> String {
        self.0.join(leaf).display().to_string()
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn podportal(args: &[&str]) -> Command {
    let mut command = Command::new(EXE);
    command.args(args).env_remove("PODPORTAL_TOKEN").env_remove("PODPORTAL_TOKEN_SHA256").env_remove("PAGER");
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let Output { status, stdout, stderr } = podportal(args).output().expect("podportal runs");
    (status.code(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// A server that listens, and that a failed test does not leave behind.
struct Server {
    child: Child,
    at: SocketAddr,
}

impl Server {
    /// Start `podportal serve` with `args` and the variables `vars`.
    fn new(args: &[&str], vars: &[(&str, &str)]) -> Server {
        let started = pod_testkit::listener::start(limit(), |port| {
            let listen = format!("127.0.0.1:{port}");
            let mut command = podportal(&["serve", "--listen", &listen]);
            command.args(args).envs(vars.iter().copied()).spawn().expect("podportal starts")
        });
        let (child, port) = started.expect("a server");
        Server { child, at: SocketAddr::from(([127, 0, 0, 1], port)) }
    }

    fn signal(&self, signal: i32) {
        // SAFETY: a signal to a child that this test holds.
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }

    /// The exit code and the error output, once the server ended.
    fn end(&mut self) -> (Option<i32>, String) {
        let deadline = Instant::now() + limit();
        let status = loop {
            if let Some(status) = self.child.try_wait().unwrap() {
                break status;
            }
            assert!(Instant::now() < deadline, "the server does not end");
            std::thread::sleep(Duration::from_millis(10));
        };
        let mut log = String::new();
        self.child.stderr.take().unwrap().read_to_string(&mut log).unwrap();
        (status.code(), log)
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[tokio::test]
async fn a_server_takes_its_token_from_a_variable_and_removes_it() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-cli-token");
    let target = format!("vm={}", echo("hello").await);
    let socket = dir.path("status.sock");
    let mut server = Server::new(&["--target", &target, "--status-socket", &socket], &[("PODPORTAL_TOKEN", TOKEN)]);
    let pid = server.child.id();
    for file in ["environ", "cmdline"] {
        let bytes = std::fs::read(format!("/proc/{pid}/{file}")).unwrap();
        assert!(!bytes.windows(TOKEN.len()).any(|w| w == TOKEN.as_bytes()), "the token is in {file}");
    }
    assert_eq!(ask(server.at, "/ws", UPGRADE).await.map(drop).expect_err("no token").code(), "forbidden");
    let client = ask(server.at, "/ws", &good()).await.unwrap();
    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");

    use std::os::unix::fs::PermissionsExt as _;
    assert_eq!(std::fs::metadata(&socket).unwrap().permissions().mode() & 0o777, 0o600);
    let (code, json, err) = run(&["status", "--socket", &socket, "--json"]);
    assert_eq!(code, Some(0), "{err}");
    let status: pod_portal::Status = serde_json::from_str(&json).unwrap();
    assert_eq!((status.pid, status.open, status.limit), (pid, 1, 32));
    assert_eq!((status.listen, status.refused["forbidden"]), (server.at.to_string(), 1));
    let (code, text, _) = run(&["status", "--socket", &socket]);
    assert!(code == Some(0) && text.contains("connections: 1 of 32 open, 1 opened"), "{text}");

    server.signal(libc::SIGTERM);
    let close = soon("the Close", client.read_frame()).await.unwrap();
    assert_eq!(close.payload[..2], 1001u16.to_be_bytes());
    let (code, log) = server.end();
    assert_eq!(code, Some(0), "{log}");
    assert!(!std::path::Path::new(&socket).exists(), "the socket goes with its server");
    let events: Vec<String> = log
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).expect("a JSON line"))
        .map(|line| line["event"].as_str().unwrap().to_string())
        .collect();
    let want = ["portal.up", "portal.refused", "portal.open", "portal.stopping", "portal.close", "portal.down"];
    assert_eq!(events, want, "{log}");
    assert!(!log.contains(TOKEN), "{log}");
    let (code, _, err) = run(&["status", "--socket", &socket]);
    assert!(code == Some(69) && err.starts_with("podportal: unavailable: no server answers at "), "{err}");
}

/// The digest of a file, a header of its own, and a log in a file; a second
/// signal ends a long drain.
#[tokio::test]
async fn a_second_signal_ends_the_drain() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-cli-drain");
    let digest: String = Sha256::digest([0xab; 32]).iter().map(|b| format!("{b:02x}")).collect();
    std::fs::write(dir.path("digest"), digest + "\n").unwrap();
    let target = format!("vm={}", echo("hello").await);
    let (digest, log) = (dir.path("digest"), dir.path("log"));
    let args = [
        "--target",
        &target,
        "--token-header",
        "X-Lease-Token",
        "--token-form",
        "hex",
        "--token-sha256-file",
        &digest,
        "--drain",
        "1h",
        "--log",
        "text",
        "--log-file",
        &log,
    ];
    let mut server = Server::new(&args, &[]);
    let client = ask(server.at, "/ws", &format!("X-Lease-Token: {}\r\n{UPGRADE}", "ab".repeat(32))).await.unwrap();
    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
    server.signal(libc::SIGINT);
    // The drain began: the port takes no connection, and this one lives.
    soon("the free port", async {
        while tokio::net::TcpStream::connect(server.at).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    client.send_binary(b"still here").await.unwrap();
    assert_eq!(soon("the echo", client.read_frame()).await.unwrap().payload, b"still here");
    server.signal(libc::SIGTERM);
    let (code, err) = server.end();
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let log = std::fs::read_to_string(log).unwrap();
    assert!(log.contains(" info portal.down each_connection_ended=false\n"), "{log}");
}

#[test]
fn a_port_in_use_has_its_own_word_and_a_code_to_try_again() {
    pod_testkit::need_loopback!();
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let listen = held.local_addr().unwrap().to_string();
    let args = ["serve", "--listen", &listen, "--target", "vm=127.0.0.1:22"];
    let Output { status, stderr, .. } = podportal(&args).env("PODPORTAL_TOKEN", TOKEN).output().unwrap();
    let line: serde_json::Value = serde_json::from_slice(&stderr).expect("one JSON line");
    assert_eq!((status.code(), line["class"].as_str()), (Some(75), Some("tempfail")));
    assert!(line["fields"]["text"].as_str().unwrap().starts_with("port_in_use: "), "{line}");
}

#[test]
fn a_start_needs_one_token_and_good_targets() {
    let dir = Dir::new("portal-cli-start");
    let (token, open) = (dir.path("token"), dir.path("open"));
    std::fs::write(&token, format!("{TOKEN}\n")).unwrap();
    std::fs::write(&open, format!("{TOKEN}\n")).unwrap();
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o644)).unwrap();
    let vm = ["serve", "--target", "vm=127.0.0.1:22"];
    for (more, want, words) in [
        (&[][..], 64, "exactly one place"),
        (&["--token-file", &token, "--token-sha256-file", &token][..], 64, "exactly one place"),
        (&["--token-file", &open][..], 78, "open to other users"),
        (&["--token-sha256-file", &token][..], 78, "64 hex digits"),
        (&["--token-file", &token, "--target", "vm=127.0.0.1:23"][..], 64, "given twice"),
        (&["--token-file", &token, "--target", "far=192.0.2.1:22"][..], 64, "--allow-remote-target"),
        (&["--token-file", &token, "--ping", "60s"][..], 64, "longer than"),
        (&["--token", "x"][..], 64, "--token"),
    ] {
        let (code, out, err) = run(&[&vm[..], more].concat());
        assert_eq!((code, out.as_str()), (Some(want), ""), "{more:?}: {err}");
        assert!(err.contains(words) && !err.contains(TOKEN), "{more:?}: {err}");
    }
}

#[test]
fn check_owner_writes_the_code_and_exits_with_its_class() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-cli-owner");
    let file = dir.path("vm.json");
    let check = || {
        let (code, out, err) = run(&["check-owner", &file]);
        assert_eq!(err.is_empty(), code == Some(0), "{err}");
        (code.unwrap(), out)
    };
    assert_eq!(check(), (66, "owner_file_missing\n".into()));
    std::fs::write(&file, "[]").unwrap();
    assert_eq!(check(), (65, "owner_file_bad\n".into()));
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user writes a /proc/PID/stat of its own");
        return;
    }
    let pid = std::process::id();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = pod_core::proc_stat::after_name(&stat).unwrap()[19].to_string();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let write = |start: &str| {
        let text = serde_json::json!({ "port": port, "pid": pid, "start": start }).to_string();
        std::fs::write(&file, text).unwrap();
    };
    write(&start);
    assert_eq!(check(), (0, "ok\n".into()));
    write("1");
    assert_eq!(check(), (75, "owner_changed\n".into()));
    drop(listener);
    write(&start);
    assert_eq!(check(), (69, "no_listener\n".into()));
}

#[test]
fn man_and_help_come_from_the_model() {
    let (code, text, err) = run(&["man", "--no-pager"]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    for want in ["\nSYNOPSIS\n", "\npodportal serve\n", "\nENVIRONMENT\n", "\nEXIT STATUS\n", "foreign_listener"] {
        assert!(text.contains(want), "no {want:?} in\n{text}");
    }
    let (code, text, _) = run(&["serve", "--help"]);
    assert!(code == Some(0) && text.contains("--token-sha256-file"), "{text}");
    let (code, text, _) = run(&["--version"]);
    assert_eq!((code, text), (Some(0), format!("podportal {}\n", env!("CARGO_PKG_VERSION"))));
}
