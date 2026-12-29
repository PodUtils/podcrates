//! `podportal serve --supervise`: a parent that starts the server again when it
//! dies.
//!
//! The parent holds a descriptor of the listener and accepts nothing: while no
//! server runs, connects wait in the backlog. It has the SHA-256 of a token of a
//! variable, and it does not read a file of a token. It gives each server the
//! listener again ([`super::kin`]).

use std::os::fd::{AsRawFd as _, OwnedFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::{CommandExt as _, ExitStatusExt as _};
use std::process::{Child, Command, ExitStatus};
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_portal::Note;
use tokio::signal::unix::{Signal, SignalKind, signal};
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::args::{Flags, Given};
use super::kin::{self, Said};
use super::log::Log;
use super::manual;

/// The pause before the first start again, which doubles with each server that
/// did not live for [`GOOD`].
const FIRST: Duration = Duration::from_millis(50);
/// The longest pause.
const LONGEST: Duration = Duration::from_secs(5);
/// A server that lived so long starts the pauses again.
const GOOD: Duration = Duration::from_secs(1);

/// So many servers that die one after the other leave the port to an old server
/// that stands by.
const TRIES: u32 = 3;

/// The exit codes of a server that does not start again: a stop, and settings
/// that are wrong at each start.
const NOT_AGAIN: [i32; 3] = [manual::EXIT_OK, manual::EXIT_USAGE, manual::EXIT_CONFIG];

/// The program of this process, also when its file was replaced.
const SELF: &str = "/proc/self/exe";

/// The signals of the supervisor.
struct Signals {
    term: Signal,
    int: Signal,
    hangup: Signal,
}

fn taken(kind: SignalKind) -> Result<Signal, Failure> {
    signal(kind).map_err(|e| Failure::caused(Stage::Host, Class::Internal, "taking the signals of the supervisor", e))
}

impl Signals {
    fn new() -> Result<Signals, Failure> {
        Ok(Signals {
            term: taken(SignalKind::terminate())?,
            int: taken(SignalKind::interrupt())?,
            hangup: taken(SignalKind::hangup())?,
        })
    }

    /// The next signal for the server: SIGTERM for each signal to stop.
    async fn next(&mut self) -> i32 {
        tokio::select! {
            _ = self.term.recv() => libc::SIGTERM,
            _ = self.int.recv() => libc::SIGTERM,
            _ = self.hangup.recv() => libc::SIGHUP,
        }
    }
}

/// What the supervisor knows.
struct Supervisor<'a> {
    flags: &'a Flags,
    log: &'a Log,
    /// The digest of the token of a variable, for each server.
    digest: Option<String>,
    /// The listener first, then the streams of the old servers that stand by.
    held: Vec<OwnedFd>,
    starts: u32,
}

/// How the time of one server ended.
enum Ended {
    /// No other server starts: this exit code is the one of the supervisor.
    Last(i32),
    /// The server died after it served, or was killed before: the exit code, and
    /// the words for the log.
    Died(i32, String),
}

/// Start the server again until it ends, and give its exit code.
pub fn run(flags: &Flags, given: Given) -> Result<i32, Failure> {
    let digest = given.digest(flags)?;
    let log = Log::open(flags.log, flags.log_file.as_deref())?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the supervisor", e))?;
    let mut supervisor = Supervisor { flags, log: &log, digest, held: Vec::new(), starts: 0 };
    let code = runtime.block_on(supervisor.supervise());
    log.flush();
    code
}

/// The exit code of a process, as a shell gives it.
fn code_of(status: ExitStatus) -> i32 {
    status.code().or_else(|| status.signal().map(|signal| 128 + signal)).unwrap_or(manual::EXIT_INTERNAL)
}

impl Supervisor<'_> {
    async fn supervise(&mut self) -> Result<i32, Failure> {
        let mut signals = Signals::new()?;
        self.log.open_again_at_hangup()?;
        let (mut pause, mut quick) = (FIRST, 0);
        loop {
            let start = Instant::now();
            let (code, how) = match self.one(&mut signals).await {
                Ok(Ended::Last(code)) => return Ok(code),
                Ok(Ended::Died(code, how)) => (code, how),
                // The host has no process for it now.
                Err(e) if !self.held.is_empty() => (manual::code(e.class), e.chain()),
                Err(e) => return Err(e),
            };
            if start.elapsed() >= GOOD {
                (pause, quick) = (FIRST, 0);
            }
            quick += 1;
            if quick >= TRIES && self.old_stands_by() {
                let text = "the new server died again and again, and the old one goes on";
                self.log.note(&Note::error("portal.gives_up", &Failure::new(Stage::Host, Class::Internal, text)));
                return Ok(code);
            }
            self.starts = self.starts.saturating_add(1);
            self.log.note(
                &Note::warn("portal.starts_again")
                    .with("ended", how)
                    .with("starts", self.starts)
                    .with("pause_ms", pause.as_millis() as u64),
            );
            let end = Instant::now() + pause;
            while let Ok(signal) = tokio::time::timeout_at(end, signals.next()).await {
                if signal != libc::SIGHUP {
                    return Ok(manual::EXIT_OK);
                } else if self.flags.log_file.is_none() {
                    return Ok(128 + signal);
                }
            }
            pause = (pause * 2).min(LONGEST);
        }
    }

    fn command(&self) -> Command {
        let mut args = std::env::args_os();
        let mut command = Command::new(SELF);
        command.arg0(args.next().unwrap_or_else(|| "podportal".into()));
        command.args(args.filter(|word| word != "--supervise")).arg("--supervised");
        if let Some(digest) = &self.digest {
            command.env(super::args::DIGEST_VARIABLE, digest);
        }
        // A signal of the terminal comes to the supervisor alone, which gives it
        // on: the second one would cut the drain.
        command.process_group(0);
        command
    }

    fn start(&self) -> Result<(Child, UnixStream), Failure> {
        let failed = |e| Failure::caused(Stage::Host, Class::Internal, "starting the server", e);
        let (ours, theirs) = UnixStream::pair().map_err(failed)?;
        let child = self.command().stdin(OwnedFd::from(theirs)).spawn().map_err(failed)?;
        // A server that died already is seen by its end.
        let _ = kin::start(&ours, self.starts, &self.held);
        Ok((child, ours))
    }

    /// Run one server until its end.
    async fn one(&mut self, signals: &mut Signals) -> Result<Ended, Failure> {
        let mut ends = taken(SignalKind::child())?;
        let (mut child, stream) = self.start()?;
        let pid = child.id();
        // SAFETY: a signal to a child that is not reaped before the last call.
        let tell = |signal| unsafe { libc::kill(pid as libc::pid_t, signal) };
        let (say, mut words) = mpsc::unbounded_channel();
        std::thread::spawn(move || {
            while let Some(word) = kin::said(&stream) {
                let _ = say.send(word);
            }
        });
        // A signal to stop came, and: the server left its port.
        let (mut stopped, mut left) = (false, false);
        // Each word of the server counts, also when its end is seen first.
        let (mut speaks, mut status) = (true, None);
        let status = loop {
            if let Some(status) = status.filter(|_| !speaks) {
                break status;
            }
            tokio::select! {
                word = words.recv(), if speaks => match word {
                    // After a signal to stop, the port is free at once.
                    Some(Said::Holds(fds)) if !stopped => (self.held, left) = (fds, false),
                    Some(Said::Holds(_)) => {}
                    Some(Said::Released) => self.held.truncate(1),
                    Some(Said::Left) => {
                        self.held.clear();
                        left = true;
                    }
                    None => speaks = false,
                },
                _ = ends.recv(), if status.is_none() => status = child.try_wait().ok().flatten(),
                signal = signals.next(), if status.is_none() => {
                    tell(signal);
                    match signal {
                        libc::SIGHUP if self.flags.log_file.is_none() => return Ok(Ended::Last(128 + signal)),
                        libc::SIGHUP => {}
                        _ => {
                            self.held.clear();
                            stopped = true;
                        }
                    }
                }
            }
        };
        let code = code_of(status);
        // A server that did not start says why by its code. One with a wrong
        // setting does not start at the next try either.
        let failed = status.code().is_some_and(|code| self.held.is_empty() || NOT_AGAIN.contains(&code));
        Ok(if stopped || left || failed { Ended::Last(code) } else { Ended::Died(code, status.to_string()) })
    }

    /// Whether an old server waits for the death of the new one: its end of the
    /// stream is open.
    fn old_stands_by(&self) -> bool {
        self.held.iter().skip(1).any(|stream| {
            let mut byte = 0u8;
            // SAFETY: recv(2) writes at most one byte into `byte`.
            let read = unsafe {
                let flags = libc::MSG_PEEK | libc::MSG_DONTWAIT;
                libc::recv(stream.as_raw_fd(), (&raw mut byte).cast(), 1, flags)
            };
            read < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock
        })
    }
}
