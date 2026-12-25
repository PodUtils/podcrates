//! The pairs of the role's reverse road: made by `POST /v1/pair`, each with
//! a token for its node, one for its operators and one for its stop, and the
//! contract's life of 72 h at most. A pair keeps the SHA-256 of each token,
//! never the token, so that its file gives nobody a credential; a token is
//! compared by its digest, in constant time. The pairs live in memory and,
//! when the caller gives a [`Keep`], in the text that it keeps, so that a
//! node and its sessions come back after a restart. Its owner, who alone
//! holds the stop token, renews a pair: 72 h from then, its tokens the same,
//! so that each operator's file keeps working. A pair made with `once` takes
//! its connect token at one upgrade alone: a token that leaks after it is
//! worth nothing, also after a restart. Its node registers tokens of one leg,
//! and rotates its stop token ([`Leg`], [`Pairs::rotate`]). A key that the
//! role mints for has a share of the table ([`Asker`], [`reserve`]).
//!
//! The sockets of a pair are the caller's ([`Sockets`]): this table holds
//! them under the pair's lock, and ends them when the pair ends. The clock
//! and the randomness are the caller's too.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};

use crate::contract::ssh::{LIMITS, reverse};

/// The contract's longest life of a pair.
pub const LIFETIME_MS: u64 = reverse::PAIR_LIFE_MS;
/// The pairs that the role keeps at once; past it, a new pair waits (`429`).
pub const MAX_PAIRS: usize = 4096;
/// The largest file of pairs read: [`MAX_PAIRS`] of a few hundred bytes
/// each.
pub const FILE_MOST: u64 = 4 << 20;

/// Where the table is kept: the caller writes the whole body in one step (a
/// private file and a rename), or says why it could not.
pub type Keep = Arc<dyn Fn(&[u8]) -> Result<(), String> + Send + Sync>;

/// Which token a request carries, by its path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Node,
    Connect,
    Stop,
}

/// A new pair, with its tokens, for the answer of `/v1/pair` only.
pub struct Made {
    pub name: String,
    pub node: String,
    pub connect: String,
    pub stop: String,
    pub expires_ms: u64,
    /// Its connect token takes one upgrade alone.
    pub once: bool,
}

impl core::fmt::Debug for Made {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Made").field("name", &self.name).field("tokens", &"<redacted>").finish()
    }
}

/// Why no pair was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotMade {
    /// The name drawn is in use: `409`, which a client answers with a new
    /// request, as the contract's short index says.
    NameInUse,
    /// [`MAX_PAIRS`] are kept: `429`.
    Full,
    /// The key holds `holds` pairs, past its reserve of `share`, and the
    /// places left are the other keys': `429`, in words of its own.
    Share { holds: usize, share: usize },
    /// No randomness, or a keep that took no write.
    Failed(String),
}

/// The sockets of one pair, which the caller holds: its node's and its
/// operators' sessions. `()` is a table with no sockets.
pub trait Sockets: Default + Send {
    /// What [`Sockets::take`] takes out at the pair's end.
    type Taken;
    /// Whether a node is joined.
    fn joined(&self) -> bool;
    /// Whether a node is joined with room for one more session.
    fn room(&self) -> bool;
    /// Take each socket out, under the pair's lock, at its end.
    fn take(&mut self) -> Self::Taken;
    /// Close each socket taken with `code` and `why`, after what waits for
    /// it, outside the lock: whether a node was joined, and the sessions.
    fn close(taken: Self::Taken, code: u16, why: &str) -> (bool, usize);
}

impl Sockets for () {
    type Taken = ();
    fn joined(&self) -> bool {
        false
    }
    fn room(&self) -> bool {
        false
    }
    fn take(&mut self) {}
    fn close((): (), _: u16, _: &str) -> (bool, usize) {
        (false, 0)
    }
}

/// The state of a pair under its lock.
#[derive(Default)]
pub struct State<S> {
    /// Stopped or expired: nothing joins it again.
    pub ended: bool,
    /// The caller's sockets.
    pub sockets: S,
}

/// One pair and what its sockets share.
pub struct Pair<S: Sockets = ()> {
    pub name: String,
    /// When it ends, in ms since the epoch: later at each renewal.
    expires: AtomicU64,
    /// The cap of one session, both ways together: the table's
    /// ([`Pairs::with_session_bytes`]), none on a carrier.
    pub session_bytes: u64,
    digests: [[u8; 32]; 3],
    state: Mutex<State<S>>,
    /// Its connect token takes one upgrade alone.
    pub once: bool,
    /// The one upgrade of a pair of `once` was taken.
    spent: AtomicBool,
    /// The tokens of one leg that its node registered, and its stop token
    /// as its node rotated it.
    held: legs::Held,
    /// The fingerprint of the key that made it, for its share; none for a
    /// role that mints for anyone, and for a pair of before.
    maker: Option<String>,
}

impl<S: Sockets> Pair<S> {
    /// The one pair of a carrier's role, named `name`: it is in no table, so
    /// no request finds it and no token takes it; it never expires, and its
    /// sessions have no cap of bytes.
    pub fn carried(name: &str) -> Pair<S> {
        Pair::new(name.to_string(), u64::MAX, u64::MAX, [[0; 32]; 3])
    }

    fn new(name: String, expires_ms: u64, session_bytes: u64, digests: [[u8; 32]; 3]) -> Pair<S> {
        let (expires, state, held) = (AtomicU64::new(expires_ms), Default::default(), Default::default());
        let (once, spent, maker) = (false, AtomicBool::new(false), None);
        Pair { name, expires, session_bytes, digests, state, once, spent, held, maker }
    }

    /// Take the one upgrade of a pair of `once`: `true` the first time
    /// alone, also for two upgrades at once; `true` for each upgrade of
    /// another pair.
    pub fn take_connect(&self) -> bool {
        !self.once || self.spent.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok()
    }

    /// Whether the connect token of a pair of `once` was taken.
    pub fn connect_spent(&self) -> bool {
        self.once && self.spent.load(Ordering::SeqCst)
    }

    /// When the pair ends now, in ms since the epoch.
    pub fn expires_ms(&self) -> u64 {
        self.expires.load(Ordering::SeqCst)
    }

    pub fn lock(&self) -> MutexGuard<'_, State<S>> {
        lock(&self.state)
    }

    fn takes(&self, role: Role, token: &str) -> bool {
        // The stop token as its node rotated it.
        if role == Role::Stop {
            return self.held.takes_stop(&self.digests[2], &digest(token));
        }
        let wanted = &self.digests[role as usize];
        same(wanted, &digest(token))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// The pairs of one role.
pub struct Pairs<S: Sockets = ()> {
    map: Mutex<BTreeMap<String, Arc<Pair<S>>>>,
    /// Where they are kept, when the user named a file.
    keep: Option<Keep>,
    random: Random,
    serial: AtomicU64,
    /// A planned stop closes each socket: none joins meanwhile.
    stopping: AtomicBool,
    /// The places of the table: [`MAX_PAIRS`], or a test's.
    room: Option<usize>,
    /// The cap of one session of each pair, both ways together.
    session_bytes: u64,
}

impl<S: Sockets> Pairs<S> {
    /// No pairs, in memory alone, drawn from `random`, with the cap of a
    /// session of the contract.
    pub fn new(random: Random) -> Pairs<S> {
        let (map, serial, stopping) = (Mutex::default(), AtomicU64::new(0), AtomicBool::new(false));
        let session_bytes = LIMITS.max_reverse_session_bytes;
        Pairs { map, keep: None, random, serial, stopping, room: None, session_bytes }
    }

    /// The same pairs, with a cap of `bytes` for each session, both ways
    /// together; `NO_BYTE_CAP` of the contract is no cap. Give it before the
    /// table serves: a pair in use keeps its cap.
    pub fn with_session_bytes(mut self, bytes: u64) -> Pairs<S> {
        self.session_bytes = bytes;
        for pair in lock(&self.map).values_mut().filter_map(Arc::get_mut) {
            pair.session_bytes = bytes;
        }
        self
    }

    /// The cap of one session of each pair, both ways together.
    pub fn session_bytes(&self) -> u64 {
        self.session_bytes
    }

    /// The pairs of `kept`, the text of the file of before (none for a
    /// role's first run), that have not expired at `now_ms`; each change is
    /// given to `keep` from now on. `shown` names the file in a refusal.
    pub fn open(random: Random, kept: Option<&str>, keep: Keep, shown: &str, now_ms: u64) -> Result<Pairs<S>, String> {
        let mut pairs = Pairs::new(random);
        pairs.keep = Some(keep);
        let Some(text) = kept else { return Ok(pairs) };
        let file: File = serde_json::from_str(text).map_err(|e| format!("{shown}: not a file of pairs: {e}"))?;
        let mut map = lock(&pairs.map);
        for kept in file.pairs.into_iter().filter(|p| p.expires > now_ms) {
            let digests = kept.digests()?;
            let mut pair = Pair::new(kept.name, kept.expires, pairs.session_bytes, digests);
            // Its maker's share holds across a restart.
            (pair.once, pair.spent, pair.maker) = (kept.once, AtomicBool::new(kept.spent), kept.maker);
            // The stop token to come, which its node asked for.
            pair.held.next_stop(kept.next_stop.as_deref(), &pair.name)?;
            map.insert(pair.name.clone(), Arc::new(pair));
        }
        drop(map);
        Ok(pairs)
    }

    /// A new pair, made at `now_ms`, kept when there is a keep.
    pub fn make(&self, now_ms: u64) -> Result<Made, NotMade> {
        self.make_with(now_ms, false)
    }

    /// [`Pairs::make`], with a connect token that takes one upgrade alone
    /// when `once`.
    pub fn make_with(&self, now_ms: u64, once: bool) -> Result<Made, NotMade> {
        self.make_for(now_ms, once, None)
    }

    /// [`Pairs::make_with`] for `asker`, a key that proved itself, within its
    /// share of the table; with none, the pair counts against no key.
    pub fn make_for(&self, now_ms: u64, once: bool, asker: Option<&Asker>) -> Result<Made, NotMade> {
        let from = &self.random;
        let made = Made {
            name: format!("p-{}", hex(&random(from, 16).map_err(NotMade::Failed)?)),
            node: base36(from, 64).map_err(NotMade::Failed)?,
            connect: base36(from, 64).map_err(NotMade::Failed)?,
            stop: base36(from, 64).map_err(NotMade::Failed)?,
            expires_ms: now_ms + LIFETIME_MS,
            once,
        };
        {
            let mut map = lock(&self.map);
            map.retain(|_, p| p.expires_ms() > now_ms);
            if map.contains_key(&made.name) {
                return Err(NotMade::NameInUse);
            }
            if map.len() >= self.room() {
                return Err(NotMade::Full);
            }
            if let Some(asker) = asker {
                share::check(&map, self.room(), asker)?;
            }
            let digests = [digest(&made.node), digest(&made.connect), digest(&made.stop)];
            let mut pair = Pair::new(made.name.clone(), made.expires_ms, self.session_bytes, digests);
            (pair.once, pair.maker) = (once, asker.map(|a| a.key.clone()));
            map.insert(made.name.clone(), Arc::new(pair));
        }
        if let Err(why) = self.save() {
            // A pair that its file did not take is no pair: nobody holds it.
            lock(&self.map).remove(&made.name);
            return Err(NotMade::Failed(why));
        }
        Ok(made)
    }

    /// The pair `name` whose `role` token is `token`, unless it expired at
    /// `now_ms` or was ended.
    pub fn find(&self, name: &str, role: Role, token: Option<&str>, now_ms: u64) -> Option<Arc<Pair<S>>> {
        let pair = lock(&self.map).get(name).cloned()?;
        if pair.expires_ms() <= now_ms {
            self.end(name, 1001, "pair expired");
            return None;
        }
        let taken = token.is_some_and(|t| pair.takes(role, t)) && !pair.lock().ended;
        // A connect token of `once` that its upgrade took is refused, at the
        // status too, as each failed authentication is.
        (taken && !(role == Role::Connect && pair.connect_spent())).then_some(pair)
    }

    /// Whether a pair of `name` is held and has not ended: for the owner's
    /// line of a refusal alone, never for an answer.
    pub fn holds(&self, name: &str) -> bool {
        let pair = lock(&self.map).get(name).cloned();
        pair.is_some_and(|pair| !pair.lock().ended)
    }

    /// Take the connect token of `pair` for its upgrade: `false` for a token
    /// of `once` that an upgrade took, and for one whose use the keep could
    /// not hold, so that a restart never gives it a second.
    pub fn spend_connect(&self, pair: &Pair<S>) -> bool {
        pair.take_connect() && (!pair.once || self.save().is_ok())
    }

    /// Renew the pair `name` at `now_ms`: it ends [`LIFETIME_MS`] after,
    /// never earlier than it did, with its tokens; the keep holds it. The new
    /// expiry, or `None` for no such pair, or one that ended; a keep that
    /// took no write leaves the old expiry, and says why. The caller checked
    /// the stop token.
    pub fn renew(&self, name: &str, now_ms: u64) -> Result<Option<u64>, String> {
        let Some(pair) = lock(&self.map).get(name).cloned() else { return Ok(None) };
        if pair.lock().ended || pair.expires_ms() <= now_ms {
            return Ok(None);
        }
        let before = pair.expires.fetch_max(now_ms.saturating_add(LIFETIME_MS), Ordering::SeqCst);
        if let Err(why) = self.save() {
            pair.expires.store(before, Ordering::SeqCst);
            return Err(why);
        }
        Ok(Some(pair.expires_ms()))
    }

    /// End the pair `name` (a stop, or its expiry): each of its sockets gets
    /// `code` and `why` after what waits for it, and its tokens are refused
    /// from now on. Whether a node was joined, and the sessions that it had.
    pub fn end(&self, name: &str, code: u16, why: &str) -> Option<(bool, usize)> {
        let pair = lock(&self.map).remove(name)?;
        let _ = self.save();
        let mut state = pair.lock();
        state.ended = true;
        let taken = state.sockets.take();
        drop(state);
        Some(S::close(taken, code, why))
    }

    /// The pair `name`, whose token the caller checked, ended or not.
    pub fn named(&self, name: &str) -> Option<Arc<Pair<S>>> {
        lock(&self.map).get(name).cloned()
    }

    /// Each pair, for a planned stop's walk of the sockets.
    pub fn each(&self) -> Vec<Arc<Pair<S>>> {
        lock(&self.map).values().cloned().collect()
    }

    /// A number for each node's socket, so that the end of one never
    /// detaches the next.
    pub fn serial(&self) -> u64 {
        self.serial.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// How many pairs are kept.
    pub fn len(&self) -> usize {
        lock(&self.map).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// No socket joins until the guard ends: a planned stop's.
    pub fn hold_joins(&self) -> Stopping<'_> {
        self.stopping.store(true, Ordering::SeqCst);
        Stopping(&self.stopping)
    }

    /// Whether a planned stop runs, so that a socket must not join.
    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    fn save(&self) -> Result<(), String> {
        let Some(keep) = &self.keep else { return Ok(()) };
        // Each pair as its file keeps it, its stop token as rotated.
        let kept: Vec<Kept> = lock(&self.map).values().map(|p| p.kept()).collect();
        let body = serde_json::to_vec(&File { pairs: kept }).map_err(|e| e.to_string())?;
        keep(&body)
    }
}

/// While it lives, no socket joins a pair of the role; its end lets them in
/// again, also when the stop that held it was dropped half way.
pub struct Stopping<'a>(&'a AtomicBool);

impl Drop for Stopping<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// The file: each pair with the digests of its tokens.
#[derive(Serialize, Deserialize)]
struct File {
    pairs: Vec<Kept>,
}

#[derive(Serialize, Deserialize)]
struct Kept {
    name: String,
    expires: u64,
    node: String,
    connect: String,
    stop: String,
    /// A pair of `once`, and whether its connect token was taken; a file of
    /// before has neither.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    once: bool,
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    spent: bool,
    /// The digest of the stop token to come, which its node asked for and
    /// whose first use makes it the stop token; a file of before has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_stop: Option<String>,
    /// The fingerprint of the key that made it; a file of before, and a pair
    /// of a role for anyone, have none, and count against no key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    maker: Option<String>,
}

impl Kept {
    fn digests(&self) -> Result<[[u8; 32]; 3], String> {
        let one = |text: &str| {
            let bytes = text.is_ascii().then(|| parse_digest(text)).flatten();
            bytes.ok_or_else(|| format!("pair {}: a digest is not 64 hex digits", self.name))
        };
        if !is_pair_name(&self.name) {
            return Err(format!("pair {:?}: not a name of a pair", self.name));
        }
        Ok([one(&self.node)?, one(&self.connect)?, one(&self.stop)?])
    }
}

/// The form of a node name in the path of the reverse road: 1 to 128 bytes
/// of `[a-z0-9._-]`, not first `-` or `.`.
fn is_pair_name(name: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_');
    let first_ok = !name.starts_with(['-', '.']);
    !name.is_empty() && name.len() <= 128 && first_ok && name.bytes().all(allowed)
}

// The names and tokens that a pair draws, and their digests.
#[path = "pairs/draw.rs"]
mod draw;
pub use draw::{Random, digest, hex, parse_digest, random};
use draw::{base36, same};

// A key's share of the table.
#[path = "pairs/share.rs"]
mod share;
pub use share::{Asker, reserve};

// The tokens of one leg and the stop token's rotation.
#[path = "pairs/legs.rs"]
mod legs;
pub use legs::{LEG_LIFE_MS, Leg, MAX_LEGS};

// A leg for a member of the net, by the node's key.
#[path = "pairs/member_leg.rs"]
mod member_leg;
pub use member_leg::NoLeg;

#[cfg(test)]
#[path = "pairs/tests.rs"]
mod tests;
