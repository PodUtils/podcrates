//! One process of a trial on Unix: its own process group, a mark in its
//! environment, a byte limit on stdout and stderr, a kill of the group at
//! the time limit, and the count of the processes that stay after it.
//!
//! A process that stays is found three ways: a member of the process
//! group (`kill(-pgid, 0)`, and on Linux the `pgrp` of each `/proc/PID/stat`),
//! a process with the mark in its environment (Linux, `/proc/PID/environ`:
//! this finds a process that left the group with `setsid`), and a process
//! that holds a pipe of the output open after the kill. The runner kills
//! each one that it finds.

use std::io::Read;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::process::Stdio;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::record::Step;

use crate::MARK_VARIABLE;

/// How long the output pipes can stay open after the end of the step and
/// the kill of what stayed.
const PIPE_GRACE: Duration = Duration::from_secs(2);

/// What one process gave.
pub(crate) struct Ran {
    pub step: Step,
    pub stdout: Kept,
    pub stderr: Kept,
    /// The process group of the step; none when the process did not start.
    pub pgid: Option<i32>,
    /// A pipe of the output was still open a while after the end of the
    /// step: a process that stayed holds it.
    pub held: bool,
}

/// The first bytes of an output, and whether the limit cut it.
#[derive(Default, Clone)]
pub(crate) struct Kept {
    pub bytes: Vec<u8>,
    pub truncated: bool,
}

/// Run `argv` with the mark `mark` for at most `limit`, and keep `keep`
/// bytes of each output.
pub(crate) fn run(argv: &[String], limit: Duration, keep: u64, mark: &str) -> Ran {
    let mut step = Step { argv: argv.to_vec(), exit: None, signal: None, timed_out: false, wall_ns: 0, error: None };
    let mut cmd = std::process::Command::new(&argv[0]);
    cmd.args(&argv[1..])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .env(MARK_VARIABLE, mark)
        .process_group(0);
    let start = Instant::now();
    let mut child = match cmd.spawn() {
        Ok(child) => child,
        Err(e) => {
            step.error = Some(pod_core::text::io_words(&e));
            return Ran { step, stdout: Kept::default(), stderr: Kept::default(), pgid: None, held: false };
        }
    };
    let pgid = child.id() as i32;
    let (out, out_done) = drain(child.stdout.take(), keep);
    let (err, err_done) = drain(child.stderr.take(), keep);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let status = child.wait();
        let _ = tx.send((status, start.elapsed()));
    });
    let (status, wall) = match rx.recv_timeout(limit) {
        Ok(got) => got,
        Err(_) => {
            step.timed_out = true;
            kill_group(pgid);
            rx.recv().unwrap_or_else(|_| (Err(std::io::Error::other("the wait ended")), start.elapsed()))
        }
    };
    step.wall_ns = u64::try_from(wall.as_nanos()).unwrap_or(u64::MAX);
    match status {
        Ok(status) => {
            step.exit = status.code();
            step.signal = status.signal();
        }
        Err(e) => step.error = Some(pod_core::text::io_words(&e)),
    }
    let deadline = Instant::now() + PIPE_GRACE;
    let held = [&out_done, &err_done]
        .iter()
        .any(|done| done.recv_timeout(deadline.saturating_duration_since(Instant::now())).is_err());
    let take = |kept: &Arc<Mutex<Kept>>| kept.lock().map(|k| k.clone()).unwrap_or_default();
    Ran { step, stdout: take(&out), stderr: take(&err), pgid: Some(pgid), held }
}

/// Read `pipe` in a thread: keep `keep` bytes, read and drop the rest.
fn drain(pipe: Option<impl Read + Send + 'static>, keep: u64) -> (Arc<Mutex<Kept>>, mpsc::Receiver<()>) {
    let kept = Arc::new(Mutex::new(Kept::default()));
    let (tx, rx) = mpsc::channel();
    let mine = Arc::clone(&kept);
    std::thread::spawn(move || {
        if let Some(mut pipe) = pipe {
            let mut buf = [0u8; 16 * 1024];
            loop {
                let n = match pipe.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => n,
                };
                if let Ok(mut k) = mine.lock() {
                    let room = keep.saturating_sub(k.bytes.len() as u64) as usize;
                    k.bytes.extend_from_slice(&buf[..n.min(room)]);
                    if n > room {
                        k.truncated = true;
                    }
                }
            }
        }
        let _ = tx.send(());
    });
    (kept, rx)
}

fn kill_group(pgid: i32) {
    // SAFETY: kill(2) with a negative pid signals a process group; it
    // touches no memory of this process.
    unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    }
}

/// The count of the processes that stay in the groups `pgids` or with the
/// mark `mark`; each is killed. With no `/proc`, the count of the groups
/// that stay: the count of their processes is not known.
pub(crate) fn sweep(pgids: &[i32], mark: &str) -> u32 {
    let (count, pids, groups) = match marked(pgids, mark) {
        Some((pids, groups)) => (pids.len(), pids, groups),
        None => {
            // SAFETY: as kill_group; the signal 0 sends nothing, it probes.
            // A zombie of a group also answers it.
            let alive: Vec<i32> = pgids.iter().copied().filter(|g| unsafe { libc::kill(-g, 0) } == 0).collect();
            (alive.len(), Vec::new(), alive)
        }
    };
    // Only a group with a member is signalled: the id of an empty group
    // can be the id of a new process.
    for g in &groups {
        kill_group(*g);
    }
    for pid in &pids {
        // SAFETY: as kill_group, for one process.
        unsafe {
            libc::kill(*pid, libc::SIGKILL);
        }
    }
    u32::try_from(count).unwrap_or(u32::MAX)
}

/// The processes of `/proc` in a group of `pgids` or with the mark `mark`,
/// with no zombie, and the groups that hold one. None with no `/proc`.
fn marked(pgids: &[i32], mark: &str) -> Option<(Vec<i32>, Vec<i32>)> {
    let me = std::process::id() as i32;
    let want = format!("{MARK_VARIABLE}={mark}");
    let dir = std::fs::read_dir("/proc").ok()?;
    let (mut pids, mut groups) = (Vec::new(), Vec::new());
    for entry in dir.flatten() {
        let Some(pid) = entry.file_name().to_str().and_then(|n| n.parse::<i32>().ok()) else { continue };
        if pid == me {
            continue;
        }
        let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else { continue };
        let Some(fields) = pod_core::proc_stat::after_name(&stat) else { continue };
        if fields.first() == Some(&"Z") {
            continue;
        }
        let group = fields.get(2).and_then(|g| g.parse::<i32>().ok()).filter(|g| pgids.contains(g));
        let has_mark = || {
            std::fs::read(entry.path().join("environ"))
                .is_ok_and(|env| env.split(|b| *b == 0).any(|v| v == want.as_bytes()))
        };
        if group.is_some() || has_mark() {
            pids.push(pid);
        }
        if let Some(g) = group
            && !groups.contains(&g)
        {
            groups.push(g);
        }
    }
    Some((pids, groups))
}
