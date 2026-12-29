//! The end of an old server that hangs, for a new one that takes its port.
//!
//! A process ends only when each of these holds, and all of them are read while
//! a pidfd holds the process, so that no other process with its id can be meant:
//!
//! * it is the process that the kernel names for the status socket, or, when
//!   that socket takes no more connections, the only one that passes the rest;
//! * it had the same start time before the wait for its answer;
//! * the status socket and the sockets that listen at the address are those of
//!   before the wait: a new server that took the place in the meantime passes
//!   each other check;
//! * each of its user ids is the one of this process;
//! * it holds each socket that listens at the address;
//! * its command line is one of `serve` whose `--status-socket` leads to the
//!   same socket.

use std::net::SocketAddr;
use std::os::unix::ffi::OsStrExt as _;
use std::os::unix::fs::{FileTypeExt as _, MetadataExt as _};
use std::path::{Path, PathBuf};
use std::time::Duration;

use pod_hostprobe::sys;

use crate::listeners::{Order, Six, on_port};
use crate::process::{Process, all};

/// A handle of one process, also after its end.
struct Handle(i64);

impl Handle {
    fn of(pid: u32) -> Result<Handle, String> {
        // The pidfd has O_CLOEXEC from the kernel.
        sys::pidfd_open(i64::from(pid))
            .map(Handle)
            .map_err(|e| format!("pidfd_open of the process {pid}: {}", e.name()))
    }

    /// Whether the process ended within `limit`.
    fn ended(&self, limit: Duration) -> bool {
        let mut fds = [sys::PollFd { fd: self.0 as i32, events: sys::POLLIN, revents: 0 }];
        let limit = i64::try_from(limit.as_millis()).unwrap_or(i64::MAX);
        sys::ppoll(&mut fds, limit).is_ok_and(|ready| ready > 0)
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = sys::close(self.0);
    }
}

/// A process that can be the old server.
struct Suspect {
    pid: u32,
    start: String,
    handle: Handle,
}

impl Suspect {
    fn of(pid: u32) -> Result<Suspect, String> {
        let handle = Handle::of(pid)?;
        let start = Process::of(Path::new("/"), pid).start().ok_or_else(|| format!("the process {pid} ended"))?;
        Ok(Suspect { pid, start, handle })
    }

    /// Why this process is not the server of the status socket `status` that
    /// listens with the sockets `listening`.
    fn is_not(&self, status: &Path, listening: &[u64]) -> Option<String> {
        let process = Process::of(Path::new("/"), self.pid);
        let checks: [(&str, &dyn Fn() -> bool); 5] = [
            ("this is the new server", &|| self.pid != std::process::id()),
            ("another user has it", &|| process.is_of(pod_core::files::euid())),
            ("it does not hold each listener of the address", &|| {
                process.sockets().is_ok_and(|held| listening.iter().all(|inode| held.contains(inode)))
            }),
            ("its command line is not the one of a server with this status socket", &|| serves(&process, status)),
            // Last: each read above was of this process.
            ("it changed", &|| process.start().as_ref() == Some(&self.start) && !self.handle.ended(Duration::ZERO)),
        ];
        let not = checks.into_iter().find(|(_, holds)| !holds())?;
        Some(format!("the process {} is not proven to be the old server: {}", self.pid, not.0))
    }
}

/// Whether the command line of `process` is `serve` with the status socket
/// `status`, by the file that its path leads to.
fn serves(process: &Process, status: &Path) -> bool {
    let line = std::fs::read(process.dir.join("cmdline")).unwrap_or_default();
    let words: Vec<&[u8]> = line.split(|byte| *byte == 0).collect();
    let flag: &[u8] = b"--status-socket";
    let path = words.iter().enumerate().find_map(|(n, word)| match word.strip_prefix(flag)? {
        [] => words.get(n + 1).copied(),
        [b'=', path @ ..] => Some(path),
        _ => None,
    });
    let file = |path: &Path| std::fs::metadata(path).ok().map(|m| (m.file_type().is_socket(), m.dev(), m.ino()));
    let (Some(path), Some(want)) = (path, file(status)) else { return false };
    // A relative path is one of its working directory.
    let path = process.dir.join("cwd").join(Path::new(std::ffi::OsStr::from_bytes(path)));
    // A supervisor holds the port too, and starts the next server.
    let server = words.get(1) == Some(&&b"serve"[..]) && !words.contains(&&b"--supervise"[..]);
    server && want.0 && file(&path) == Some(want)
}

/// What a server has: its status socket, by its file and the last change of it,
/// and the sockets that listen at the address.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Place {
    socket: Option<(u64, u64, i64, i64)>,
    listening: Vec<u64>,
}

impl Place {
    fn now(status: &Path, listen: SocketAddr) -> Result<Place, String> {
        let rows = on_port(Path::new("/"), listen.port(), Order::of_host(), &Six::default())
            .map_err(|_| "the sockets of this host cannot be read".to_string())?;
        let mut listening: Vec<u64> =
            rows.iter().filter(|(ip, _)| *ip == listen.ip()).map(|(_, inode)| *inode).collect();
        listening.sort_unstable();
        let socket = std::fs::metadata(status).ok().map(|m| (m.dev(), m.ino(), m.ctime(), m.ctime_nsec()));
        Ok(Place { socket, listening })
    }
}

/// The old server at a status socket, from before the wait for its answer.
pub struct OldServer {
    status: PathBuf,
    listen: SocketAddr,
    /// What it had before the wait.
    had: Result<Place, String>,
    /// None when the status socket takes no connection: the kernel names no
    /// process then.
    named: Option<Result<Suspect, String>>,
}

/// An old server that hung and that [`OldServer::end`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HungEnded {
    pub pid: u32,
}

impl OldServer {
    /// The server at the status socket `status` that listens at `listen`. Call it
    /// before the wait for its answer.
    pub fn at(status: &Path, listen: SocketAddr) -> OldServer {
        OldServer { status: status.to_path_buf(), listen, had: Place::now(status, listen), named: None }
    }

    /// The same server, whose process is `pid` where the kernel names it.
    pub fn named(self, pid: Option<u32>) -> OldServer {
        OldServer { named: pid.map(Suspect::of), ..self }
    }

    /// Whether another server took the place since [`OldServer::at`], as a
    /// second new server that ended the old one first: ask that one.
    pub fn replaced(&self) -> bool {
        Place::now(&self.status, self.listen)
            .is_ok_and(|now| !now.listening.is_empty() && self.had.as_ref() != Ok(&now))
    }

    /// End the server, which gave no answer, with SIGKILL, and wait for its end
    /// for `limit`. None when nothing listens at its address: the port is free
    /// without it. The failure says why the process is not proven to be the old
    /// server, or that it does not end.
    pub fn end(self, limit: Duration) -> Result<Option<HungEnded>, String> {
        let now = Place::now(&self.status, self.listen)?;
        if now.listening.is_empty() {
            return Ok(None);
        }
        if self.had? != now {
            return Err("another server has the port or the status socket now".to_string());
        }
        let listening = now.listening;
        let old = match self.named {
            Some(named) => {
                let named = named?;
                if let Some(why) = named.is_not(&self.status, &listening) {
                    return Err(why);
                }
                named
            }
            None => {
                let each = all(Path::new("/")).into_iter().filter_map(|pid| Suspect::of(pid).ok());
                let mut proven = each.filter(|one| one.is_not(&self.status, &listening).is_none());
                match (proven.next(), proven.next()) {
                    (Some(one), None) => one,
                    _ => return Err("no process is proven to be the old server".to_string()),
                }
            }
        };
        sys::pidfd_send_signal(old.handle.0, i64::from(libc::SIGKILL))
            .map_err(|e| format!("the signal to the old server {}: {}", old.pid, e.name()))?;
        match old.handle.ended(limit) {
            true => Ok(Some(HungEnded { pid: old.pid })),
            false => Err(format!("the old server {} does not end", old.pid)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::net::UnixListener;
    use std::process::{Command, Stdio};

    use super::*;

    /// A process that passes each check but one is not the old server: its
    /// sockets, its status socket, its start and its end each count.
    #[test]
    fn a_process_that_fails_one_check_is_not_the_old_server() {
        pod_testkit::need_tool!("sh");
        let dir = pod_testkit::host::socket_dir("portal-suspect");
        std::fs::create_dir_all(&dir).unwrap();
        let (status, other) = (dir.join("s"), dir.join("o"));
        let _sockets = [&status, &other].map(|path| UnixListener::bind(path).unwrap());
        std::fs::write(dir.join("serve"), "read line\n").unwrap();
        // Its command line is the one of a server: sh serve --status-socket s.
        let mut command = Command::new("sh");
        command.args(["serve", "--status-socket", "s"]).current_dir(&dir).stdin(Stdio::piped());
        let mut child = command.spawn().unwrap();
        let end = std::time::Instant::now() + pod_testkit::host::scaled(Duration::from_secs(20));
        let not = |suspect: &Suspect, status: &Path, listening: &[u64]| suspect.is_not(status, listening);
        let mut suspect = Suspect::of(child.id()).unwrap();
        // The child has the command line of this test until its exec.
        while not(&suspect, &status, &[]).is_some() {
            assert!(std::time::Instant::now() < end, "{:?}", not(&suspect, &status, &[]));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(not(&suspect, &status, &[1]).unwrap().contains("each listener"));
        assert!(not(&suspect, &other, &[]).unwrap().contains("command line"));
        let start = std::mem::replace(&mut suspect.start, "1".to_string());
        assert!(not(&suspect, &status, &[]).unwrap().contains("it changed"), "another process has the id");
        suspect.start = start;
        assert_eq!(not(&suspect, &status, &[]), None);
        child.kill().unwrap();
        assert!(suspect.handle.ended(Duration::from_secs(20)));
        assert!(not(&suspect, &status, &[]).is_some(), "it ended, and nobody reaped it");
        child.wait().unwrap();
        assert!(sys::pidfd_send_signal(suspect.handle.0, 0).is_err(), "the handle names no later process");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// A second new server ended the old one and took its place during the wait. It
    /// passes each check of a process, and it lives: its status socket, or its
    /// listener, is not the one of before.
    #[test]
    fn a_new_server_that_took_the_place_during_the_wait_is_not_ended() {
        pod_testkit::need_tool!("sh");
        pod_testkit::need_loopback!();
        let dir = pod_testkit::host::socket_dir("portal-second");
        std::fs::create_dir_all(&dir).unwrap();
        let status = dir.join("s");
        let limit = pod_testkit::host::scaled(Duration::from_secs(20));
        let old = UnixListener::bind(&status).unwrap();
        std::fs::write(dir.join("serve"), "read line\n").unwrap();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        // The process holds the listener as its standard output.
        let mut command = Command::new("sh");
        command.args(["serve", "--status-socket", "s"]).current_dir(&dir).stdin(Stdio::piped());
        let held = std::os::fd::OwnedFd::from(listener.try_clone().unwrap());
        let mut child = command.stdout(Stdio::from(held)).spawn().unwrap();
        let before = OldServer::at(&status, at);
        assert!(!before.replaced());
        std::fs::remove_file(&status).unwrap();
        let _new = UnixListener::bind(&status).unwrap();
        drop(old);
        let end = std::time::Instant::now() + limit;
        let suspect = Suspect::of(child.id()).unwrap();
        let listening = Place::now(&status, at).unwrap().listening;
        while let Some(why) = suspect.is_not(&status, &listening) {
            assert!(std::time::Instant::now() < end, "{why}");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(before.replaced());
        assert!(before.end(limit).unwrap_err().contains("another server"));
        let mut other = OldServer::at(&status, at);
        other.had.as_mut().unwrap().listening[0] += 1;
        assert!(other.replaced(), "another listener");
        assert!(other.end(limit).unwrap_err().contains("another server"));
        assert!(child.try_wait().unwrap().is_none(), "the new server lives");
        // It is ended when it hangs itself: nothing changed during the wait.
        assert_eq!(OldServer::at(&status, at).end(limit), Ok(Some(HungEnded { pid: child.id() })));
        child.wait().unwrap();
        // The command has a descriptor too, and so has a child of another test
        // until its exec.
        drop((listener, command));
        while OldServer::at(&status, at).end(limit) != Ok(None) {
            assert!(std::time::Instant::now() < end, "somebody listens");
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// The process of another user is not the old server.
    #[test]
    fn a_process_of_another_user_is_not_the_old_server() {
        let own = Process::of(Path::new("/"), std::process::id());
        assert!(own.is_of(pod_core::files::euid()) && !own.is_of(pod_core::files::euid() + 1));
        assert!(!Process::of(Path::new("/"), u32::MAX).is_of(pod_core::files::euid()));
    }
}
