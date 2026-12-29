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

/// The target of the next test, as a program of its own: it listens at the port
/// of the variable, and tells each client its process id.
#[test]
#[ignore = "it is a program of another test"]
fn a_target_that_listens() {
    use std::io::Write as _;
    let Ok(port) = std::env::var("PORTAL_TEST_PORT") else { return };
    let listener = std::net::TcpListener::bind(("127.0.0.1", port.parse().unwrap())).unwrap();
    while let Ok((mut tcp, _)) = listener.accept() {
        let _ = tcp.write_all(std::process::id().to_string().as_bytes());
    }
}

/// An owner by its program: a new process of it needs no new file. A replaced
/// file is not the program, and its digest still is.
#[tokio::test]
async fn a_program_that_starts_again_needs_no_new_owner_file() {
    pod_testkit::need_loopback!();
    if pod_testkit::host::emulated() {
        pod_testkit::host::skip_line("the program of each process is qemu-user");
        return;
    }
    let dir = Dir(pod_core::files::new_temp_dir(&std::env::temp_dir(), "pod-portal-program").unwrap());
    let (program, file, by_digest) = (dir.0.join("target"), dir.0.join("exe.json"), dir.0.join("digest.json"));
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();
    let port = pod_testkit::listener::free_port();
    let start = || {
        let mut command = Command::new(&program);
        command.args(["--ignored", "--exact", "a_target_that_listens"]).env("PORTAL_TEST_PORT", port.to_string());
        let mut child = Killed(command.stdin(Stdio::null()).stdout(Stdio::null()).spawn().unwrap());
        let at = SocketAddr::from(([127, 0, 0, 1], port));
        pod_testkit::listener::own_listener(&mut child.0, at, common::limit()).expect("the target listens");
        child
    };
    let digest = {
        use sha2::{Digest as _, Sha256};
        Sha256::digest(std::fs::read(&program).unwrap()).iter().map(|b| format!("{b:02x}")).collect::<String>()
    };
    let uid = pod_core::files::euid();
    std::fs::write(&file, serde_json::json!({ "port": port, "exe": program, "uid": uid }).to_string()).unwrap();
    std::fs::write(&by_digest, serde_json::json!({ "port": port, "exe_sha256": digest }).to_string()).unwrap();
    let targets = [format!("exe=@{}", file.display()), format!("digest=@{}", by_digest.display())];
    let served = Served::new(settings(&targets)).await;
    let told = async |target: &str| match ask(served.at, &format!("/ws/{target}"), &good()).await {
        Ok(client) => String::from_utf8(soon("the banner", client.read_frame()).await.unwrap().payload).unwrap(),
        Err(answer) => answer.code().to_string(),
    };
    for _ in 0..3 {
        assert_eq!((told("exe").await, told("digest").await), ("no_listener".into(), "no_listener".into()));
        let target = start();
        // The digest of a large program without optimization can take longer than
        // a dial. It is remembered.
        pod_portal::Owner::read(&by_digest).unwrap().check().unwrap();
        let pid = target.0.id().to_string();
        assert_eq!((told("exe").await, told("digest").await), (pid.clone(), pid));
    }
    let target = start();
    let new = dir.0.join("new");
    std::fs::copy(&program, &new).unwrap();
    std::fs::rename(&new, &program).unwrap();
    assert_eq!((told("exe").await, told("digest").await), ("owner_changed".into(), target.0.id().to_string()));
    std::fs::remove_file(&program).unwrap();
    assert_eq!(told("exe").await, "owner_changed");
    drop(target);
    // This test holds the port: another program of the same user, with the same
    // bytes at another path.
    let _other = std::net::TcpListener::bind(("127.0.0.1", port)).unwrap();
    assert_eq!(told("exe").await, "foreign_listener");
    assert!(pod_portal::Owner::read(&by_digest).unwrap().check().is_ok());
}
