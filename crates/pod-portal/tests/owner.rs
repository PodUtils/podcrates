//! A target with an owner file, on the `/proc` of this host: the file is
//! read for each connection, and each fault has its code.
#![cfg(target_os = "linux")]

mod common;

use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use common::{Served, ask, echo, good, settings, soon};

/// A directory of the test, removed at the end.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A child that ends with the test.
struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Field 22 of the `stat` of a process.
fn start_of(pid: u32) -> String {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    pod_core::proc_stat::after_name(&stat).unwrap()[19].to_string()
}

/// Write the file as a supervisor does: whole, by a rename.
fn write(file: &Path, at: SocketAddr, pid: u32, start: &str) {
    let new = file.with_extension("new");
    let text = serde_json::json!({ "port": at.port(), "pid": pid, "start": start }).to_string();
    std::fs::write(&new, text).unwrap();
    std::fs::rename(&new, file).unwrap();
}

#[tokio::test]
async fn the_owner_file_is_read_for_each_connection() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("qemu-user writes a /proc/PID/stat of its own");
        return;
    }
    let dir = Dir(pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-portal-file").unwrap());
    let file = dir.0.join("vm.json");
    let served = Served::new(settings(&[format!("vm=@{}", file.display())])).await;
    let told = async || match ask(served.at, "/ws", &good()).await {
        Ok(client) => String::from_utf8(soon("the banner", client.read_frame()).await.unwrap().payload).unwrap(),
        Err(answer) => {
            assert_eq!(answer.status, 502, "{}", answer.text);
            assert!(!answer.text.contains("vm.json") && !answer.text.contains("/proc"), "{}", answer.text);
            answer.code().to_string()
        }
    };
    let (own, start) = (std::process::id(), start_of(std::process::id()));
    let (first, second) = (echo("first").await, echo("second").await);
    assert_eq!(told().await, "owner_file_missing");
    write(&file, first, own, &start);
    assert_eq!(told().await, "first");
    // The process started again on another port: no restart of the server.
    write(&file, second, own, &start);
    assert_eq!(told().await, "second");
    write(&file, second, own, "1");
    assert_eq!(told().await, "owner_changed");
    std::fs::write(&file, "{").unwrap();
    assert_eq!(told().await, "owner_file_bad");
    let (_held, refused) = pod_testkit::refused::refused();
    write(&file, refused, own, &start);
    assert_eq!(told().await, "no_listener");
    // Another process of this user does not hold the socket of this one.
    pod_testkit::need_tool!("sleep");
    let other = Killed(Command::new("sleep").arg("60").stdin(Stdio::null()).spawn().unwrap());
    write(&file, second, other.0.id(), &start_of(other.0.id()));
    assert_eq!(told().await, "foreign_listener");
    let any = tokio::net::TcpListener::bind("0.0.0.0:0").await.unwrap();
    write(&file, any.local_addr().unwrap(), own, &start);
    assert_eq!(told().await, "beyond_loopback");
    let status = served.portal.status();
    assert_eq!(status.targets[0].last_error.as_deref(), Some("beyond_loopback"));
    assert_eq!((status.targets[0].kind.as_str(), status.opened_total), ("owner_file", 2));
}
