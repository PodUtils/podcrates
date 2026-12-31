//! A new server with `--kill-hung`: an old server that hangs ends, and no other
//! process does.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use std::net::TcpListener;
use std::os::unix::net::UnixListener;
use std::os::unix::process::ExitStatusExt as _;
use std::time::{Duration, Instant};

use common::{TOKEN, ask, echo, good, limit, soon};
use server::{Dir, Server, answers, made, podportal};

/// The mark for a time of 2 s.
const MARK: Duration = Duration::from_secs(13);

/// A stopped server is ended after the time, and the new one has its port and
/// says whom it ended. The line of connects of the status socket can be full: the
/// kernel names no process then.
#[tokio::test]
async fn a_server_that_hangs_is_ended_and_its_port_is_taken() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("the command line of another process is the one of qemu-user");
        return;
    }
    for full in [false, true] {
        let dir = Dir::new(&format!("portal-hung-{full}"));
        let (socket, log) = (dir.path("status.sock"), dir.path("log"));
        let target = format!("vm={}", echo("hello").await);
        let args = ["--target", &target, "--status-socket", &socket, "--replace", "--log-file", &log];
        let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
        made(&socket).await;
        assert!(ask(old.at, "/ws", &good()).await.is_ok());
        old.signal(libc::SIGSTOP);
        if full {
            let short = Some(Duration::from_millis(50));
            while pod_core::files::connect_unix(std::path::Path::new(&socket), short).is_ok() {}
        }
        let start = Instant::now();
        let new = Server::after(old.at, &[&args[..], &["--kill-hung", "2s"]].concat());
        let client = ask(new.at, "/ws", &good()).await.expect("a login at the new server");
        let took = start.elapsed();
        assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
        println!("full {full}: a login {} ms after the start of the new server", took.as_millis());
        assert!(took >= Duration::from_secs(2) && took < pod_testkit::host::scaled(MARK), "{took:?}");
        assert_eq!(old.child.wait().unwrap().signal(), Some(libc::SIGKILL));
        let status = answers(&socket, new.child.id()).await;
        assert_eq!(status.started.hung_ended, Some(old.child.id()));
        let log = std::fs::read_to_string(&log).unwrap();
        assert!(
            log.contains(&format!("\"event\":\"portal.hung_ended\",\"fields\":{{\"pid\":{}", old.child.id())),
            "{log}"
        );
    }
}

/// A server that answers in the time gives its listener as always.
#[tokio::test]
async fn a_server_that_answers_late_is_not_ended() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-hung-late");
    let socket = dir.path("status.sock");
    let target = format!("vm={}", echo("hello").await);
    let args = ["--target", &target, "--status-socket", &socket, "--replace", "--kill-hung", "1m"];
    let mut old = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    old.signal(libc::SIGSTOP);
    let (at, pid) = (old.at, old.child.id() as i32);
    let wakes = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(500));
        // SAFETY: a signal to a child that this test holds.
        unsafe { libc::kill(pid, libc::SIGCONT) };
    });
    let new = Server::after(at, &args);
    wakes.join().unwrap();
    assert_eq!(answers(&socket, new.child.id()).await.started.hung_ended, None);
    assert_eq!(old.end().0, Some(0));
    assert!(ask(new.at, "/ws", &good()).await.is_ok());
}

/// A process that is not proven to be the old server lives: a program of another
/// kind that has the port and the status socket, and a server that hangs and does
/// not have the port. The start has a code of its own.
#[tokio::test]
async fn no_process_is_ended_that_is_not_the_old_server() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-hung-other");
    let (socket, target) = (dir.path("status.sock"), format!("vm={}", echo("hello").await));
    let hold = || TcpListener::bind("127.0.0.1:0").unwrap();
    let start = |listen: &str| {
        let args = ["serve", "--listen", listen, "--target", &target, "--status-socket", &socket];
        let more = ["--replace", "--kill-hung", "1s"];
        podportal(&args).args(more).env("PODPORTAL_TOKEN", TOKEN).spawn().unwrap()
    };
    let refused = |listen: &str| {
        let output = start(listen).wait_with_output().unwrap();
        let log = String::from_utf8(output.stderr).unwrap();
        assert_eq!(output.status.code(), Some(81), "{log}");
        assert!(log.contains("old_hangs: ") && log.contains("not proven to be the old server"), "{log}");
        log
    };
    // This test itself has both, and never answers.
    let (port, status) = (hold(), UnixListener::bind(&socket).unwrap());
    let log = refused(&port.local_addr().unwrap().to_string());
    assert!(log.contains("its command line is not"), "{log}");
    drop(status);
    std::fs::remove_file(&socket).unwrap();
    // A server that hangs, with another port.
    let hung = Server::new(&["--target", &target, "--status-socket", &socket], &[("PODPORTAL_TOKEN", TOKEN)]);
    made(&socket).await;
    hung.signal(libc::SIGSTOP);
    let log = refused(&port.local_addr().unwrap().to_string());
    assert!(log.contains("it does not hold each listener"), "{log}");
    // A port that nobody has needs no end of a process.
    let free = hold().local_addr().unwrap();
    let mut new = Server { child: start(&free.to_string()), at: free };
    pod_testkit::listener::own_listener(&mut new.child, free, limit()).expect("the new server listens");
    hung.signal(libc::SIGCONT);
    assert!(ask(hung.at, "/ws", &good()).await.is_ok(), "the server that hung lives");
}
