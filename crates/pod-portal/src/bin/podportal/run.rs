//! `podportal serve`: the listener, the log, the status socket and the
//! signals around a [`Portal`].

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_portal::{Note, Portal};
use tokio::net::TcpListener;

use super::args::{Flags, Given};
use super::log::Log;
use super::manual;

/// The most threads that carry connections: the copy of 32 connections needs
/// no more, and a host shows each of its processors to a container.
const THREADS: usize = 4;

/// Serve until a signal to stop, and give the exit code. A failure after the
/// log is open is a line of it: with the log on the error output, that line
/// is the only one, so that each line there is of the log.
pub fn serve(flags: &Flags, given: Given) -> Result<i32, Failure> {
    let settings = flags.settings(given)?;
    let memory = super::memory::note(&settings);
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
            let served = runtime.block_on(until_stopped(flags, portal, &log));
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

async fn until_stopped(flags: &Flags, portal: Arc<Portal>, log: &Log) -> Result<(), Failure> {
    // The signals first: one that comes during the start stops the server too.
    let mut signals = Signals::new()?;
    let listener = bind(flags.listen).await?;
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
    let accepts = tokio::spawn(portal.clone().serve(listener));
    // The port decides alone whether this server starts: with no status
    // socket it is still the way into the machine. The accepts run before
    // the socket is made, as a file system can hang.
    let _board = flags.status_socket.as_deref().and_then(|path| {
        let served = super::board::serve(path, portal.clone());
        served.inspect_err(|e| log.note(&Note::warn("portal.no_status").failed(e))).ok()
    });
    signals.next().await;
    // The end of the task closes the listener: the port is free from here.
    accepts.abort();
    let _ = accepts.await;
    let open = portal.status().open;
    log.note(&Note::info("portal.stopping").with("open", open).with("drain_seconds", flags.drain.as_secs()));
    let each = tokio::select! {
        each = portal.stop() => each,
        () = signals.next() => false,
    };
    log.note(&Note::info("portal.down").with("each_connection_ended", each));
    Ok(())
}

/// The listener at `at`. A port in use has words of its own and is worth a
/// second try; a port that this user cannot take is not.
async fn bind(at: SocketAddr) -> Result<TcpListener, Failure> {
    use std::io::ErrorKind as K;
    TcpListener::bind(at).await.map_err(|e| {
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
