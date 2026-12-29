//! The listener of `podportal serve`: from the server that it replaces, or from
//! a bind, and the end of an old server that hangs.

use std::net::SocketAddr;
use std::time::Duration;

use pod_core::{Class, Failure, Stage};
use pod_portal::Note;
use tokio::net::TcpListener;
use tokio::time::Instant;

use super::args::Flags;
use super::log::Log;
use super::manual;
use super::replace::{self, Old, Taken};

/// The time between two tries of a port that another program has.
const TRY_AGAIN: Duration = Duration::from_millis(20);

/// How long a server that hung has to end, and how long the port can then be
/// one of its supervisor or of the server before it.
#[cfg(target_os = "linux")]
const ENDS: Duration = Duration::from_secs(5);

/// A start that failed, with its exit code.
pub struct Stopped {
    pub failure: Failure,
    pub code: i32,
}

impl From<Failure> for Stopped {
    fn from(failure: Failure) -> Stopped {
        Stopped { code: manual::code(failure.class), failure }
    }
}

/// What a server starts with.
pub struct Begun {
    pub listener: TcpListener,
    pub old: Old,
    /// The old server that hung and that this one ended.
    pub hung: Option<u32>,
}

/// The listener at `--listen`.
pub async fn begin(flags: &Flags, log: &Log) -> Result<Begun, Stopped> {
    // The end of the tries after the end of a server that hung.
    #[cfg_attr(not(target_os = "linux"), allow(unused_mut))]
    let mut hung: Option<(u32, Instant)> = None;
    loop {
        let pid = hung.map(|(pid, _)| pid);
        match asked(flags, log, hung.is_none()).await {
            Some(Taken::From(listener, old)) => {
                return Ok(Begun { listener: super::run::from_std(listener)?, old, hung: pid });
            }
            // Two new servers can start at one time: the other one was first.
            #[cfg(target_os = "linux")]
            Some(Taken::Hangs(there)) if there.replaced() => continue,
            #[cfg(target_os = "linux")]
            Some(Taken::Hangs(there)) => hung = ended(there, flags, log).await?.or(hung),
            Some(Taken::Nobody) | None => {}
        }
        // After a server that hung, its supervisor or the server before it can
        // have the port: they answer at the status socket.
        let tried = match hung {
            Some((_, until)) if Instant::now() < until => TcpListener::bind(flags.listen).await.ok(),
            _ => Some(bind(flags.listen, flags.wait_port, log).await?),
        };
        if let Some(listener) = tried {
            return Ok(Begun { listener, old: Old::default(), hung: hung.map(|(pid, _)| pid) });
        }
        tokio::time::sleep(TRY_AGAIN).await;
    }
}

/// What the server that runs gives, with `--replace`. A failure is a line of the
/// log with `told`, and the start goes on: the port decides.
async fn asked(flags: &Flags, log: &Log, told: bool) -> Option<Taken> {
    let path = flags.status_socket.clone().filter(|_| flags.replace)?;
    let (at, hangs) = (flags.listen, flags.kill_hung);
    let taken = tokio::task::spawn_blocking(move || replace::take(&path, at, hangs)).await.ok()?;
    taken
        .inspect_err(|e| {
            if told {
                log.note(&Note::warn("portal.not_replaced").failed(e))
            }
        })
        .ok()
}

/// End the old server `there`, which hangs: its process id, and the end of the
/// tries of its port. None when nobody listens at the address.
#[cfg(target_os = "linux")]
async fn ended(there: Box<pod_portal::OldServer>, flags: &Flags, log: &Log) -> Result<Option<(u32, Instant)>, Stopped> {
    let ended = tokio::task::spawn_blocking(move || there.end(ENDS)).await;
    match ended.unwrap_or_else(|e| Err(e.to_string())) {
        Ok(ended) => Ok(ended.map(|old| {
            let seconds = flags.kill_hung.unwrap_or_default().as_secs();
            log.note(&Note::warn("portal.hung_ended").with("pid", old.pid).with("seconds", seconds));
            (old.pid, Instant::now() + ENDS)
        })),
        Err(why) => {
            let text = format!("old_hangs: the old server does not answer, and it was not ended: {why}");
            Err(Stopped { failure: Failure::new(Stage::Host, Class::TempFail, text), code: manual::EXIT_HUNG })
        }
    }
}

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
