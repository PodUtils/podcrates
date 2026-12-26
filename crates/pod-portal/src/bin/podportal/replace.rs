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

use std::io::{Read as _, Write as _};
use std::net::{SocketAddr, TcpListener};
use std::os::fd::AsRawFd as _;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use pod_control::{Code, Extra, Fault, Outcome, Tier};
use pod_core::entropy::same_secret;
use pod_core::{Class, Failure, Stage, files};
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
}

/// The result of [`METHOD`].
#[derive(Serialize, Deserialize)]
struct Answer {
    /// False for a server that ends, or that gives its listener to another
    /// server now.
    handed: bool,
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
}

impl Trial {
    /// Wait for [`STANDBY`] and a little more. The listener when the new server
    /// died; none when it lives, or tells nothing.
    pub async fn died(self) -> Option<TcpListener> {
        let new = self.new?;
        new.set_nonblocking(true).ok()?;
        let mut new = tokio::net::UnixStream::from_std(new).ok()?;
        match tokio::time::timeout(STANDBY * 2, new.read_u8()).await {
            Ok(Ok(_)) | Err(_) => None,
            // The end of the stream with no byte: its last holder is gone.
            Ok(Err(_)) => Some(self.listener),
        }
    }
}

struct Kept {
    /// None while a new server has it on trial, too.
    listener: Option<TcpListener>,
    trial: Option<Trial>,
    closed: bool,
}

impl Handing {
    /// Keep `listener`, a second descriptor of the socket of this server.
    pub fn new(listener: TcpListener, entry: Entry) -> Arc<Handing> {
        let kept = Mutex::new(Kept { listener: Some(listener), trial: None, closed: false });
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

    /// Give the listener to nobody from here: the port is free once each
    /// descriptor is closed.
    pub fn close(&self) {
        *self.kept() = Kept { listener: None, trial: None, closed: true };
    }

    /// Answer [`METHOD`].
    pub fn answer(self: &Arc<Handing>, params: &serde_json::Value) -> Outcome {
        let ask =
            Ask::deserialize(params).map_err(|_| Fault::new(Code::BadParams, "the params do not fit the method"))?;
        let failed = |what: &str, e: String| Fault::new(Code::Failed, format!("{what}: {e}"));
        let Some(listener) = self.kept().listener.take() else { return answer(false) };
        let sent = listener
            .local_addr()
            .map_err(|e| failed("the address of the listener", e.to_string()))
            .and_then(|at| match at == ask.listen {
                true => Ok(()),
                false => Err(Fault::new(Code::Refused, format!("this server listens on {at}"))),
            })
            .and_then(|()| own_user(UnixStream::connect(&ask.to)).map_err(|e| failed("the new server", e.to_string())))
            .and_then(|to| {
                let sent = pod_hold::netns::send_fd(to.as_raw_fd(), listener.as_raw_fd());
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
            Some(new) => {
                handing.kept().trial = Some(Trial { listener, new });
                handing.gone.notify_one();
            }
            None => handing.keep(listener),
        });
        answer(true)
    }

    /// Have `listener` again after a new server did not take it.
    fn keep(&self, listener: TcpListener) {
        let mut kept = self.kept();
        if !kept.closed {
            kept.listener = Some(listener);
        }
    }
}

fn answer(handed: bool) -> Outcome {
    serde_json::to_value(Answer { handed }).map_err(|e| Fault::new(Code::Internal, e.to_string()))
}

/// The word of the new server at the end of `to` that it serves, with the
/// stream when it holds it and lets in what `entry` lets in.
fn serves(mut to: UnixStream, entry: &Entry) -> Option<Option<UnixStream>> {
    let mut word = [0];
    to.set_read_timeout(Some(READY)).ok()?;
    to.read_exact(&mut word).ok()?;
    let mut theirs = Entry::default();
    let same = word == [HOLDS] && to.read_exact(&mut theirs).is_ok() && same_secret(&theirs, entry);
    Some(same.then_some(to))
}

/// `stream`, whose peer must be a program of this user.
fn own_user(stream: std::io::Result<UnixStream>) -> std::io::Result<UnixStream> {
    let stream = stream?;
    if files::peer_ids(&stream)?.uid != files::euid() {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the peer is another user"));
    }
    Ok(stream)
}

/// The old server, which accepts too until it hears [`Old::serves`]. It serves
/// again when this value ends with no [`Old::release`], as at the death of this
/// process.
pub struct Old(UnixStream);

impl Old {
    /// This server serves and lets in what `entry` tells: the old one stops its
    /// accepts, and stands by when it lets in the same.
    pub fn serves(&mut self, entry: &Entry) -> std::io::Result<()> {
        let mut words = vec![HOLDS];
        words.extend_from_slice(entry);
        self.0.write_all(&words)
    }

    /// The old server can end.
    pub fn release(mut self) {
        // It can be gone already.
        let _ = self.0.write_all(&[LIVES]);
    }
}

/// A path that goes at the end.
struct Leaf(PathBuf);

impl Drop for Leaf {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// The listener at `at` of the server that answers at `status`; none when no
/// server answers there, or when it ends already.
pub fn take(status: &Path, at: SocketAddr) -> Result<Option<(TcpListener, Old)>, Failure> {
    let failed =
        |what: &'static str| move |e: std::io::Error| Failure::caused(Stage::Host, Class::Unavailable, what, e);
    let settings = pod_control::ClientSettings { read_timeout: STEP * 2, ..pod_control::ClientSettings::default() };
    let Ok(mut client) = pod_control::Client::connect_unix(status, settings) else { return Ok(None) };
    // Short, as a Unix socket has a short path.
    let leaf = Leaf(status.with_file_name(format!(".{}.p", std::process::id())));
    // A process with this id was killed in this function.
    let _ = std::fs::remove_file(&leaf.0);
    let here = files::bind_staged(&leaf.0, 0o600).map_err(failed("making the socket for the listener"))?;
    // The old server connects before it answers: no wait comes after it.
    here.set_nonblocking(true).map_err(failed("the socket for the listener"))?;
    let ask = serde_json::to_value(Ask { listen: at, to: leaf.0.clone() })
        .map_err(|e| Failure::caused(Stage::Host, Class::Config, "the path of the status socket", e))?;
    let answer = client
        .call(METHOD, ask)
        .map_err(|e| Failure::caused(Stage::Host, Class::Unavailable, "the old server kept its listener", e))?;
    if !Answer::deserialize(answer).is_ok_and(|answer| answer.handed) {
        return Ok(None);
    }
    let old = own_user(here.accept().map(|(old, _)| old)).map_err(failed("the old server"))?;
    old.set_nonblocking(false).and_then(|()| old.set_read_timeout(Some(STEP))).map_err(failed("the old server"))?;
    let listener = TcpListener::from(pod_hold::netns::recv_fd(old.as_raw_fd())?);
    let there = listener.local_addr().map_err(failed("the listener of the old server"))?;
    if there != at {
        return Err(Failure::new(Stage::Host, Class::Protocol, format!("the old server gave a socket at {there}")));
    }
    listener.set_nonblocking(true).map_err(failed("the listener of the old server"))?;
    Ok(Some((listener, Old(old))))
}

#[cfg(test)]
#[path = "replace_tests.rs"]
mod tests;
