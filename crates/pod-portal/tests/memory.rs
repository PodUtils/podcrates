//! The memory of a server after many logins to a target with an owner file.
#![cfg(target_os = "linux")]

mod common;
#[path = "common/server.rs"]
mod server;

use common::{TOKEN, ask, echo, good, soon};
use server::{Dir, Server};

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
