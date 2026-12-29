//! The sockets of the reverse road's pairs. The table of the pairs, their
//! tokens and their file are `pod_relay_core::ssh::pairs`; this module gives
//! it the daemon's sockets ([`Link`], its `Sockets`): the node's writer, the
//! sessions of its operators with their writers, the ids that it gave, the
//! owner's halt and the spares. [`Pairs`] adds the counts of the writers and of
//! the sockets for a planned stop, the times of the spares and the mailbox of
//! the pairing by a code.

use std::collections::HashMap;
use std::ops::Deref;
use std::sync::Arc;
use std::time::{Duration, Instant};

use pod_relay::reverse::SessionId;
use pod_relay_core::contract::ssh::reverse as contract;
use pod_relay_core::ssh::ids::Ids;
use pod_relay_core::ssh::mailbox::Table;
use pod_relay_core::ssh::pairs::{self, Random, Sockets};
use tokio::sync::oneshot;

use super::halt::Halt;
use super::outbox::{Outbox, Writers};
use super::queues::Queues;
use super::spares::{Spacing, Spares};

/// How often a node's socket says that it dropped a frame of a closed session.
const SAY_LATE: Duration = Duration::from_secs(60);

/// One pair of the daemon.
pub type Pair = pairs::Pair<Link>;
/// A pair's state under its lock.
pub type State = pairs::State<Link>;

/// The node's socket, while one is joined.
pub struct NodeLink {
    pub serial: u64,
    /// `None` until it is made, a moment after the claim: a second node meets `409`.
    pub outbox: Option<Outbox>,
    /// When it took the name, for the age in a `409`.
    pub since: Instant,
    /// The ids of its sessions; `None` where the system gave no random bytes.
    ids: Option<Ids>,
    /// When a line last said that a late frame was dropped.
    said: Option<tokio::time::Instant>,
}

impl NodeLink {
    pub fn new(serial: u64, outbox: Option<Outbox>) -> Self {
        Self {
            serial,
            outbox,
            since: Instant::now(),
            ids: pairs::random(&system(), 32).ok().and_then(|key| key.try_into().ok()).map(Ids::new),
            said: None,
        }
    }
}

/// A name takes one replacement of its node in this time.
pub const REPLACE_EVERY: Duration = Duration::from_millis(contract::REPLACE_EVERY_MS);

/// What a node's upgrade found at its name ([`Link::claim`]).
pub enum Claim {
    /// The name was free: the socket has it.
    Taken,
    /// The socket has the name of an older one: that one's writer, once it
    /// had one, and the sessions of its operators, for the caller to close.
    Replaced(Option<Outbox>, Vec<Session>),
    /// A socket of this age holds the name, and the upgrade asked for no
    /// replacement.
    Held(Duration),
    /// The name took a replacement a moment ago; the next one is taken after
    /// this wait.
    TooSoon(Duration),
}

/// What the node answered to an `open`.
#[derive(Debug)]
pub enum Answer {
    Ready,
}

/// One session between an operator and the node.
pub struct Session {
    pub operator: Outbox,
    pub ready: bool,
    /// Told when the node readies the session; dropped when it refuses it.
    pub answer: Option<oneshot::Sender<Answer>>,
    /// Payload both ways, for the pair's cap of the bytes of a session.
    pub bytes: u64,
    /// The member of the pair's net that drew the leg.
    pub by: Option<[u8; 32]>,
}

/// The sockets of one pair.
#[derive(Default)]
pub struct Link {
    pub node: Option<NodeLink>,
    pub sessions: HashMap<SessionId, Session>,
    /// Its owner keeps its operators out, in memory alone.
    pub halted: Option<Halt>,
    /// The sessions readied ahead, which its node's socket asked for.
    pub spares: Spares,
    /// When a node's socket last replaced an older one.
    pub replaced: Option<tokio::time::Instant>,
}

impl Link {
    /// Take the name for the node's socket `serial`; with `replace`, also
    /// from an older socket, once in [`REPLACE_EVERY`].
    pub fn claim(&mut self, serial: u64, replace: bool) -> Claim {
        if let Some(older) = &self.node {
            if !replace {
                return Claim::Held(older.since.elapsed());
            }
            let wait = self.replaced.map_or(Duration::ZERO, |at| REPLACE_EVERY.saturating_sub(at.elapsed()));
            if !wait.is_zero() {
                return Claim::TooSoon(wait);
            }
        }
        match self.node.replace(NodeLink::new(serial, None)) {
            None => Claim::Taken,
            Some(older) => {
                self.replaced = Some(tokio::time::Instant::now());
                Claim::Replaced(older.outbox, self.orphans())
            }
        }
    }

    /// Whether the node's socket `serial` holds the name.
    pub fn holds(&self, serial: u64) -> bool {
        self.node.as_ref().is_some_and(|node| node.serial == serial)
    }

    /// The sessions of a node's socket that is gone, each one forgotten. The
    /// next socket asks for its own spares.
    pub fn orphans(&mut self) -> Vec<Session> {
        self.spares = Default::default();
        self.sessions.drain().map(|(_, session)| session).collect()
    }

    /// Take `id` out of the sessions; its late frames are known by the id.
    pub fn forget(&mut self, id: &SessionId) -> Option<Session> {
        self.sessions.remove(id)
    }

    /// The id of a new session, or of a spare, of the node's socket.
    pub(super) fn new_id(&mut self) -> Option<SessionId> {
        SessionId::parse(self.node.as_mut()?.ids.as_mut()?.draw()?.as_bytes()).ok()
    }

    /// Whether the node's socket had `id`, which no session has now: its frame
    /// was on its way at the Close, for as long as the way up holds it, and is
    /// dropped. `Some(true)` for a frame that a line says, once in [`SAY_LATE`].
    ///
    /// No count of the bytes closes the socket. They came as fast as the socket
    /// gives them, as the bytes of a live session do, and the role keeps none. An
    /// honest node on a fast line whose operators cancel their downloads sends
    /// any number of them, and a Close would end each other session of it.
    pub(super) fn in_flight(&mut self, id: &SessionId) -> Option<bool> {
        let node = self.node.as_mut()?;
        if !node.ids.as_ref()?.gave(id.as_str()) {
            return None;
        }
        let says = node.said.is_none_or(|at| at.elapsed() >= SAY_LATE);
        if says {
            node.said = Some(tokio::time::Instant::now());
        }
        Some(says)
    }
    /// The node's writer, when a node is joined.
    pub fn node_outbox(&self) -> Option<Outbox> {
        self.node.as_ref().and_then(|n| n.outbox.clone())
    }
}

impl Sockets for Link {
    type Taken = (Option<Outbox>, Vec<Session>);

    fn joined(&self) -> bool {
        self.node_outbox().is_some()
    }

    fn room(&self) -> bool {
        self.joined() && self.sessions.len() < super::MAX_SESSIONS
    }

    fn take(&mut self) -> Self::Taken {
        let node = self.node.take().and_then(|n| n.outbox);
        (node, self.sessions.drain().map(|(_, s)| s).collect())
    }

    /// Each operator first, so that none hears `node disconnected` before
    /// the pair's own end.
    fn close((node, sessions): Self::Taken, code: u16, why: &str) -> (bool, usize) {
        for session in &sessions {
            session.operator.close(code, why);
        }
        if let Some(node) = &node {
            node.close(code, why);
        }
        (node.is_some(), sessions.len())
    }
}

/// The pairs of the daemon, with what their sockets share.
pub struct Pairs {
    table: pairs::Pairs<Link>,
    /// The writers of the sockets, which a planned stop waits for.
    pub writers: Arc<Writers>,
    /// The sockets' own tasks, each until its peer answered the role's
    /// Close: a planned stop ends no socket before that, as a reset can lose
    /// the Close on its way.
    pub live: Arc<Writers>,
    /// The queues of the operators of each pair, under one bound.
    pub queues: Arc<Queues>,
    /// The mailbox of the pairing by a code: one table for each role.
    pub mailbox: Table,
    /// The times of the nodes' spares, or a test's.
    spacing: Spacing,
}

impl Deref for Pairs {
    type Target = pairs::Pairs<Link>;

    fn deref(&self) -> &Self::Target {
        &self.table
    }
}

impl Pairs {
    /// The pairs of `table`, and a mailbox, drawn from `random`.
    pub fn of(table: pairs::Pairs<Link>, random: Random) -> Pairs {
        let (writers, live, queues, spacing) = Default::default();
        Pairs { table, writers, live, queues, mailbox: Table::new(random), spacing }
    }

    /// No pairs, in memory alone, drawn from the system's randomness.
    pub fn in_memory() -> Pairs {
        let random = system();
        Pairs::of(pairs::Pairs::new(random.clone()), random)
    }

    /// The same pairs with the times of a test's spares.
    pub fn with_spacing(mut self, spacing: Spacing) -> Pairs {
        let least = Duration::from_millis(1);
        self.spacing = Spacing { check: spacing.check.max(least), ..spacing };
        self
    }

    /// The same pairs in a table of `room` places: a test's.
    pub fn with_room(mut self, room: usize) -> Pairs {
        self.table = self.table.with_room(room);
        self
    }

    /// The same pairs with a cap of `bytes` for each session, both ways
    /// together. `/relays.json` publishes it.
    pub fn with_session_bytes(mut self, bytes: u64) -> Pairs {
        self.table = self.table.with_session_bytes(bytes);
        self
    }

    /// The same pairs whose operators' sockets have `queues`. `/relays.json`
    /// publishes the bound of one.
    pub fn with_queues(mut self, queues: Queues) -> Pairs {
        self.queues = Arc::new(queues);
        self
    }

    /// The times of the role's spares.
    pub fn spacing(&self) -> Spacing {
        self.spacing
    }

    /// A planned stop: each socket of each pair gets `1012`, which its
    /// client tells from a lost link, after the frames that wait for it, the
    /// sessions' last bytes, for [`super::STOP_GRACE`]; a socket that has not
    /// taken them by then gets it before them. Then each socket ends at its
    /// peer's answer, so that the role's end is no reset, which can lose the
    /// Close at the peer (RFC 6455, section 7.1.1). No socket joins
    /// meanwhile, and the pairs stay, in the file too. Whether each Close
    /// went out and each socket ended within `limit`, the whole wait.
    pub async fn restart(&self, limit: Duration) -> bool {
        self.restart_with(super::STOP_GRACE.min(limit), limit).await
    }

    pub(super) async fn restart_with(&self, grace: Duration, limit: Duration) -> bool {
        let until = tokio::time::Instant::now() + limit;
        let _held = self.hold_joins();
        for socket in self.sockets() {
            socket.close(super::RESTART, super::RESTARTING);
        }
        if !self.writers.settled(grace).await {
            // Each socket again, so that one that joined as the stop began
            // hears it too.
            for socket in self.sockets() {
                socket.abort(super::RESTART, super::RESTARTING);
            }
        }
        let left = || until.saturating_duration_since(tokio::time::Instant::now());
        self.writers.settled(left()).await && self.live.settled(left()).await
    }

    /// The writer of each socket of each pair: each operator's before its
    /// node's, so that no operator hears `node disconnected` first.
    fn sockets(&self) -> Vec<Outbox> {
        let mut sockets = Vec::new();
        for pair in self.each() {
            let state = pair.lock();
            sockets.extend(state.sockets.sessions.values().map(|session| session.operator.clone()));
            sockets.extend(state.sockets.node_outbox());
        }
        sockets
    }
}

/// The system's randomness, for the names and tokens of the pairs and the
/// ids of the mailboxes.
pub fn system() -> Random {
    Arc::new(|buf: &mut [u8]| {
        pod_core::entropy::Entropy::fill(&mut pod_core::entropy::OsEntropy, buf)
            .map_err(|_| "the system gave no random bytes".to_string())
    })
}

#[cfg(test)]
#[path = "link_tests.rs"]
mod tests;
