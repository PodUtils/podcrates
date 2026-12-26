//! `podportal serve`: the listener, the log, the status socket and the
//! signals around a [`Portal`].

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_portal::{Note, Portal};
use tokio::net::TcpListener;
use tokio::time::Instant;

use super::args::{Flags, Given};
use super::log::Log;
use super::manual;
use super::replace::{self, Entry, Handing, Old};

/// The most threads that carry connections: the copy of 32 connections needs
/// no more, and a host shows each of its processors to a container.
const THREADS: usize = 4;

/// Serve until a signal to stop, and give the exit code. A failure after the
/// log is open is a line of it: with the log on the error output, that line
/// is the only one, so that each line there is of the log.
pub fn serve(flags: &Flags, given: Given) -> Result<i32, Failure> {
    let settings = flags.settings(given)?;
    let memory = super::memory::note(&settings);
    let entry = settings.entry_digest();
    let log = Arc::new(Log::open(flags.log, flags.log_file.as_deref())?);
    let sink = log.clone();
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(THREADS);
    let served = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(threads)
        .enable_all()
        .build()
        .map_err(|e| Failure::caused(Stage::Host, Class::Internal, "starting the threads of the server", e))
        .and_then(|runtime| {
            if let Some(note) = &memory {
                log.note(note);
            }
            let portal = Portal::new(settings, Arc::new(move |note: &Note| sink.note(note)))?;
            let served = runtime.block_on(until_stopped(flags, entry, portal, &log));
            // A read of an owner file that hangs does not hold the exit.
            runtime.shutdown_timeout(Duration::from_millis(100));
            served
        });
    let code = match served {
        Ok(()) => Ok(manual::EXIT_OK),
        Err(e) => {
            log.note(&Note::error("portal.failed", &e));
            if flags.log_file.is_some() { Err(e) } else { Ok(manual::code(e.class)) }
        }
    };
    log.flush();
    code
}

async fn until_stopped(flags: &Flags, entry: Entry, portal: Arc<Portal>, log: &Log) -> Result<(), Failure> {
    // The signals first: one that comes during the start stops the server too.
    let mut signals = Signals::new()?;
    log.open_again_at_hangup()?;
    let start = async {
        match replaced(flags, log).await {
            Some((listener, old)) => {
                Ok::<_, Failure>((TcpListener::from_std(listener).map_err(no_listener)?, Some(old)))
            }
            None => Ok((bind(flags.listen, flags.wait_port, log).await?, None)),
        }
    };
    let (listener, old) = tokio::select! {
        started = start => started?,
        () = signals.next() => return Ok(()),
    };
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
    let (mut listener, mut old) = (listener, old);
    let mut _board = None;
    // Whether a new server has the listener, and whether a signal came after.
    let (replaced, signalled) = loop {
        let second = socket2::SockRef::from(&listener).try_clone().map_err(no_listener)?;
        let handing = Handing::new(second.into(), entry);
        let accepts = tokio::spawn(portal.clone().serve(listener));
        // The port decides alone whether this server starts: with no status
        // socket it is still the way into the machine. The accepts run before
        // the socket is made, as a file system can hang.
        _board = flags.status_socket.as_deref().and_then(|path| {
            let served = super::board::serve(path, portal.clone(), handing.clone());
            served.inspect_err(|e| log.note(&Note::warn("portal.no_status").failed(e))).ok()
        });
        // This server accepts and has the path of the status socket.
        if let Some(Err(e)) = old.as_mut().map(|old| old.serves(&entry)) {
            log.note(&Note::warn("portal.not_replaced").with("text", e.to_string()));
        }
        let trial = loop {
            tokio::select! {
                () = signals.next() => break None,
                trial = handing.gone() => break Some(trial),
                () = tokio::time::sleep(replace::STANDBY), if old.is_some() => old.take().into_iter().for_each(Old::release),
            }
        };
        // The end of this server is not its death: the one before it ends too.
        old.take().into_iter().for_each(Old::release);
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
        let Some(again) = again else { break (true, false) };
        log.note(&Note::warn("portal.serves_again").with("text", "the new server died"));
        listener = TcpListener::from_std(again).map_err(no_listener)?;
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

/// The listener of the server that runs, with `--replace`. A failure is a
/// line of the log, and the start goes on: the port decides.
async fn replaced(flags: &Flags, log: &Log) -> Option<(std::net::TcpListener, Old)> {
    let path = flags.status_socket.clone().filter(|_| flags.replace)?;
    let at = flags.listen;
    let taken = tokio::task::spawn_blocking(move || replace::take(&path, at)).await.ok()?;
    taken.unwrap_or_else(|e| {
        log.note(&Note::warn("portal.not_replaced").failed(&e));
        None
    })
}

fn no_listener(e: std::io::Error) -> Failure {
    Failure::caused(Stage::Host, Class::Internal, "a second descriptor of the listener", e)
}

/// The time between two tries of a port that another program has.
const TRY_AGAIN: Duration = Duration::from_millis(20);

/// The listener at `at`, after at most `wait` for another program that has
/// the port. A port in use has words of its own and is worth a second try; a
/// port that this user cannot take is not.
async fn bind(at: SocketAddr, wait: Duration, log: &Log) -> Result<TcpListener, Failure> {
    use std::io::ErrorKind as K;
    let end = Instant::now() + wait;
    let mut told = false;
    let bound = loop {
        match TcpListener::bind(at).await {
            Err(e) if e.kind() == K::AddrInUse && Instant::now() < end => {
                if !told {
                    let seconds = wait.as_secs();
                    log.note(&Note::info("portal.waits").with("listen", at.to_string()).with("seconds", seconds));
                }
                told = true;
                tokio::time::sleep(TRY_AGAIN).await;
            }
            bound => break bound,
        }
    };
    bound.map_err(|e| {
        let (class, words) = match e.kind() {
            K::AddrInUse => (Class::TempFail, format!("port_in_use: another program listens on {at}")),
            K::PermissionDenied => (Class::Permission, format!("this user cannot listen on {at}")),
            K::AddrNotAvailable => (Class::Config, format!("this host has no address {}", at.ip())),
            _ => (Class::Unavailable, format!("listening on {at}")),
        };
        Failure::caused(Stage::Host, class, words, e)
    })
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
