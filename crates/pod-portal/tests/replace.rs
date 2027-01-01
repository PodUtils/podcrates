//! A new server that takes the listener of the old one, and a server that
//! waits for its port.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use common::{TOKEN, ask, echo, good, limit, soon};
use server::{Dir, Server, answers, made, podportal, run};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

/// Clients connect with no pause while ten new servers take the port, one
/// after the other: each one gets its upgrade and the first bytes of its
/// target. No other program can bind beside the server.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn no_connect_is_refused_or_reset_while_servers_are_replaced() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-load");
    let (socket, log) = (dir.path("status.sock"), dir.path("log"));
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "7d", "--log-file", &log];
    let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let at = old.at;
    let (over, count) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
    let mut clients = Vec::new();
    for _ in 0..2 {
        let (over, count) = (over.clone(), count.clone());
        clients.push(tokio::spawn(async move {
            while !over.load(Ordering::SeqCst) || count.load(Ordering::SeqCst) < 200 {
                let client = ask(at, "/ws", &good()).await.expect("an upgrade");
                assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
                count.fetch_add(1, Ordering::SeqCst);
            }
        }));
    }
    let mut before = Vec::new();
    for _ in 0..10 {
        let new = Server::after(at, &args);
        answers(&socket, new.child.id()).await;
        before.push(std::mem::replace(&mut old, new));
    }
    over.store(true, Ordering::SeqCst);
    for client in clients {
        client.await.expect("no connect is refused and none is reset");
    }
    // Their clients left: each old server ends long before its drain.
    for mut server in before {
        let (code, err) = server.end();
        assert_eq!((code, err.as_str()), (Some(0), ""));
    }
    let log = std::fs::read_to_string(&log).unwrap();
    assert!(!log.contains("portal.serves_again"), "{log}");
    assert_eq!(log.matches("\"replaced\":true").count(), 10);
    assert!(!log.contains("portal.not_replaced"), "{log}");
    let beside = socket2::Socket::new(socket2::Domain::IPV4, socket2::Type::STREAM, None).unwrap();
    beside.set_reuse_port(true).unwrap();
    let refused = beside.bind(&at.into()).expect_err("the port has one owner");
    assert_eq!(refused.kind(), std::io::ErrorKind::AddrInUse);
}

/// A connection that the old server accepted, and whose request is not
/// whole at the replacement, still gets its answer from the old server.
#[tokio::test]
async fn a_request_that_is_not_whole_at_the_replacement_gets_its_answer() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-head");
    let socket = dir.path("status.sock");
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "1h"];
    let old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let head = format!("GET /ws HTTP/1.1\r\nHost: portal.test\r\n{}\r\n", good());
    let (first, rest) = head.split_at(40);
    let mut tcp = TcpStream::connect(old.at).await.unwrap();
    tcp.write_all(first.as_bytes()).await.unwrap();
    // The server accepts in order: it has the first connection then.
    drop(ask(old.at, "/ws", &good()).await.unwrap());
    let new = Server::after(old.at, &args);
    answers(&socket, new.child.id()).await;
    tcp.write_all(rest.as_bytes()).await.unwrap();
    let mut got = [0; 12];
    soon("the answer", tcp.read_exact(&mut got)).await.unwrap();
    assert_eq!(&got, b"HTTP/1.1 101");
}

/// The first signal after a hand-over does not cut the open connections of the
/// old server, and the second one ends it.
#[tokio::test]
async fn the_first_signal_after_a_hand_over_keeps_the_drain() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-signal");
    let (socket, log) = (dir.path("status.sock"), dir.path("log"));
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "7d", "--log-file", &log];
    let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let client = ask(old.at, "/ws", &good()).await.unwrap();
    assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
    let new = Server::after(old.at, &args);
    answers(&socket, new.child.id()).await;
    let line = async |event: &str| {
        soon(event, async {
            while !std::fs::read_to_string(&log).unwrap().contains(event) {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
    };
    // The old server heard of the hand-over.
    line("\"portal.handed_over\"").await;
    old.signal(libc::SIGTERM);
    tokio::select! {
        () = line("\"portal.drains\"") => {}
        ended = client.read_frame() => panic!("the first signal cut the connection: {ended:?}"),
    }
    client.send_binary(b"still here").await.unwrap();
    assert_eq!(soon("the echo", client.read_frame()).await.unwrap().payload, b"still here");
    old.signal(libc::SIGTERM);
    assert_eq!(old.end().0, Some(0));
    assert_eq!(soon("a server at the port", ask(new.at, "/ws", &good())).await.map(drop).map_err(|e| e.status), Ok(()));
}

/// A new server that is killed after it took the listener: the old one serves
/// again, with its session and its status, and no connect is refused. Then the
/// next new server takes over.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_old_server_serves_again_when_the_new_one_dies() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-death");
    let (socket, log) = (dir.path("status.sock"), dir.path("log"));
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "7d", "--log-file", &log];
    let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let at = old.at;
    let session = ask(at, "/ws", &good()).await.unwrap();
    assert_eq!(soon("the banner", session.read_frame()).await.unwrap().payload, b"hello");
    let over = Arc::new(AtomicBool::new(false));
    let stop = over.clone();
    // A connect with no request: one that the dead server accepted is reset
    // later, and none is refused.
    let connects = tokio::spawn(async move {
        let mut count = 0;
        while !stop.load(Ordering::SeqCst) {
            drop(TcpStream::connect(at).await.expect("no connect is refused"));
            count += 1;
            tokio::time::sleep(Duration::from_millis(1)).await;
        }
        count
    });
    let mut files = Vec::new();
    for _ in 0..3 {
        let new = Server::after(at, &args);
        answers(&socket, new.child.id()).await;
        // The drop kills it.
        drop(new);
        answers(&socket, old.child.id()).await;
        let client = ask(at, "/ws", &good()).await.expect("a login at the old server");
        assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
        files.push(unix_listeners(old.child.id()));
    }
    assert_eq!(files, [1; 3], "a return leaves no socket of the status open");
    session.send_binary(b"still here").await.unwrap();
    assert_eq!(soon("the echo", session.read_frame()).await.unwrap().payload, b"still here");
    over.store(true, Ordering::SeqCst);
    assert!(connects.await.expect("no connect is refused") > 0);
    let new = Server::after(at, &args);
    answers(&socket, new.child.id()).await;
    // It ends as a new server, and not by its death: nobody serves again.
    new.signal(libc::SIGTERM);
    drop(session);
    assert_eq!(old.end().0, Some(0));
    soon("a free port", async {
        while TcpStream::connect(at).await.is_ok() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    assert_eq!(std::fs::read_to_string(&log).unwrap().matches("portal.serves_again").count(), 3);
}

/// Four servers replace each other in less than the time that an old one stands
/// by. Two or three of them are then killed, in each order: the last one that
/// lives serves, alone, and no connect is refused.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_last_server_that_lives_serves_after_a_row_of_replacements() {
    pod_testkit::need_loopback!();
    const STANDBY: Duration = Duration::from_secs(5);
    let target = format!("vm={}", echo("hello").await);
    // The servers in the order of their start: 0 to 3.
    for (n, (killed, lives)) in [(&[3, 2][..], 1), (&[2, 3], 1), (&[1, 3, 2], 0), (&[2, 1], 3)].into_iter().enumerate()
    {
        let dir = Dir::new(&format!("portal-replace-row{n}"));
        let (socket, log) = (dir.path("status.sock"), dir.path("log"));
        let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "7d", "--log-file", &log];
        // A row that took longer than the stand-by says nothing. An emulator
        // can be too slow to make one at all.
        let mut tries = 0;
        let mut servers = loop {
            let mut row = vec![Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)])];
            made(&socket).await;
            let start = std::time::Instant::now();
            for _ in 0..3 {
                let new = Server::after(row[0].at, &args);
                answers(&socket, new.child.id()).await;
                row.push(new);
            }
            soon("each hand-over", async {
                while std::fs::read_to_string(&log).unwrap().matches("portal.handed_over").count() < 3 {
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            })
            .await;
            if start.elapsed() < STANDBY - Duration::from_secs(1) {
                break row;
            }
            drop(row);
            std::fs::remove_file(&log).unwrap();
            tries += 1;
            if tries == 3 {
                assert!(pod_testkit::host::emulated(), "no row of servers within the stand-by");
                pod_testkit::host::skip_line("qemu-user starts no row of servers within the stand-by");
                return;
            }
        };
        let at = servers[0].at;
        for dead in killed {
            servers[*dead].child.kill().unwrap();
            servers[*dead].child.wait().unwrap();
            drop(TcpStream::connect(at).await.expect("no connect is refused"));
        }
        answers(&socket, servers[lives].child.id()).await;
        for _ in 0..5 {
            let client = ask(at, "/ws", &good()).await.expect("a login");
            assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
        }
        // Each other one that lives ends: nobody serves beside the last one.
        for (n, server) in servers.iter_mut().enumerate().filter(|(n, _)| *n != lives && !killed.contains(n)) {
            assert_eq!(server.end().0, Some(0), "server {n}");
        }
        answers(&socket, servers[lives].child.id()).await;
        assert!(ask(at, "/ws", &good()).await.is_ok());
    }
}

/// The Unix sockets that listen and that the process `pid` holds.
fn unix_listeners(pid: u32) -> usize {
    // Another program of the host can give a socket a name of any bytes.
    let table = std::fs::read("/proc/net/unix").unwrap();
    let table = String::from_utf8_lossy(&table);
    // The column of the flags, for a socket that listens, and its inode.
    let listening: Vec<String> = table
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>())
        .filter(|fields| fields.get(3) == Some(&"00010000"))
        .filter_map(|fields| Some(format!("socket:[{}]", fields.get(6)?)))
        .collect();
    let links = std::fs::read_dir(format!("/proc/{pid}/fd")).unwrap().flatten();
    let links: std::collections::HashSet<_> = links.filter_map(|fd| std::fs::read_link(fd.path()).ok()).collect();
    listening.iter().filter(|socket| links.contains(std::path::Path::new(socket))).count()
}

/// A new server that ended a token, an Origin or a target is killed: the old
/// one does not serve again, so nothing that was ended comes back.
#[tokio::test]
async fn the_death_of_a_new_server_brings_no_ended_setting_back() {
    pod_testkit::need_loopback!();
    const OTHER: &str = "another-made-up-token-of-a-test";
    let dir = Dir::new("portal-replace-ended");
    let (vm, other) = (format!("vm={}", echo("").await), format!("vm={}", echo("").await));
    for (n, (token, target, origin)) in
        [(OTHER, &vm, None), (TOKEN, &other, None), (TOKEN, &vm, Some("https://a.example"))].into_iter().enumerate()
    {
        let (socket, log) = (dir.path(&format!("{n}.sock")), dir.path(&format!("{n}.log")));
        let args = ["--target", &vm, "--status-socket", &socket, "--replace", "--drain", "7d", "--log-file", &log];
        let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
        made(&socket).await;
        let listen = old.at.to_string();
        let mut words = vec!["serve", "--listen", &listen, "--target", target];
        words.extend_from_slice(&args[2..]);
        words.extend(origin.iter().flat_map(|origin| ["--origin", *origin]));
        let child = podportal(&words).env("PODPORTAL_TOKEN", token).spawn().unwrap();
        let new = Server { child, at: old.at };
        answers(&socket, new.child.id()).await;
        soon("the hand-over", async {
            while !std::fs::read_to_string(&log).unwrap().contains("portal.handed_over") {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await;
        drop(new);
        // With no session it ends at once.
        assert_eq!(old.end().0, Some(0), "{n}");
        assert!(TcpStream::connect(old.at).await.is_err(), "{n}: somebody serves");
        assert!(!std::fs::read_to_string(&log).unwrap().contains("portal.serves_again"), "{n}");
    }
}

/// A connection that waits ahead ends at a hand-over, once the new server
/// lives and with no wait for the drain, and the client opens the next one at the new server.
#[tokio::test]
async fn a_hand_over_ends_a_connection_ahead_at_once() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-ahead");
    let socket = dir.path("status.sock");
    let target = format!("vm={}", echo("").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--drain", "7d"];
    let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    let waits = ask(old.at, "/ws?dial=lazy", &good()).await.unwrap();
    let (code, text, _) = run(&["status", "--socket", &socket]);
    assert!(code == Some(0) && text.contains("ahead: 1 of 32 wait, 1 opened"), "{text}");
    let new = Server::after(old.at, &args);
    let close = soon("the Close", waits.read_frame()).await.unwrap();
    assert_eq!(close.payload[..2], 1001u16.to_be_bytes());
    waits.send_close(1000, "").await.unwrap();
    assert_eq!(old.end().0, Some(0));
    let next = ask(new.at, "/ws?dial=lazy", &good()).await.unwrap();
    next.send_binary(b"k").await.unwrap();
    assert_eq!(soon("the echo", next.read_frame()).await.unwrap().payload, b"k");
}

/// A server with `--wait-port` starts once another program leaves the port,
/// and ends with the code to try again when the time is over.
#[tokio::test]
async fn a_server_waits_for_its_port_for_a_time() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-wait");
    let log = dir.path("log");
    let target = format!("vm={}", echo("hello").await);
    let held = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = held.local_addr().unwrap();
    let listen = at.to_string();
    let args = ["serve", "--listen", &listen, "--target", &target, "--log-file", &log, "--wait-port"];
    let short = podportal(&args).arg("1s").env("PODPORTAL_TOKEN", TOKEN).output().unwrap();
    assert_eq!(short.status.code(), Some(75));
    let waits = || std::fs::read_to_string(&log).unwrap().matches("\"portal.waits\"").count();
    assert_eq!(waits(), 1);
    let child = podportal(&args).arg("1h").env("PODPORTAL_TOKEN", TOKEN).spawn().unwrap();
    let mut server = Server { child, at };
    soon("the line of the wait", async {
        while waits() < 2 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    drop(held);
    pod_testkit::listener::own_listener(&mut server.child, at, limit()).expect("the server listens");
    assert!(ask(at, "/ws", &good()).await.is_ok());
}

/// Each command takes a status socket whose path is longer than the address of a
/// Unix socket: the start, the status, a replacement, and the end of a server that
/// hangs. Nothing stays in the directory.
#[tokio::test]
async fn a_status_socket_at_a_long_path_takes_each_command() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-long");
    let deep = dir.0.join("a-directory-with-a-long-name").join("d".repeat(200));
    std::fs::create_dir_all(&deep).unwrap();
    let target = format!("vm={}", echo("hello").await);
    for name in ["status.sock".to_string(), "s".repeat(240)] {
        let socket = deep.join(name).display().to_string();
        let args = ["--target", &target, "--status-socket", &socket, "--replace", "--kill-hung", "1s"];
        let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
        answers(&socket, old.child.id()).await;
        let new = Server::after(old.at, &args);
        answers(&socket, new.child.id()).await;
        let (code, log) = old.end();
        assert!(code == Some(0) && log.contains("\"replaced\":true"), "{log}");
        // The proof of a hung server reads its command line, which under
        // qemu-user is the emulator's.
        let mut last = if pod_testkit::host::emulated() {
            pod_testkit::host::skip_line("the command line of another process is the one of qemu-user");
            new
        } else {
            new.signal(libc::SIGSTOP);
            let last = Server::after(old.at, &args);
            assert_eq!(answers(&socket, last.child.id()).await.started.hung_ended, Some(new.child.id()));
            last
        };
        last.signal(libc::SIGTERM);
        assert_eq!(last.end().0, Some(0));
        assert_eq!(std::fs::read_dir(&deep).unwrap().count(), 0);
    }
}

/// A replacement can publish its status socket and die before its ready byte.
#[tokio::test]
async fn a_death_after_the_status_rename_restores_the_old_socket() {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::net::UnixListener;

    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-replace-early-death");
    let socket = dir.path("status.sock");
    let target = format!("vm={}", echo("").await);
    let old =
        Server::new(&["--target", &target, "--status-socket", &socket, "--replace"], &[("PODPORTAL_TOKEN", TOKEN)]);
    answers(&socket, old.child.id()).await;
    let pass = dir.path("pass");
    let here = UnixListener::bind(&pass).unwrap();
    let mut control = pod_control::Client::connect_unix(socket.as_ref(), Default::default()).unwrap();
    let params = serde_json::json!({ "listen": old.at, "to": pass, "chain": true });
    assert_eq!(control.call("hand-over", params).unwrap()["handed"], true);
    let (wire, _) = here.accept().unwrap();
    let listener = pod_hold::netns::recv_fd(wire.as_raw_fd()).unwrap();
    let staged = dir.path("new");
    let board = UnixListener::bind(&staged).unwrap();
    std::fs::rename(staged, &socket).unwrap();
    drop((board, listener, wire));
    answers(&socket, old.child.id()).await;
}
