//! The settings of a server, its accept loop, its decision about a request
//! and its planned stop.

use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use pod_core::http1::Request;
use pod_core::stop::Stop;
use pod_core::{Class, Failure, Stage};
use pod_ws::server::{self, OriginPolicy};
use sha2::{Digest as _, Sha256};
use tokio::net::TcpListener;

use crate::code::{Code, Refusal};
use crate::layer::Layer;
use crate::note::{Note, Notes};
use crate::quiet::Room;
use crate::state::{Started, State, Status, TELL_EVERY};
use crate::target::{Target, To};
use crate::token::{Token, check_header, sole};
use crate::waiting::Waiting;
use crate::{carry, conn};

/// The most that [`Settings::max_message`] can be: 4 MiB.
pub const MESSAGE_MOST: usize = 4 << 20;

/// The pause after a failed accept (no descriptor is left), so that the loop
/// does not spin.
const ACCEPT_PAUSE: Duration = Duration::from_millis(50);

/// The bounds that a user does not set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds {
    /// The whole head of a request, from the accept.
    pub head: Duration,
    /// The connections that have not shown a token.
    pub waiting: usize,
    /// The connection to a target.
    pub dial: Duration,
    /// The logins that wait for a slot, with [`Settings::queue`].
    pub queue: usize,
    /// The time that one way of a connection goes on after the other way
    /// ended.
    pub linger: Duration,
    /// The wait for the answer to the Close of a stop.
    pub close: Duration,
}

impl Default for Bounds {
    fn default() -> Bounds {
        let secs = Duration::from_secs;
        Bounds { head: secs(5), waiting: 64, dial: secs(5), queue: 256, linger: secs(5), close: secs(2) }
    }
}

/// The settings of a server.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The path of the upgrade. `PATH/NAME` selects the target `NAME`.
    pub path: String,
    /// The targets; the first one is the default.
    pub targets: Vec<Target>,
    /// A header of the request that names the target.
    pub target_header: Option<String>,
    pub token: Token,
    /// The exact origins. With none, the `Origin` of a request is not
    /// looked at.
    pub origins: Vec<String>,
    pub max_connections: usize,
    /// How long a login waits for a slot when each one is taken. With 0, it is
    /// refused at once.
    pub queue: Duration,
    /// The most connections that are opened ahead and wait for their first
    /// data. With 0, each target is dialed at the upgrade.
    pub max_ahead: usize,
    /// The longest time that one of them waits.
    pub ahead_life: Duration,
    /// How long a session waits for its client after a broken WebSocket, with its
    /// slot and its target. With 0, a session ends with its WebSocket.
    pub resume: Duration,
    /// The time between two pings of the server.
    pub ping: Duration,
    /// A client that sends nothing for this time, no pong either, is dead.
    pub dead_after: Duration,
    /// A target that takes no byte for this time, while bytes for it wait,
    /// is left.
    pub stall_after: Duration,
    /// The most bytes of one message of a client.
    pub max_message: usize,
    /// The time that open connections get after the start of a stop.
    pub drain: Duration,
    pub bounds: Bounds,
}

fn usage(why: impl Into<String>) -> Failure {
    Failure::new(Stage::Host, Class::Usage, why)
}

impl Settings {
    /// The defaults with `token` and `targets`.
    pub fn new(token: Token, targets: Vec<Target>) -> Settings {
        Settings {
            path: "/ws".into(),
            targets,
            target_header: None,
            token,
            origins: Vec::new(),
            max_connections: 32,
            queue: Duration::ZERO,
            max_ahead: 32,
            ahead_life: Duration::from_secs(30 * 60),
            resume: Duration::ZERO,
            ping: Duration::from_secs(20),
            dead_after: Duration::from_secs(60),
            stall_after: Duration::from_secs(120),
            max_message: 1 << 20,
            drain: Duration::ZERO,
            bounds: Bounds::default(),
        }
    }

    /// The settings agree with each other; the failure is a usage error.
    pub fn check(&self) -> Result<(), Failure> {
        let graphic = self.path.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'?' | b'#'));
        if !self.path.starts_with('/') || !graphic {
            return Err(usage(format!("the path {:?} is not a path that starts with /", self.path)));
        }
        if self.targets.is_empty() {
            return Err(usage("give a target"));
        }
        for (n, target) in self.targets.iter().enumerate() {
            if self.targets[..n].iter().any(|before| before.name == target.name) {
                return Err(usage(format!("the target {} is given twice", target.name)));
            }
        }
        if let Some(header) = &self.target_header {
            check_header(header).map_err(usage)?;
        }
        for origin in &self.origins {
            let host = origin.split_once("://").map(|(_, host)| host).unwrap_or_default();
            if host.is_empty() || host.contains('/') || !origin.bytes().all(|b| b.is_ascii_graphic()) {
                return Err(usage(format!("the origin {origin:?} is not SCHEME://HOST or SCHEME://HOST:PORT")));
            }
        }
        if self.max_connections == 0 {
            return Err(usage("the most connections are 1 or more"));
        }
        if self.ping.is_zero() || self.dead_after <= self.ping {
            return Err(usage("the time of a dead client is longer than the time between two pings"));
        }
        if self.stall_after.is_zero() {
            return Err(usage("the time of a target that takes no bytes is more than 0"));
        }
        if self.ahead_life.is_zero() {
            return Err(usage("the time of a connection that is opened ahead is more than 0"));
        }
        if !(1..=MESSAGE_MOST).contains(&self.max_message) {
            return Err(usage(format!("a message has 1 to {MESSAGE_MOST} bytes")));
        }
        Ok(())
    }

    /// The most logins that wait for a slot.
    pub(crate) fn queue_limit(&self) -> usize {
        if self.queue.is_zero() { 0 } else { self.bounds.queue }
    }

    /// A SHA-256 over each setting that decides who gets in and where: the path,
    /// the header, the form and the digest of the token, the origins, the header
    /// of the target, and the targets in their order. Two servers with one value
    /// let the same requests in.
    ///
    /// It holds no token. It is a hash over the SHA-256 of the token, so a guess
    /// is no easier to test with it than with the file of that digest.
    pub fn entry_digest(&self) -> [u8; 32] {
        let mut hash = Sha256::new();
        // Each part has its length before it: no two settings give one text.
        let mut add = |part: &[u8]| {
            hash.update((part.len() as u64).to_be_bytes());
            hash.update(part);
        };
        add(b"podportal entry 1");
        add(self.path.as_bytes());
        self.token.parts().into_iter().for_each(&mut add);
        let mut origins: Vec<&str> = self.origins.iter().map(String::as_str).collect();
        origins.sort_unstable();
        origins.dedup();
        add(&(origins.len() as u64).to_be_bytes());
        origins.into_iter().for_each(|origin| add(origin.as_bytes()));
        // An empty name is no header.
        add(self.target_header.as_deref().unwrap_or_default().to_ascii_lowercase().as_bytes());
        for target in &self.targets {
            add(target.name.as_bytes());
            add(target.kind().as_bytes());
            match &target.to {
                To::Address(at) => add(at.to_string().as_bytes()),
                // One relative path can be two files in two directories.
                To::OwnerFile(file) => {
                    let file = std::path::absolute(file).unwrap_or_else(|_| file.clone());
                    add(file.as_os_str().as_encoded_bytes());
                }
            }
        }
        hash.finalize().into()
    }

    /// The target of `head`, and the key of its upgrade. The token and the
    /// origin come first, and both are looked at: neither the answer nor its
    /// time says which one was wrong.
    pub(crate) fn admit(&self, head: &Request) -> Result<(usize, String), Refusal> {
        let origins = match self.origins.is_empty() {
            true => OriginPolicy::Any,
            false => OriginPolicy::Exact(self.origins.clone()),
        };
        let (token, origin) = (self.token.opens(head), origins.check(head).is_ok());
        if !(token & origin) {
            return Err(Code::Forbidden.into());
        }
        let target = self.target_of(head).ok_or(Code::UnknownTarget)?;
        two_readings(head)?;
        match server::check_upgrade_with(head, &OriginPolicy::Any) {
            Ok(key) => Ok((target, key)),
            Err(refused) => Err(Refusal::saying(Code::NotWebsocket, format!("{}.", refused.why))),
        }
    }

    /// The target that the path or the header names; the first one when
    /// neither does. A path and a header that name two targets name none.
    fn target_of(&self, head: &Request) -> Option<usize> {
        let path = head.target.split('?').next().unwrap_or_default();
        let rest = path.strip_prefix(self.path.trim_end_matches('/'))?;
        let by_path = match rest.strip_prefix('/') {
            Some(name) => Some(name).filter(|name| !name.is_empty()),
            None if rest.is_empty() => None,
            None => return None,
        };
        let header = self.target_header.as_ref().map(|name| name.to_ascii_lowercase());
        let by_header = match header.filter(|name| head.has(name)) {
            Some(name) => Some(sole(head, &name)?).filter(|name| !name.is_empty()),
            None => None,
        };
        let name = match (by_path, by_header) {
            (Some(one), Some(other)) if one != other => return None,
            (None, None) => return Some(0),
            (one, other) => one.or(other)?,
        };
        self.targets.iter().position(|target| target.name == name)
    }
}

/// An upgrade has no body and one key. The bytes after its head are frames
/// here; a proxy that believes `Content-Length` or `Transfer-Encoding` sees a
/// body there. One `Content-Length: 0` says that there is none, and an entry
/// in front can add it. The rule is of this server alone: `pod_ws::server`
/// permits each of them.
fn two_readings(head: &Request) -> Result<(), Refusal> {
    let all = |name: &str| head.headers.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    let said = if head.has("transfer-encoding") || !matches!(all("content-length")[..], [] | ["0"]) {
        "An upgrade has no body: no Transfer-Encoding, and no Content-Length but one of 0."
    } else if all("sec-websocket-key").len() > 1 {
        "An upgrade has one Sec-WebSocket-Key."
    } else {
        return Ok(());
    };
    Err(Refusal::saying(Code::NotWebsocket, said))
}

/// A server.
pub struct Portal {
    pub(crate) settings: Settings,
    pub(crate) state: Arc<State>,
    pub(crate) waiting: Arc<Waiting>,
    pub(crate) stop: Stop,
    /// A stop lets a request that came before it have its answer.
    pub(crate) patient: AtomicBool,
    /// The memory for the clients whose target takes no bytes.
    pub(crate) room: Room,
    /// The sessions that outlive their WebSocket.
    pub(crate) layer: Option<Layer>,
    notes: Notes,
}

impl std::fmt::Debug for Portal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Portal").field("settings", &self.settings).finish_non_exhaustive()
    }
}

impl Portal {
    /// A server with checked settings, whose log lines go to `notes`.
    pub fn new(settings: Settings, notes: Notes) -> Result<Arc<Portal>, Failure> {
        settings.check()?;
        Ok(Arc::new(Portal {
            state: State::new(settings.max_connections, settings.max_ahead, settings.queue_limit(), &settings.targets),
            waiting: Waiting::new(settings.bounds.waiting),
            stop: Stop::default(),
            patient: AtomicBool::new(false),
            room: Room::of_host(),
            layer: Layer::of(&settings),
            notes,
            settings,
        }))
    }

    pub(crate) fn note(&self, note: Note) {
        (self.notes)(&note);
    }

    /// Show how the process of this server started in its status. The first call
    /// counts.
    pub fn started(&self, how: Started) {
        self.state.started(how);
    }

    /// The state of the server now.
    pub fn status(&self) -> Status {
        let away = self.layer.as_ref().map_or(0, Layer::away);
        Status { away, resume_seconds: self.settings.resume.as_secs(), ..self.state.status() }
    }

    /// Accept on `listener` until this future is dropped, which closes the
    /// listener. Each connection runs in a task of its own, and lives past
    /// the drop: [`Portal::stop`] ends it.
    pub async fn serve(self: Arc<Portal>, listener: TcpListener) {
        if let Ok(at) = listener.local_addr() {
            self.state.listens(at);
        }
        let mut tells = tokio::time::interval(TELL_EVERY);
        loop {
            let accepted = tokio::select! {
                accepted = listener.accept() => accepted,
                _ = tells.tick() => {
                    self.tell(false);
                    continue;
                }
            };
            match accepted {
                Ok((tcp, from)) => {
                    // Counted before its task runs: a stop waits for it.
                    let socket = self.stop.socket();
                    tokio::spawn(conn::serve(self.clone(), socket, tcp, from));
                }
                Err(e) => {
                    self.refused_accept(&e);
                    tokio::time::sleep(ACCEPT_PAUSE).await;
                }
            }
        }
    }

    /// Count a failed accept, which has no peer to answer, and tell it where
    /// the log is due a line: with no descriptor left it can come 20 times in
    /// a second.
    fn refused_accept(&self, e: &std::io::Error) {
        tracing::debug!(error = %e, "an accept failed");
        if let Some(count) = self.state.accept_failed() {
            self.note(Note::warn("portal.accept_failed").with("count", count).with("text", e.to_string()));
        }
    }

    /// Tell the refusals and the failed accepts that the log did not tell: each
    /// one whose line is due, or each one with `all`.
    fn tell(&self, all: bool) {
        let (refused, accepts) = self.state.untold(all);
        for (code, count) in refused {
            self.note(Note::warn("portal.refused").with("code", code.name()).with("count", count));
        }
        if let Some(count) = accepts {
            self.note(Note::warn("portal.accept_failed").with("count", count));
        }
    }

    /// End each connection: at once one with no token yet and one that is
    /// opened ahead, which gets the Close 1001 too, and each open one after [`Settings::drain`] with a Close 1001. True when each
    /// one ended in time. The listener is the caller's to close first.
    pub async fn stop(&self) -> bool {
        self.state.drains();
        let each = self.stop.run(self.settings.drain + self.settings.bounds.close + Duration::from_secs(1)).await;
        self.tell(true);
        each
    }

    /// [`Portal::stop`] of a server whose listener another server has now: a
    /// connection that this one accepted, and that has no answer to its
    /// request, still gets it. The bounds of the head, of the line for a slot and
    /// of the dial hold.
    pub async fn hand_over(&self) -> bool {
        self.patient.store(true, Ordering::SeqCst);
        self.state.drains();
        let Bounds { head, dial, close, .. } = self.settings.bounds;
        let answer = head + self.settings.queue + dial;
        let each = self.stop.run(self.settings.drain + answer + close + Duration::from_secs(1)).await;
        self.tell(true);
        each
    }

    /// The times of one connection.
    pub(crate) fn times(&self) -> carry::Times {
        let Settings { ping, dead_after, stall_after, drain, bounds, .. } = &self.settings;
        let (linger, close) = (bounds.linger, bounds.close);
        carry::Times { ping: *ping, dead: *dead_after, stall: *stall_after, linger, drain: *drain, close }
    }

    /// Count a refusal and tell it, where the log is due a line.
    pub(crate) fn refused(&self, refusal: &Refusal, target: Option<usize>, from: SocketAddr) {
        let Some(count) = self.state.refused(refusal.code, target) else { return };
        let mut note = Note::warn("portal.refused").with("code", refusal.code.name()).with("count", count);
        if let Some(target) = target.and_then(|n| self.settings.targets.get(n)) {
            note = note.with("target", target.name.as_str());
        }
        self.note(note.with("from", from.to_string()));
    }
}

#[cfg(test)]
#[path = "portal_tests.rs"]
mod tests;
