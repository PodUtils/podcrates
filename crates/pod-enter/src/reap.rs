//! The end of each process of a payload that has no PID namespace
//! (T-3455, PodUtils/podcrates#317, ask 3).
//!
//! The end of the init of a PID namespace ends each process in it. An entry
//! that traded the namespace for a bound `/proc` ([`crate::ProcMode`]) has no
//! init, so a process that the payload forked twice would outlive the child.
//! Then the child stays as the relay of the payload and as its child
//! subreaper (`PR_SET_CHILD_SUBREAPER`): an orphan of the payload comes to
//! the relay, never to init, also one that called `setsid`. The relay ends
//! each child that is left when the payload ends ([`sweep`]), and
//! [`Child::end`] does it for a caller that ends the run.
//!
//! Where the caller has a cgroup that it can write (`pod-hostprobe`,
//! `cgroup::probe`), the entry also makes a leaf there and moves the relay
//! into it: `cgroup.kill` ends the relay too, so a relay that died by a
//! signal leaves no process. The subreaper stays the base, because the move
//! needs the rights of the caller on the leaf, and the relay forks before
//! the move may be done.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pod_hostprobe::cgroup::{self, Delegation, Reason};
use pod_hostprobe::sys::{self, CBuf};

use crate::ns_pid::Pid;
use crate::{Child, Result, errno_failure};

/// How [`Child::end`] ends each process of the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reap {
    /// The init of the PID namespace of the payload: its end ends each
    /// process in the namespace.
    PidNamespace,
    /// The child only. A process that the payload forked twice can stay;
    /// the text says why the entry has no better way.
    ChildOnly(String),
    /// The child is the relay and the child subreaper of the payload: each
    /// descendant is a descendant of the relay until it ends.
    Subreaper,
    /// [`Reap::Subreaper`], and the relay is in this cgroup leaf, which
    /// `cgroup.kill` ends as a whole.
    Cgroup(PathBuf),
}

/// The rounds that the sweep and [`Child::end`] try. A round ends each
/// child that exists; a process that forks again at the kill needs the
/// next round.
const ROUNDS: usize = 1000;

/// The file that lists the children of the relay, as the relay opens it
/// (`/proc/thread-self` is the task of the relay, which has one thread).
const OWN_CHILDREN: &str = "/proc/thread-self/children";

/// The made leaf, before the fork.
pub(crate) struct Setup {
    children: Option<CBuf>,
    leaf: std::result::Result<PathBuf, String>,
}

impl Setup {
    /// What the fork of `pid` needs: for a relay that reaps, the path of
    /// its children file and a cgroup leaf where the caller has one.
    pub(crate) fn of(pid: &Pid) -> Setup {
        if !pid.reap {
            return Setup { children: None, leaf: Err(String::new()) };
        }
        Setup { children: CBuf::new(OWN_CHILDREN), leaf: make_leaf() }
    }

    /// For the relay: the children file.
    pub(crate) fn children(&self) -> Option<&CBuf> {
        self.children.as_ref()
    }

    /// In the parent, after the fork: put the relay `child` into the leaf,
    /// and say how the run ends.
    pub(crate) fn finish(self, pid: &Pid, child: i64) -> Reap {
        if pid.own {
            return Reap::PidNamespace;
        }
        if !pid.reap {
            return Reap::ChildOnly("the payload shares the PID namespace of the caller".into());
        }
        let moved = self.leaf.and_then(|p| match std::fs::write(p.join("cgroup.procs"), child.to_string()) {
            Ok(()) => Ok(p),
            Err(e) => {
                let _ = std::fs::remove_dir(&p);
                Err(format!("the relay did not enter the cgroup leaf: {e}"))
            }
        });
        let listed = children_of(child).is_some();
        match (moved, listed) {
            (Ok(leaf), _) => Reap::Cgroup(leaf),
            (Err(_), true) => Reap::Subreaper,
            (Err(why), false) => Reap::ChildOnly(format!(
                "no cgroup leaf ({why}), and the kernel gives no children file for the relay: a process \
                 that the payload forked twice can stay"
            )),
        }
    }

    /// The fork failed: remove the leaf.
    pub(crate) fn discard(self) {
        if let Ok(p) = self.leaf {
            let _ = std::fs::remove_dir(p);
        }
    }
}

/// A leaf in the nearest cgroup that the caller can write, or the reason.
fn make_leaf() -> std::result::Result<PathBuf, String> {
    static N: AtomicU32 = AtomicU32::new(0);
    let leg = cgroup::probe();
    let dir = match leg.verdict {
        Delegation::Delegated { path, .. } | Delegation::None(Reason::MissingControllers { path, .. }) => path,
        Delegation::None(r) => return Err(format!("no writable cgroup: {r:?}")),
    };
    let leaf = dir.join(format!("pod-enter-{}-{}", sys::getpid(), N.fetch_add(1, Ordering::Relaxed)));
    std::fs::create_dir(&leaf).map(|()| leaf).map_err(|e| format!("mkdir in {}: {e}", dir.display()))
}

/// The children of the process `pid` that has one thread, from its file;
/// `None` where it has none (the process ended, or no `CONFIG_PROC_CHILDREN`).
fn children_of(pid: i64) -> Option<Vec<i64>> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children")).ok()?;
    Some(text.split_ascii_whitespace().filter_map(|w| w.parse().ok()).collect())
}

/// In the relay, when the payload ended: end each child that is left, and
/// reap it, until none is left. The relay is their parent, so the kernel
/// keeps their pids until it reaps them. Async-signal-safe.
pub(crate) fn sweep(children: &CBuf) {
    for _ in 0..ROUNDS {
        let mut buf = [0u8; 4096];
        let Ok(fd) = sys::open(children, sys::O_RDONLY | sys::O_CLOEXEC, 0) else { return };
        let got = sys::read(fd, &mut buf);
        let _ = sys::close(fd);
        let Ok(n) = got else { return };
        // Each pid is followed by a space; a last one that the buffer cut is
        // for the next round.
        let (mut num, mut killed) = (0i64, 0);
        for &b in &buf[..n as usize] {
            match b {
                b'0'..=b'9' => num = num.saturating_mul(10).saturating_add(i64::from(b - b'0')),
                b' ' if num > 0 => {
                    let _ = sys::kill(num, 9);
                    (num, killed) = (0, killed + 1);
                }
                _ => num = 0,
            }
        }
        if killed == 0 {
            return;
        }
        // One child that ended, or none: `ECHILD` ends the sweep.
        let mut status = 0i32;
        loop {
            match sys::wait4(-1, &mut status) {
                Err(e) if e == sys::EINTR => {}
                Err(_) => return,
                Ok(_) => break,
            }
        }
    }
}

/// Give SIGKILL to each pid that `list` gives twice. A pidfd of each pid
/// first, then the second list: a pid that is in both lists names the
/// process of the first, so a pid that the kernel used again gets nothing.
/// The number of processes that it signalled.
fn kill_listed(list: &dyn Fn() -> Option<Vec<i64>>) -> usize {
    let Some(first) = list() else { return 0 };
    let opened: Vec<(i64, i64)> = first.iter().filter_map(|&p| sys::pidfd_open(p).ok().map(|fd| (p, fd))).collect();
    let again = list().unwrap_or_default();
    let mut sent = 0;
    for (pid, fd) in opened {
        if again.contains(&pid) && sys::pidfd_send_signal(fd, 9).is_ok() {
            sent += 1;
        }
        let _ = sys::close(fd);
    }
    sent
}

/// Repeat [`kill_listed`] until the list is empty.
fn kill_until_empty(list: &dyn Fn() -> Option<Vec<i64>>) {
    for _ in 0..ROUNDS {
        if list().is_none_or(|l| l.is_empty()) {
            return;
        }
        kill_listed(list);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// End each process of a cgroup: `cgroup.kill`, or each pid of
/// `cgroup.procs` where the kernel has no such file.
fn kill_cgroup(leaf: &Path) -> std::io::Result<()> {
    match std::fs::write(leaf.join("cgroup.kill"), "1") {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let procs = leaf.join("cgroup.procs");
            kill_until_empty(&|| {
                let text = std::fs::read_to_string(&procs).ok()?;
                Some(text.split_ascii_whitespace().filter_map(|w| w.parse().ok()).collect())
            });
            Ok(())
        }
        r => r,
    }
}

impl Reap {
    /// After the end of the child: end what is left in the leaf, and remove
    /// it. Best effort.
    pub(crate) fn release(&self) {
        if let Reap::Cgroup(leaf) = self {
            let _ = kill_cgroup(leaf);
            let _ = std::fs::remove_dir(leaf);
        }
    }
}

impl Child {
    /// End the payload and each process that it left (SIGKILL), by
    /// [`Child::reap`]. For a payload in a PID namespace, the end of its init
    /// does it. With no PID namespace, a kill of [`Child::pid`] alone leaves
    /// each process that the payload forked twice: only this call reaches
    /// them. It does not wait: [`Child::wait`] reaps the child after it.
    pub fn end(&self) -> Result<()> {
        match &self.reap {
            Reap::PidNamespace | Reap::ChildOnly(_) => self.kill_child(),
            Reap::Subreaper => {
                self.end_children();
                Ok(())
            }
            Reap::Cgroup(leaf) => {
                self.end_children();
                kill_cgroup(leaf)
                    .map_err(|e| crate::Error::runtime(pod_core::Class::Unavailable, format!("cgroup.kill: {e}")))
            }
        }
    }

    fn kill_child(&self) -> Result<()> {
        match sys::kill(self.pid, 9) {
            Ok(_) => Ok(()),
            Err(e) if e == sys::ESRCH => Ok(()),
            Err(e) => Err(errno_failure("kill of the payload failed", e)),
        }
    }

    /// End each child of the relay until it has none: its own sweep ends the
    /// rest when the payload is gone.
    fn end_children(&self) {
        kill_until_empty(&|| children_of(self.pid));
    }
}

#[cfg(test)]
mod tests;
