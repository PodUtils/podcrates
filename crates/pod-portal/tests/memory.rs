//! The memory of a server after many logins to a target with an owner file.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use common::{TOKEN, ask, echo, good, soon};
use pod_session::Record;
use pod_session::ws_link::Link;
use server::{Dir, Server};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

/// The anonymous memory of the process `pid`, in KiB.
fn anonymous(pid: u32) -> u64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap();
    let line = status.lines().find_map(|line| line.strip_prefix("RssAnon:")).expect("RssAnon");
    line.trim().trim_end_matches(" kB").parse().unwrap()
}

/// `count` logins, four at a time.
async fn logins(at: std::net::SocketAddr, count: usize) {
    let mut clients = tokio::task::JoinSet::new();
    for _ in 0..4 {
        clients.spawn(async move {
            for _ in 0..count / 4 {
                let client = ask(at, "/ws", &good()).await.expect("a login");
                assert_eq!(soon("the banner", client.read_frame()).await.unwrap().payload, b"hello");
            }
        });
    }
    while let Some(done) = clients.join_next().await {
        done.unwrap();
    }
}

/// The memory after 40000 logins is the memory after 10000, with 4 MiB for the
/// allocator.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "it makes 40000 logins"]
async fn the_memory_of_a_server_does_not_grow_with_its_logins() {
    pod_testkit::need_loopback!();
    let dir = Dir::new("portal-memory");
    let port = echo("hello").await.port();
    let pid = std::process::id();
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let start = pod_core::proc_stat::after_name(&stat).unwrap()[19].to_string();
    let file = dir.path("vm.json");
    std::fs::write(&file, serde_json::json!({ "port": port, "pid": pid, "start": start }).to_string()).unwrap();
    let target = format!("vm=@{file}");
    let args = ["--target", &target, "--log-file", "/dev/null"];
    let server = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    let mut kib = Vec::new();
    for _ in 0..4 {
        logins(server.at, 10_000).await;
        kib.push(anonymous(server.child.id()));
        println!("RssAnon after {} logins: {} KiB", kib.len() * 10_000, kib[kib.len() - 1]);
    }
    assert!(kib[3] <= kib[0] + 4096, "{kib:?} KiB");
}

/// The handshake of a new session, and its link: this client counts no window.
async fn opened(at: std::net::SocketAddr) -> Link {
    use pod_session::{Ask, ClientHandshake, Decoder, OsEntropy, Step};
    let session = ask(at, "/ws?session=new", &good()).await.expect("a session");
    let mut link = Link::start_shared(std::sync::Arc::new(session), Vec::new(), "the server");
    let (mut shakes, open) = ClientHandshake::start(Ask::New, &["replay.v1"], &mut OsEntropy).unwrap();
    link.write_all(&open.to_bytes().unwrap()).await.unwrap();
    let (mut decoder, mut part) = (Decoder::new(), [0; 1]);
    loop {
        // One byte at a time: no record after the ACCEPT is read.
        assert_eq!(soon("the handshake", link.read(&mut part)).await.unwrap(), 1);
        decoder.push(&part);
        if let Some(record) = decoder.next().unwrap()
            && matches!(shakes.handle(record).unwrap(), Step::Established(..))
        {
            return link;
        }
    }
}

/// A target that takes nothing and writes without an end, and clients that send without
/// an end and acknowledge nothing: each session holds no more than its part of the
/// memory that the server counts at its start.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_client_with_no_window_makes_a_session_hold_what_is_counted() {
    pod_testkit::need_loopback!();
    const SESSIONS: usize = 8;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let target = format!("vm={}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((mut tcp, _)) = listener.accept().await {
            held.push(tokio::spawn(async move { while tcp.write_all(&[7; 1 << 16]).await.is_ok() {} }));
        }
    });
    let args = ["--target", &target, "--log-file", "/dev/null", "--resume", "10m"];
    let server = Server::new(&args, &[("PODPORTAL_TOKEN", TOKEN)]);
    let before = anonymous(server.child.id());
    let sent = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut floods = tokio::task::JoinSet::new();
    for _ in 0..SESSIONS {
        let (mut link, sent) = (opened(server.at).await, sent.clone());
        floods.spawn(async move {
            let mut offset = 0;
            loop {
                let bytes = vec![7; 60_000];
                offset += bytes.len() as u64;
                let record = Record::Data { offset: offset - bytes.len() as u64, bytes };
                if link.write_all(&record.to_bytes().unwrap()).await.is_err() {
                    return;
                }
                sent.fetch_add(60_000, std::sync::atomic::Ordering::SeqCst);
            }
        });
    }
    let steady = async {
        loop {
            let now = || sent.load(std::sync::atomic::Ordering::SeqCst);
            let before = now();
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            if before > 0 && before == now() {
                return;
            }
        }
    };
    soon("the clients wait", steady).await;
    let each = (anonymous(server.child.id()) - before) / 1024 / SESSIONS as u64;
    println!("{each} MiB for each session, {} MiB sent", sent.load(std::sync::atomic::Ordering::SeqCst) >> 20);
    assert!(each <= 15, "{each} MiB for each session");
}
