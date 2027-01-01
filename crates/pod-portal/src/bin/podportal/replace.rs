//! The replacement of a server with no refused and no lost connection: the
//! old server gives its listening socket to the new one.
//!
//! The new server asks at the status socket of the old one (the method
//! [`METHOD`]) and names a Unix socket of its own. The old one sends the
//! descriptor of its listener there. Both then have one socket with one
//! backlog, so that no connection of the backlog is lost at the end of the
//! old one. The new server accepts, takes the path of the status socket, and
//! writes one byte. Only then does the old one stop its accepts.
//!
//! The old server then stands by for [`STANDBY`] with its descriptor of the
//! listener. The two servers keep the stream between them open: the kernel ends
//! it when the new server dies, and only then does the old one serve again. So
//! the two never serve at one time past the moment of the change. A new server
//! that lives says so at the end of that time, and also when it stops or is
//! replaced: the old one ends then. One that hangs ends the wait too, as it
//! can go on.
//!
//! Servers can replace each other in less than that time. Each one gives the
//! next one its end of the streams of the servers that still stand by. A stream
//! ends when each server after the old one is dead, so the last one that lives
//! serves again, and no second one. A server that serves tells each of them, and
//! each one starts its time again.
//!
//! The old server stands by only for a new one that lets the same requests in,
//! by the digest that the new one says ([`pod_portal::Settings::entry_digest`]):
//! the death of a new server brings no token, Origin or target back that it
//! ended. The digest goes over a stream between two programs of one user, to a
//! server that has the digest of its own token, and into no log.
//!
//! `SO_REUSEPORT` is not used. It makes two sockets with two backlogs, and
//! the kernel resets the backlog of the one that closes. It also lets each
//! program of the same user bind beside the server and take a part of its
//! connections, with their tokens. Without it, the port has one owner, and
//! only a program that can open the status socket (mode 0600) replaces it.

use std::io::{ErrorKind, Read as _, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::os::fd::{AsRawFd as _, OwnedFd, RawFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use pod_control::{Code, Extra, Fault, Outcome, Tier};
use pod_core::entropy::same_secret;
use pod_core::{Class, Failure, Stage, files};
use pod_hold::netns::{recv_fd, send_fd};
use pod_portal::OldServer;
use serde::{Deserialize, Serialize};
use tokio::io::AsyncReadExt as _;
use tokio::sync::Notify;

/// The method that gives the listener.
const METHOD: &str = "hand-over";

/// The longest wait for one step of the other server.
const STEP: Duration = Duration::from_secs(5);

/// The longest wait of the old server for the byte of the new one, which
/// makes its status socket first.
const READY: Duration = Duration::from_secs(30);

/// How long the old server can serve again.
pub const STANDBY: Duration = Duration::from_secs(5);

/// The longest time that a server stands by while new ones replace each other.
const STANDBY_MOST: Duration = Duration::from_secs(60);

/// The most servers that stand by for one. The oldest one ends for one more.
const CHAIN: usize = 4;

/// The byte of a new server that serves and holds the stream open. Its
/// [`Entry`] comes after it. A server of an older version writes another byte.
const HOLDS: u8 = 4;

/// The digest over the settings that decide who gets in.
pub type Entry = [u8; 32];

/// The byte of a new server that needs the old one no more.
const LIVES: u8 = 3;

/// The params of [`METHOD`].
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    /// The address that the new server listens on.
    listen: SocketAddr,
    /// The Unix socket that takes the descriptor.
    to: PathBuf,
    /// The new server takes the streams of the servers that stand by, too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    chain: bool,
}

/// The result of [`METHOD`].
#[derive(Serialize, Deserialize)]
struct Answer {
    /// False for a server that ends, or that gives its listener to another
    /// server now.
    handed: bool,
    /// The streams that come after the listener, the oldest one first.
    #[serde(default)]
    streams: usize,
}

/// The row of [`METHOD`] in the catalogue of the status socket.
pub fn method() -> Extra {
    Extra::new(METHOD, Tier::Operate, "Give the listening socket to a new server of the same address, and end.")
}

/// The listener of this server, for the server that replaces it.
pub struct Handing {
    entry: Entry,
    kept: Mutex<Kept>,
    gone: Notify,
}

/// A new server that serves in place of this one, and what is necessary to
/// serve again.
pub struct Trial {
    listener: TcpListener,
    /// None for a new server that does not hold the stream, or that lets other
    /// requests in.
    new: Option<UnixStream>,
    entry: Entry,
    /// The servers that stand by for this one, too.
    old: Old,
}

/// What a new server says on the stream that it holds.
#[derive(PartialEq, Eq)]
enum Said {
    /// It serves, or the one after it does, and lets in the same.
    Serves,
    /// It needs this server no more, or lets other requests in.
    Lives,
    /// The end of the stream with no word: its last holder is gone.
    Died,
}

async fn said(new: &mut tokio::net::UnixStream, entry: &Entry) -> Said {
    let mut theirs = Entry::default();
    match new.read_u8().await {
        Ok(HOLDS) if new.read_exact(&mut theirs).await.is_ok() && same_secret(&theirs, entry) => Said::Serves,
        Ok(_) => Said::Lives,
        Err(_) => Said::Died,
    }
}

impl Trial {
    /// Wait for [`STANDBY`] and a little more, from the last word that a new
    /// server serves. What this server needs to serve again when each new one
    /// died; none when one lives, or tells nothing.
    pub async fn died(self) -> Option<(TcpListener, Old)> {
        let new = self.new?;
        new.set_nonblocking(true).ok()?;
        let mut new = tokio::net::UnixStream::from_std(new).ok()?;
        let end = Instant::now() + STANDBY_MOST;
        loop {
            match tokio::time::timeout(STANDBY * 2, said(&mut new, &self.entry)).await {
                Ok(Said::Serves) if Instant::now() < end => {}
                Ok(Said::Died) => return Some((self.listener, self.old)),
                Ok(_) | Err(_) => return None,
            }
        }
    }
}

struct Kept {
    /// None while a new server has it on trial, too.
    listener: Option<TcpListener>,
    trial: Option<Trial>,
    /// The servers that stand by for this one.
    old: Old,
    closed: bool,
}

impl Handing {
    /// Keep `listener`, a second descriptor of the socket of this server, and
    /// the servers `old` that stand by for it.
    pub fn new(listener: TcpListener, entry: Entry, old: Old) -> Arc<Handing> {
        let kept = Mutex::new(Kept { listener: Some(listener), trial: None, old, closed: false });
        Arc::new(Handing { entry, kept, gone: Notify::new() })
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Until a new server serves in place of this one.
    pub async fn gone(&self) -> Trial {
        loop {
            self.gone.notified().await;
            if let Some(trial) = self.kept().trial.take() {
                return trial;
            }
        }
    }

    /// This server serves: the old one stops its accepts, and stands by when it
    /// lets in the same.
    pub fn serves(&self) -> std::io::Result<()> {
        self.kept().old.serves(&self.entry)
    }

    /// Give `to` the descriptor of the listener and then those of the servers
    /// that stand by. None, while a new server has the listener on trial.
    pub fn with_each(&self, to: impl FnOnce(&[RawFd])) {
        let kept = self.kept();
        if let Some(listener) = &kept.listener {
            to(&kept.old.after(listener));
        }
    }

    /// Each server that stands by can end.
    pub fn release(&self) {
        std::mem::take(&mut self.kept().old).release();
    }

    /// Give the listener to nobody from here: the port is free once each
    /// descriptor is closed. The end of this server is not its death: the
    /// servers before it end too.
    pub fn close(&self) {
        let closed = Kept { listener: None, trial: None, old: Old::default(), closed: true };
        std::mem::replace(&mut *self.kept(), closed).old.release();
    }

    /// Answer [`METHOD`].
    pub fn answer(self: &Arc<Handing>, params: &serde_json::Value) -> Outcome {
        let ask =
            Ask::deserialize(params).map_err(|_| Fault::new(Code::BadParams, "the params do not fit the method"))?;
        let failed = |what: &str, e: String| Fault::new(Code::Failed, format!("{what}: {e}"));
        let (listener, before) = {
            let mut kept = self.kept();
            let Some(listener) = kept.listener.take() else { return answer(false, 0) };
            (listener, if ask.chain { kept.old.copies() } else { Old::default() })
        };
        let sent = listener
            .local_addr()
            .map_err(|e| failed("the address of the listener", e.to_string()))
            .and_then(|at| match at == ask.listen {
                true => Ok(()),
                false => Err(Fault::new(Code::Refused, format!("this server listens on {at}"))),
            })
            .and_then(|()| {
                own_user(files::connect_unix(&ask.to, Some(STEP))).map_err(|e| failed("the new server", e.to_string()))
            })
            .and_then(|to| {
                let sent = before.after(&listener).iter().try_for_each(|fd| send_fd(to.as_raw_fd(), *fd));
                sent.map(|()| to).map_err(|e| failed("the pass of the listener", e.chain()))
            });
        let to = match sent {
            Ok(to) => to,
            Err(fault) => {
                self.keep(listener);
                return Err(fault);
            }
        };
        let handing = self.clone();
        // The status goes on while the new server starts.
        std::thread::spawn(move || match serves(to, &handing.entry) {
            Some(reply) => {
                let mut kept = handing.kept();
                // This server stopped while the new one started. Its connections can go on
                // for a long time, and the port is not its own any more.
                if kept.closed {
                    return;
                }
                let mut old = std::mem::take(&mut kept.old);
                let new = match reply {
                    Ready::Gone(stream) => Some(stream),
                    Ready::Serving(new) => {
                        if new.is_none() || !ask.chain {
                            std::mem::take(&mut old).release();
                        }
                        new
                    }
                };
                kept.trial = Some(Trial { listener, new, entry: handing.entry, old });
                handing.gone.notify_one();
            }
            None => handing.keep(listener),
        });
        answer(true, before.0.len())
    }

    /// Have `listener` again after a new server did not take it.
    fn keep(&self, listener: TcpListener) {
        let mut kept = self.kept();
        if !kept.closed {
            kept.listener = Some(listener);
        }
    }
}

fn answer(handed: bool, streams: usize) -> Outcome {
    serde_json::to_value(Answer { handed, streams }).map_err(|e| Fault::new(Code::Internal, e.to_string()))
}

enum Ready {
    Gone(UnixStream),
    Serving(Option<UnixStream>),
}

/// The word of the new server at the end of `to` that it serves, with the
/// stream when it holds it and lets in what `entry` lets in.
fn serves(mut to: UnixStream, entry: &Entry) -> Option<Ready> {
    let mut word = [0];
    to.set_read_timeout(Some(READY)).ok()?;
    match to.read_exact(&mut word) {
        Ok(_) => {}
        // The new server may already have renamed its status socket.
        // Its death must restore both the listener and the public path.
        Err(e) if matches!(e.kind(), ErrorKind::UnexpectedEof | ErrorKind::ConnectionReset) => {
            return Some(Ready::Gone(to));
        }
        Err(_) => return None,
    }
    let mut theirs = Entry::default();
    let same = word == [HOLDS] && to.read_exact(&mut theirs).is_ok() && same_secret(&theirs, entry);
    Some(Ready::Serving(same.then_some(to)))
}

/// `stream`, whose peer must be a program of this user.
fn own_user(stream: std::io::Result<UnixStream>) -> std::io::Result<UnixStream> {
    let stream = stream?;
    if files::peer_ids(&stream)?.uid != files::euid() {
        return Err(std::io::Error::new(ErrorKind::PermissionDenied, "the peer is another user"));
    }
    Ok(stream)
}

/// The servers before this one, the oldest one first. The last one gave its
/// listener, and accepts too until it hears [`Old::serves`]; the others stand by.
/// One of them serves again when this value ends with no [`Old::release`], as at
/// the death of this process, and no other process holds its stream.
#[derive(Default)]
pub struct Old(Vec<UnixStream>);

impl Old {
    /// Whether no server is there.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The descriptor of `listener`, then the one of each stream.
    fn after(&self, listener: &TcpListener) -> Vec<RawFd> {
        std::iter::once(listener.as_raw_fd()).chain(self.0.iter().map(|old| old.as_raw_fd())).collect()
    }

    /// A second descriptor of each stream. A stream that has none would end too
    /// early: then there are none at all.
    fn copies(&self) -> Old {
        Old(self.0.iter().map(UnixStream::try_clone).collect::<Result<_, _>>().unwrap_or_default())
    }

    /// Say to each server that this one serves and lets in what `entry` tells.
    /// The last one hears it last: until then it accepts. A server that stood by
    /// can be gone.
    fn serves(&mut self, entry: &Entry) -> std::io::Result<()> {
        let mut words = vec![HOLDS];
        words.extend_from_slice(entry);
        self.0.iter_mut().map(|old| old.write_all(&words)).last().unwrap_or(Ok(()))
    }

    /// Each server can end.
    fn release(self) {
        for mut old in self.0 {
            // It can be gone already.
            let _ = old.write_all(&[LIVES]);
        }
    }
}

/// The streams that another process gave, in their order.
impl FromIterator<OwnedFd> for Old {
    fn from_iter<I: IntoIterator<Item = OwnedFd>>(fds: I) -> Old {
        Old(fds.into_iter().map(UnixStream::from).collect())
    }
}

/// A path that goes at the end.
struct Leaf(PathBuf);

impl Drop for Leaf {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// What [`take`] found at a status socket.
pub enum Taken {
    /// No server, or one that ends already.
    Nobody,
    From(TcpListener, Old),
    /// The server gave no answer in the time of `--kill-hung`.
    Hangs(Box<OldServer>),
}

/// The listener at `at` of the server that answers at `status`. With `hangs`, a
/// server that does not answer in that time hangs.
pub fn take(status: &Path, at: SocketAddr, hangs: Option<Duration>) -> Result<Taken, Failure> {
    let failed =
        |what: &'static str| move |e: std::io::Error| Failure::caused(Stage::Host, Class::Unavailable, what, e);
    let limit = hangs.unwrap_or(STEP * 2);
    // Before the wait: what is there now is of the server that hangs.
    let there = hangs.map(|_| OldServer::at(status, at));
    let end = Instant::now() + limit;
    let stream = match files::connect_unix(status, Some(limit)) {
        Ok(stream) => stream,
        Err(e) => match there {
            // Its line of connects is full.
            Some(there) if e.kind() == ErrorKind::TimedOut => return Ok(Taken::Hangs(Box::new(there))),
            _ => return Ok(Taken::Nobody),
        },
    };
    let there = there.and_then(|there| Some(there.named(files::peer_ids(&stream).ok()?.pid)));
    let read_timeout = end.saturating_duration_since(Instant::now()).max(Duration::from_millis(1));
    let settings = pod_control::ClientSettings { read_timeout, ..pod_control::ClientSettings::default() };
    let mut client = pod_control::Client::new(stream, settings).map_err(failed("the old server"))?;
    let leaf = Leaf(status.with_file_name(format!(".{}.p", std::process::id())));
    // A process with this id was killed in this function.
    let _ = std::fs::remove_file(&leaf.0);
    let here = files::bind_staged(&leaf.0, 0o600).map_err(failed("making the socket for the listener"))?;
    // The old server connects before it answers: no wait comes after it.
    here.set_nonblocking(true).map_err(failed("the socket for the listener"))?;
    let mut asked = |chain| {
        let ask = serde_json::to_value(Ask { listen: at, to: leaf.0.clone(), chain })
            .map_err(|e| Failure::caused(Stage::Host, Class::Config, "the path of the status socket", e))?;
        Ok::<_, Failure>(client.call(METHOD, ask))
    };
    let answer = match asked(true)? {
        // A server that knows of no other stream.
        Err(pod_control::Error::Remote(fault)) if fault.code == Code::BadParams => asked(false)?,
        answer => answer,
    };
    if let (Err(pod_control::Error::Timeout), Some(there)) = (&answer, there) {
        return Ok(Taken::Hangs(Box::new(there)));
    }
    let answer =
        answer.map_err(|e| Failure::caused(Stage::Host, Class::Unavailable, "the old server kept its listener", e))?;
    let Ok(Answer { handed: true, streams }) = Answer::deserialize(answer) else { return Ok(Taken::Nobody) };
    let old = own_user(here.accept().map(|(old, _)| old)).map_err(failed("the old server"))?;
    old.set_nonblocking(false).and_then(|()| old.set_read_timeout(Some(STEP))).map_err(failed("the old server"))?;
    let listener = TcpListener::from(recv_fd(old.as_raw_fd())?);
    let mut before = Vec::new();
    for _ in 0..streams.min(CHAIN) {
        before.push(UnixStream::from(recv_fd(old.as_raw_fd())?));
    }
    before.push(old);
    let more = before.len().saturating_sub(CHAIN);
    Old(before.drain(..more).collect()).release();
    let there = listener.local_addr().map_err(failed("the listener of the old server"))?;
    if there != at {
        return Err(Failure::new(Stage::Host, Class::Protocol, format!("the old server gave a socket at {there}")));
    }
    listener.set_nonblocking(true).map_err(failed("the listener of the old server"))?;
    Ok(Taken::From(listener, Old(before)))
}

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;
