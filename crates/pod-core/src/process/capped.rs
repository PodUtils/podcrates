//! One run of a program with no shell, no `PATH` search and no inherited
//! environment, whose stdout and stderr go to the sinks of the caller up to
//! a byte limit each. Past the limit the copy stops, and the rest is read
//! and counted, so that the program does not block on a full pipe and the
//! sink does not grow past the limit.
//!
//! The program runs in its own process group. At its end, or at the time
//! limit, the group gets `SIGKILL`: a child that it left behind cannot hold
//! the pipes open, and the run ends.

use std::ffi::OsString;
use std::io::{self, Write};
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::{RunFault, Stream, copy_capped};

/// How a capped run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capped {
    /// The exit code; none when a signal ended the program.
    pub code: Option<i32>,
    /// The signal that ended the program.
    pub signal: Option<i32>,
    /// True when the time limit ended the program.
    pub timed_out: bool,
    pub stdout: Stream,
    pub stderr: Stream,
}

/// A program to run. `program` is an absolute path; `argv` is the whole
/// argument vector, with the name of the program first. `env` is the whole
/// environment: the run adds nothing to it.
#[derive(Debug, Clone, Copy)]
pub struct Spec<'a> {
    pub program: &'a Path,
    pub argv: &'a [OsString],
    pub env: &'a [(OsString, OsString)],
    pub input: &'a [u8],
    /// The most bytes of stdout, and of stderr, that go to a sink.
    pub keep: u64,
    /// The time limit of the run.
    pub limit: Duration,
}

/// Run `spec`. The first `spec.keep` bytes of stdout go to `stdout`, and of
/// stderr to `stderr`. A path that is not absolute is
/// [`RunFault::Start`] with [`io::ErrorKind::InvalidInput`]: no search
/// gives another program than the one named.
pub fn run_capped<O, E>(spec: &Spec<'_>, stdout: O, stderr: E) -> Result<Capped, RunFault>
where
    O: Write + Send + 'static,
    E: Write + Send + 'static,
{
    if !spec.program.is_absolute() {
        let why = format!("the program {:?} is not an absolute path", spec.program);
        return Err(RunFault::Start(io::Error::new(io::ErrorKind::InvalidInput, why)));
    }
    let mut command = Command::new(spec.program);
    if let Some((name, rest)) = spec.argv.split_first() {
        command.arg0(name).args(rest);
    }
    let mut child = command
        .env_clear()
        .envs(spec.env.iter().map(|(k, v)| (k, v)))
        .process_group(0)
        .stdin(if spec.input.is_empty() { Stdio::null() } else { Stdio::piped() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(RunFault::Start)?;
    let group = child.id() as libc::pid_t;
    let out = copy_capped(child.stdout.take(), stdout, spec.keep);
    let err = copy_capped(child.stderr.take(), stderr, spec.keep);
    let writer = child.stdin.take().map(|mut pipe| {
        let bytes = spec.input.to_vec();
        // A program that does not read its stdin closes the pipe: the error
        // of the write is no failure of the run.
        std::thread::spawn(move || drop(pipe.write_all(&bytes)))
    });
    let deadline = Instant::now() + spec.limit;
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(10)),
            Ok(None) => {
                timed_out = true;
                kill_group(group);
                match child.wait() {
                    Ok(status) => break status,
                    Err(e) => return Err(RunFault::Wait(e)),
                }
            }
            Err(e) => {
                kill_group(group);
                let _ = child.wait();
                return Err(RunFault::Wait(e));
            }
        }
    };
    // A child of the program that is still alive holds the pipes open.
    kill_group(group);
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    let stdout = out.join().map(|(_, s)| s).unwrap_or_default();
    let stderr = err.join().map(|(_, s)| s).unwrap_or_default();
    Ok(Capped { code: status.code(), signal: status.signal(), timed_out, stdout, stderr })
}

fn kill_group(group: libc::pid_t) {
    // SAFETY: kill(2) with a negative pid sends to the process group that
    // the spawn made; a group with no member gives ESRCH, which is no fault.
    unsafe { libc::kill(-group, libc::SIGKILL) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct Shared(Arc<Mutex<Vec<u8>>>);

    impl Write for Shared {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    fn sh(script: &str, env: &[(OsString, OsString)], input: &[u8], keep: u64) -> (Capped, Vec<u8>, Vec<u8>) {
        let argv = ["sh", "-c", script].map(OsString::from);
        let spec =
            Spec { program: Path::new("/bin/sh"), argv: &argv, env, input, keep, limit: Duration::from_secs(20) };
        let (out, err) = (Shared::default(), Shared::default());
        let capped = run_capped(&spec, out.clone(), err.clone()).expect("a run");
        let take = |s: Shared| s.0.lock().unwrap().clone();
        (capped, take(out), take(err))
    }

    #[test]
    fn a_capped_run_keeps_the_limit_and_counts_the_rest() {
        let (capped, out, err) = sh("head -c 100000 /dev/zero; echo e >&2", &[], b"", 1000);
        assert_eq!(capped.code, Some(0));
        assert_eq!(out.len(), 1000);
        assert_eq!(capped.stdout, Stream { kept: 1000, cut: 99_000 });
        assert_eq!(err, b"e\n");
        assert!(!capped.stderr.truncated());
    }

    #[test]
    fn a_capped_run_has_only_the_environment_that_it_is_given() {
        let env = [(OsString::from("ONLY"), OsString::from("this"))];
        let (capped, out, _) = sh("cat; echo \"[$ONLY][$HOME]\"", &env, b"in ", 1000);
        assert_eq!(capped.code, Some(0));
        assert_eq!(out, b"in [this][]\n");
    }

    #[test]
    fn a_name_that_is_not_absolute_does_not_start() {
        let argv = [OsString::from("sh")];
        let spec = Spec {
            program: Path::new("sh"),
            argv: &argv,
            env: &[],
            input: b"",
            keep: 1,
            limit: Duration::from_secs(1),
        };
        let fault = run_capped(&spec, io::sink(), io::sink()).expect_err("no search");
        assert!(matches!(fault, RunFault::Start(ref e) if e.kind() == io::ErrorKind::InvalidInput), "{fault}");
    }

    #[test]
    fn the_time_limit_ends_the_program_and_its_children() {
        let argv = ["sh", "-c", "sleep 30 & sleep 30"].map(OsString::from);
        let spec = Spec {
            program: Path::new("/bin/sh"),
            argv: &argv,
            env: &[],
            input: b"",
            keep: 10,
            limit: Duration::from_millis(200),
        };
        let started = Instant::now();
        let capped = run_capped(&spec, io::sink(), io::sink()).expect("a run");
        assert!(capped.timed_out);
        assert_eq!(capped.signal, Some(libc::SIGKILL));
        assert!(started.elapsed() < Duration::from_secs(20), "a child held the pipes open");
    }
}
