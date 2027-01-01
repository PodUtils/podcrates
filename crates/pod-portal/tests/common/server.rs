//! The binary `podportal` as a child of a test, and its files.

#![allow(dead_code)]

use std::io::Read as _;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use crate::common::{TOKEN, limit, soon};

pub const EXE: &str = env!("CARGO_BIN_EXE_podportal");

/// A directory of the test for its files and its socket, removed at the end.
pub struct Dir(pub PathBuf);

impl Dir {
    pub fn new(name: &str) -> Dir {
        let dir = pod_testkit::host::socket_dir(name);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }

    pub fn path(&self, leaf: &str) -> String {
        self.0.join(leaf).display().to_string()
    }
}

/// End each server whose command line has a path in `dir`. A server outlives its
/// supervisor, and a start that fails ends the supervisor alone.
#[cfg(target_os = "linux")]
fn end_servers(dir: &std::path::Path) {
    let within = [dir.as_os_str().as_encoded_bytes(), b"/"].concat();
    for entry in std::fs::read_dir("/proc").into_iter().flatten().flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|name| name.parse::<i32>().ok()) else { continue };
        let line = std::fs::read(entry.path().join("cmdline")).unwrap_or_default();
        let words: Vec<&[u8]> = line.split(|byte| *byte == 0).collect();
        if words.get(1) == Some(&&b"serve"[..]) && words.iter().any(|word| word.starts_with(&within)) {
            // SAFETY: a signal to a server that this test started: no other one has
            // the directory.
            unsafe { libc::kill(pid, libc::SIGKILL) };
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        #[cfg(target_os = "linux")]
        end_servers(&self.0);
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub fn podportal(args: &[&str]) -> Command {
    let mut command = Command::new(EXE);
    command.args(args).env_remove("PODPORTAL_TOKEN").env_remove("PODPORTAL_TOKEN_SHA256").env_remove("PAGER");
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    command
}

pub fn run(args: &[&str]) -> (Option<i32>, String, String) {
    let Output { status, stdout, stderr } = podportal(args).output().expect("podportal runs");
    (status.code(), String::from_utf8(stdout).unwrap(), String::from_utf8(stderr).unwrap())
}

/// A server that listens, and that a failed test does not leave behind.
pub struct Server {
    pub child: Child,
    pub at: SocketAddr,
}

impl Server {
    /// Start `podportal serve` with `args` and the variables `vars`.
    pub fn new(args: &[&str], vars: &[(&str, &str)]) -> Server {
        let started = pod_testkit::listener::start(limit(), |port| {
            let listen = format!("127.0.0.1:{port}");
            let mut command = podportal(&["serve", "--listen", &listen]);
            command.args(args).envs(vars.iter().copied()).spawn().expect("podportal starts")
        });
        let (child, port) = started.expect("a server");
        Server { child, at: SocketAddr::from(([127, 0, 0, 1], port)) }
    }

    /// Start `podportal serve` at `at`, a port that another server left.
    pub fn after(at: SocketAddr, args: &[&str]) -> Server {
        let mut command = podportal(&["serve", "--listen", &at.to_string()]);
        let mut child = command.args(args).env("PODPORTAL_TOKEN", TOKEN).spawn().expect("podportal starts");
        let listens = pod_testkit::listener::own_listener(&mut child, at, limit());
        let server = Server { child, at };
        listens.expect("the second server listens");
        server
    }

    pub fn signal(&self, signal: i32) {
        // SAFETY: a signal to a child that this test holds.
        assert_eq!(unsafe { libc::kill(self.child.id() as i32, signal) }, 0);
    }

    /// The exit code and the error output, once the server ended.
    pub fn end(&mut self) -> (Option<i32>, String) {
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

/// Wait for the status socket, which a server makes after it listens.
pub async fn made(socket: &str) {
    soon("the status socket", async {
        while !std::path::Path::new(socket).exists() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
}

/// Wait until the server with the process id `pid` answers at `socket`, and give
/// its status.
pub async fn answers(socket: &str, pid: u32) -> pod_portal::Status {
    let start = Instant::now();
    let mut attempts = 0;
    let mut last_pid = None;
    let mut last_code = None;
    let reply = tokio::time::timeout(limit(), async {
        loop {
            attempts += 1;
            let (code, json, _) = run(&["status", "--socket", socket, "--json"]);
            last_code = code;
            if code == Some(0) {
                let status: pod_portal::Status = serde_json::from_str(&json).unwrap();
                last_pid = Some(status.pid);
                if status.pid == pid {
                    return status;
                }
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    reply.unwrap_or_else(|_| {
        let socket_exists = std::path::Path::new(socket).exists();
        panic!(
            "the status of the new server: not in time; wanted {pid}, last pid {last_pid:?}, last exit {last_code:?}, socket exists {socket_exists}, {attempts} probes in {:?}",
            start.elapsed()
        );
    })
}
