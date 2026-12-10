//! The certificate of `podrelay serve` while the daemon runs: read again at
//! SIGHUP, and, for the files of `--cert` and `--key`, when either changed,
//! as podssh's role did. The handshakes after a read take the new pair. A
//! pair that does not load, or that the cover refuses, keeps the pair of
//! before, and one line says why. An open connection keeps its own pair.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use pod_acme::about;
use pod_acme::certs::Leaf;
use pod_core::{Event, Events};
use pod_tls::server::Served;
use rustls::sign::CertifiedKey;

/// How often the files of `--cert` and `--key` are examined: a host with no
/// SIGHUP (Windows) sees a new pair by this alone.
pub const WATCH: Duration = Duration::from_secs(60);

/// The most bytes of `--cert` or `--key`: a chain of a few certificates and
/// its key, in PEM, fit many times over.
const PEM_MOST: u64 = 1 << 20;

/// The kind of each line of a read.
pub const EVENT: &str = "relay.cert";

/// The modification time and the length of each file.
type Stamp = [(Option<SystemTime>, u64); 2];

/// The files of `--cert` and `--key`, and what they held at their last read.
pub struct Files {
    cert: PathBuf,
    key: PathBuf,
    seen: Option<Stamp>,
}

impl Files {
    pub fn new(cert: PathBuf, key: PathBuf) -> Files {
        Files { cert, key, seen: None }
    }

    fn stamp(&self) -> Stamp {
        let of = |p: &PathBuf| std::fs::metadata(p).map(|m| (m.modified().ok(), m.len())).unwrap_or((None, 0));
        [of(&self.cert), of(&self.key)]
    }

    /// Read the pair. The stamp is kept also when the read fails, so that
    /// the watch says a failure once.
    pub fn load(&mut self) -> Result<(Arc<CertifiedKey>, Leaf), String> {
        self.seen = Some(self.stamp());
        let words =
            |e: std::io::Error| format!("{}: {}", self.cert.display(), pod_core::text::file_words(&self.cert, &e));
        let cert = pod_core::files::read_public(&self.cert, PEM_MOST).map_err(words)?;
        let key = pod_core::files::read_secret(&self.key, PEM_MOST)?;
        pod_acme::certs::load(&cert, &key).map_err(|why| format!("{}: {why}", self.shown()))
    }

    fn changed(&self) -> bool {
        self.seen != Some(self.stamp())
    }

    fn shown(&self) -> String {
        format!("{} and {}", self.cert.display(), self.key.display())
    }
}

/// Where the pair comes from.
pub enum Source {
    Files(Files),
    /// The store of `--acme`, which its renewals write.
    Acme(pod_acme::Acme),
}

/// The pair that the daemon serves, and what a new pair must pass.
pub struct Kept {
    pub source: Source,
    pub served: Arc<Served>,
    /// Each `--name`.
    pub names: Vec<String>,
    /// Whether `--cover` is given: the leaf must hold each name.
    pub cover: bool,
}

impl Kept {
    /// Read the pair again for `why`. `Ok` gives the line of the new pair,
    /// served from now on; `Err` gives the line of the failure, and the pair
    /// of before stays.
    pub fn reload(&mut self, why: &str) -> Result<String, String> {
        let (given, shown, read) = match &mut self.source {
            Source::Files(files) => (format!("--cert {}", files.cert.display()), files.shown(), files.load()),
            Source::Acme(client) => {
                let held = client.held(pod_acme::order::now_secs()).and_then(|held| {
                    held.ok_or_else(|| "the store of --acme holds no certificate of the names that is valid now".into())
                });
                ("--acme".to_string(), "the certificate of --acme".to_string(), held)
            }
        };
        let checked = read.and_then(|(pair, leaf)| {
            super::cover::hygiene(&given, Some(&leaf), &self.names, self.cover).map_err(|e| e.to_string())?;
            Ok((pair, leaf))
        });
        match checked {
            Ok((pair, leaf)) => {
                self.served.set(pair);
                Ok(format!("{why}: read {shown} again: the certificate {}, for the next handshakes", about(&leaf)))
            }
            Err(e) => {
                let stays = match self.leaf() {
                    Some(leaf) => format!("the certificate {} stays", about(&leaf)),
                    None => "no certificate is served yet".to_string(),
                };
                Err(format!("{why}: {e}; {stays}"))
            }
        }
    }

    /// The files read again when either changed since its last read; none
    /// with ACME, whose renewals set the pair themselves.
    pub fn reload_if_changed(&mut self) -> Option<Result<String, String>> {
        match &self.source {
            Source::Files(files) if files.changed() => Some(self.reload("a file changed")),
            _ => None,
        }
    }

    fn leaf(&self) -> Option<Leaf> {
        let pair = self.served.current()?;
        pod_acme::certs::leaf(pair.cert.first()?.as_ref()).ok()
    }
}

/// Keep the pair: read it again at each SIGHUP, and at each `every` when a
/// file changed. It runs until it is aborted.
pub async fn keep(mut kept: Kept, mut hangups: Hangups, every: Duration, events: Arc<dyn Events>) {
    let mut watch = tokio::time::interval_at(tokio::time::Instant::now() + every, every);
    watch.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        let read = tokio::select! {
            () = hangups.next() => Some(kept.reload("SIGHUP")),
            _ = watch.tick() => kept.reload_if_changed(),
        };
        match read {
            Some(Ok(line)) => events.event(Event::info(EVENT, line)),
            Some(Err(line)) => events.event(Event::warn(EVENT, line)),
            None => {}
        }
    }
}

/// SIGHUP, taken at the start of the daemon: from then on no SIGHUP ends
/// it. Windows has none: the watch of the files does the work.
#[cfg(unix)]
pub struct Hangups(Option<tokio::signal::unix::Signal>);

#[cfg(unix)]
impl Hangups {
    /// Taken from now on. Made in the runtime.
    pub fn take() -> Hangups {
        Hangups(tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()).ok())
    }

    pub async fn next(&mut self) {
        let ended = match self.0.as_mut() {
            Some(signal) => signal.recv().await.is_none(),
            None => return std::future::pending().await,
        };
        if ended {
            self.0 = None;
        }
    }
}

#[cfg(not(unix))]
pub struct Hangups;

#[cfg(not(unix))]
impl Hangups {
    pub fn take() -> Hangups {
        Hangups
    }

    pub async fn next(&mut self) {
        std::future::pending().await
    }
}

// A secret file is private by its mode on a unix host alone.
#[cfg(all(test, unix))]
#[path = "certs_tests.rs"]
mod tests;
