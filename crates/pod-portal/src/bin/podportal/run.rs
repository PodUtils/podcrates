//! `podportal serve`: the listener, the log, the status socket and the
//! signals around a [`Portal`].

use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_portal::{Note, Portal, Started};
use tokio::net::TcpListener;

use super::args::{Flags, Given};
use super::kin::Supervisor;
use super::log::Log;
use super::manual;
use super::replace::{self, Entry, Handing};
use super::start::{self, Begun, Stopped};

/// The most threads that carry connections: the copy of 32 connections needs
/// no more, and a host shows each of its processors to a container.
const THREADS: usize = 4;

/// Serve until a signal to stop, and give the exit code. A failure after the
/// log is open is a line of it: with the log on the error output, that line
/// is the only one, so that each line there is of the log.
pub fn serve(flags: &Flags, given: Given) -> Result<i32, Failure> {
    let supervisor = flags.supervised.then(Supervisor::at_input).transpose()?;
    let settings = flags.settings(given)?;
    let memory = super::memory::note(&settings);
    let entry = settings.entry_digest();
    let log = Arc::new(Log::open(flags.log, flags.log_file.as_deref())?);
    let sink = log.clone();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(THREADS);
    let served = pod_alloc::runtime(tokio::runtime::Builder::new_multi_thread().worker_threads(threads).enable_all())
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the threads of the server", e).into())
        .and_then(|runtime| {
            if let Some(note) = &memory {
                log.note(note);
            }
            let portal = Portal::new(settings, Arc::new(move |note: &Note| sink.note(note)))?;
            let served = runtime.block_on(until_stopped(flags, entry, portal, supervisor.as_ref(), &log));
            // A read of an owner file that hangs does not hold the exit.
            runtime.shutdown_timeout(Duration::from_millis(100));
            served
        });
    let code = match served {
        Ok(()) => Ok(manual::EXIT_OK),
        Err(Stopped { failure, code }) => {
            log.note(&Note::error("portal.failed", &failure));
            if flags.log_file.is_some() {
                super::failed(&failure);
            }
            Ok(code)
        }
    };
    log.flush();
    code
}

async fn until_stopped(
    flags: &Flags,
    entry: Entry,
    portal: Arc<Portal>,
    supervisor: Option<&Supervisor>,
    log: &Log,
) -> Result<(), Stopped> {
    // The signals first: one that comes during the start stops the server too.
    let mut signals = Signals::new()?;
    log.open_again_at_hangup()?;
    let (starts_before, held) = supervisor.map(Supervisor::start).transpose()?.unwrap_or_default();
    let begin = async {
        match held {
            Some((listener, old)) => Ok(Begun { listener: from_std(listener)?, old, hung: None }),
            None => start::begin(flags, log).await,
        }
    };
    let Begun { mut listener, mut old, hung } = tokio::select! {
        begun = begin => begun?,
        () = signals.next() => return Ok(()),
    };
    let supervised_by = supervisor.map(|_| std::os::unix::process::parent_id());
    portal.started(Started { hung_ended: hung, supervisor: supervised_by, starts_before });
    let at = listener.local_addr().unwrap_or(flags.listen);
    let targets: Vec<String> = portal.status().targets.into_iter().map(|target| target.name).collect();
    log.note(
        &Note::info("portal.up")
            .with("listen", at.to_string())
            .with("path", flags.path.as_str())
            .with("targets", targets)
            .with("limit", flags.max_connections)
            .with("pid", std::process::id())
            .with("version", env!("CARGO_PKG_VERSION")),
    );
    let mut _board = None;
    // Whether a new server has the listener, and whether a signal came after.
    let (replaced, signalled) = loop {
        let second = socket2::SockRef::from(&listener).try_clone().map_err(no_listener)?;
        let mut stands_by = !old.is_empty();
        let handing = Handing::new(second.into(), entry, old);
        let accepts = tokio::spawn(portal.clone().serve(listener));
        // The port decides alone whether this server starts: with no status
        // socket it is still the way into the machine. The accepts run before
        // the socket is made, as a file system can hang.
        _board = flags.status_socket.as_deref().and_then(|path| {
            let served = super::board::serve(path, portal.clone(), handing.clone());
            served.inspect_err(|e| log.note(&Note::warn("portal.no_status").failed(e))).ok()
        });
        // This server accepts and has the path of the status socket. The
        // supervisor hears it before the old server: one of them has the listener
        // at each moment.
        if let Some(supervisor) = supervisor {
            supervisor.holds(&handing);
        }
        if let Err(e) = handing.serves() {
            log.note(&Note::warn("portal.not_replaced").with("text", e.to_string()));
        }
        let trial = loop {
            tokio::select! {
                () = signals.next() => break None,
                trial = handing.gone() => break Some(trial),
                () = tokio::time::sleep(replace::STANDBY), if stands_by => {
                    handing.release();
                    supervisor.into_iter().for_each(Supervisor::released);
                    stands_by = false;
                }
            }
        };
        supervisor.into_iter().for_each(Supervisor::left);
        // The end of the task and of the second descriptor closes the listener:
        // the port is free from here, or a new server has it.
        handing.close();
        accepts.abort();
        let _ = accepts.await;
        let Some(trial) = trial else { break (false, false) };
        log.note(&Note::info("portal.handed_over").with("open", portal.status().open));
        let again = tokio::select! {
            died = trial.died() => died,
            () = signals.next() => break (true, true),
        };
        let Some((again, before)) = again else { break (true, false) };
        log.note(&Note::warn("portal.serves_again").with("text", "the new server died"));
        listener = from_std(again)?;
        old = before;
    };
    let open = portal.status().open;
    log.note(
        &Note::info("portal.stopping")
            .with("open", open)
            .with("drain_seconds", flags.drain.as_secs())
            .with("replaced", replaced),
    );
    // The first signal after a hand-over is the stop of a server that ends
    // already, as a supervisor sends it to each server that it started: the
    // open connections keep their time.
    let hurried = async {
        if replaced {
            if !signalled {
                signals.next().await;
            }
            let open = portal.status().open;
            log.note(&Note::info("portal.drains").with("open", open));
        }
        signals.next().await;
    };
    let ended = async { if replaced { portal.hand_over().await } else { portal.stop().await } };
    let each = tokio::select! {
        each = ended => each,
        () = hurried => false,
    };
    log.note(&Note::info("portal.down").with("each_connection_ended", each));
    Ok(())
}

fn no_listener(e: std::io::Error) -> Failure {
    Failure::caused(Stage::Host, Class::Internal, "a second descriptor of the listener", e)
}

/// The listener that another process gave.
pub fn from_std(listener: std::net::TcpListener) -> Result<TcpListener, Failure> {
    listener.set_nonblocking(true).and_then(|()| TcpListener::from_std(listener)).map_err(no_listener)
}

/// SIGTERM and SIGINT, one after the other.
struct Signals {
    #[cfg(unix)]
    term: tokio::signal::unix::Signal,
    #[cfg(unix)]
    int: tokio::signal::unix::Signal,
}

impl Signals {
    #[cfg(unix)]
    fn new() -> Result<Signals, Failure> {
        use tokio::signal::unix::{SignalKind, signal};
        let failed = |e| Failure::caused(Stage::Host, Class::Internal, "taking the signals to stop", e);
        Ok(Signals {
            term: signal(SignalKind::terminate()).map_err(failed)?,
            int: signal(SignalKind::interrupt()).map_err(failed)?,
        })
    }

    #[cfg(not(unix))]
    fn new() -> Result<Signals, Failure> {
        Ok(Signals {})
    }

    /// Until the next signal.
    async fn next(&mut self) {
        #[cfg(unix)]
        tokio::select! {
            _ = self.term.recv() => {}
            _ = self.int.recv() => {}
        }
        #[cfg(not(unix))]
        let _ = tokio::signal::ctrl_c().await;
    }
}
