//! Tokens of one leg (podssh T-615): a connect token for each leg of a
//! session that a relay role carries, which one upgrade spends, so that a
//! token that a proxy logged from a request's headers is worth nothing after
//! it.
//!
//! A node gives each session that it lets in a seed of 32 random bytes in
//! its verdict, inside the channel, where an older end reads nothing past
//! the verdict's code. The session's tokens come from the seed, one for
//! each leg after the first, which the pair's connect token opens: so no
//! token crosses the wire before its own leg, and none is carried for the
//! next. The node registers the SHA-256 of [`WINDOW`] of them at its role,
//! over its socket, while the socket's `hello` offers it ([`OFFER`]); the
//! role tells the node which one an upgrade took, and the node registers the
//! window after it ([`Leases`]). The operator takes them in order
//! ([`Taker`]), and its legs open with them (podssh's `reverse::legs`).
//!
//! A node with a pair at each of several relays has a [`Scope`] for each one:
//! its tokens there bind the name of the scope, so that a token that one role
//! took is worth nothing at another, and each role has its own socket and its own
//! withdrawals.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard};

use hmac::{Hmac, KeyInit, Mac};
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use pod_core::entropy::{Entropy, OsEntropy};

/// The tokens of a session that its node keeps registered at once: one that
/// a leg possibly spent with no word to the node, and the next ones.
pub const WINDOW: u64 = 4;
/// How long a registration lives at the role: each token that an upgrade
/// takes, and each new socket of the node, registers the window again.
pub const LIFE_MS: u64 = 24 * 3600 * 1000;
/// The field of a role's `hello` that offers the tokens.
pub const OFFER: &str = "legTokens";
/// What a token's HMAC binds, before the leg's number. The label is the
/// protocol's, the same for each consumer.
const LABEL: &[u8] = b"podssh leg token, version 1";

/// The node's socket, for the text frames of its registrations: a caller
/// that holds a lock sends them, so the sink never waits.
pub type Frames = Arc<dyn Fn(String) + Send + Sync>;

/// The token of leg `index` (from 1) of the session of `seed`: 64 hex
/// digits, the HMAC-SHA256 of the leg's number under the seed.
pub fn token(seed: &[u8; 32], index: u64) -> Zeroizing<String> {
    token_at(seed, index, "")
}

/// [`token`] for the role of `scope`; the empty name is the one of a node with one
/// relay.
fn token_at(seed: &[u8; 32], index: u64, scope: &str) -> Zeroizing<String> {
    // HMAC takes a key of each length, so `new_from_slice` cannot fail.
    let mut mac = match Hmac::<Sha256>::new_from_slice(seed) {
        Ok(mac) => mac,
        Err(_) => <Hmac<Sha256> as KeyInit>::new(&Default::default()),
    };
    mac.update(LABEL);
    mac.update(&index.to_be_bytes());
    mac.update(scope.as_bytes());
    let bytes: [u8; 32] = mac.finalize().into_bytes().into();
    Zeroizing::new(hex(&bytes))
}

/// The SHA-256 of a token: what the role keeps, and what its frames name.
pub fn digest(token: &str) -> [u8; 32] {
    let mut out = [0u8; 32];
    out.copy_from_slice(&Sha256::digest(token.as_bytes()));
    out
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 64 hex digits as 32 bytes; `None` for anything else.
pub fn unhex(text: &str) -> Option<[u8; 32]> {
    if text.len() != 64 || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0u8; 32];
    for (i, byte) in out.iter_mut().enumerate() {
        *byte = u8::from_str_radix(&text[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

/// Whether the fields of a role's `hello` that the node does not model
/// offer the tokens: `"legTokens": true`, and nothing else
/// (`pod_session::answer`).
pub fn offered(extra: &serde_json::Map<String, serde_json::Value>) -> bool {
    pod_session::answer::offers(extra.get(OFFER))
}

/// The node's frame that registers `digest` until `expires_ms`, or, with an
/// end of 0, withdraws it.
pub fn frame(digest: &[u8; 32], expires_ms: u64) -> String {
    serde_json::json!({ "type": "token", "digest": hex(digest), "expires": expires_ms }).to_string()
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A node's tokens of one leg, for each session that it let in with a seed:
/// one for each node, shared by its roads, so that a session that came by
/// another road resumes on the pair's.
#[derive(Default)]
pub struct Leases {
    inner: Mutex<Inner>,
}

/// The session and the leg of each token that a role takes now, by its digest.
type Index = HashMap<[u8; 32], (u64, u64)>;

#[derive(Default)]
struct Inner {
    /// What each role holds, by the name of its [`Scope`]; the empty name is that
    /// of [`Leases::attach`].
    roles: HashMap<String, Role>,
    serial: u64,
    windows: HashMap<u64, Window>,
    by_digest: Index,
}

/// One role that registers the tokens.
#[derive(Default)]
struct Role {
    /// The newest [`Scope`] of the name.
    scope: u64,
    /// The node's socket there; none, and no seed is given for this role.
    frames: Option<Frames>,
    /// With no socket: the first leg of each window that the role can still hold.
    /// A session that came since has none there, so a role that never comes back
    /// costs no more than the sessions at its loss.
    held: HashMap<u64, u64>,
    /// With no socket: the tokens of the sessions of `held` that ended, which the
    /// next socket withdraws.
    owed: Vec<[u8; 32]>,
}

/// A session's seed, and the first leg of its window: the tokens of the legs
/// from `low` to `low + WINDOW - 1` are registered.
struct Window {
    seed: Zeroizing<[u8; 32]>,
    low: u64,
}

impl Window {
    fn digest(&self, scope: &str, leg: u64) -> [u8; 32] {
        digest(&token_at(&self.seed, leg, scope))
    }

    /// Register the window of `session` at the role of `scope`, with a new end.
    fn register(&self, scope: &str, frames: &Frames, session: u64, by_digest: &mut Index) {
        let ends = now_ms() + LIFE_MS;
        for leg in self.low..self.low + WINDOW {
            let digest = self.digest(scope, leg);
            by_digest.insert(digest, (session, leg));
            frames(frame(&digest, ends));
        }
    }
}

impl Inner {
    /// The node's socket to the role of `scope`, or `None` once it ended.
    fn attach(&mut self, scope: &str, frames: Option<Frames>) {
        let role = self.roles.entry(scope.to_owned()).or_default();
        let had = std::mem::replace(&mut role.frames, frames).is_some();
        let Some(frames) = &role.frames else {
            for (session, window) in self.windows.iter().filter(|_| had) {
                role.held.insert(*session, window.low);
                (window.low..window.low + WINDOW).for_each(|leg| {
                    self.by_digest.remove(&window.digest(scope, leg));
                });
            }
            return;
        };
        for digest in std::mem::take(&mut role.owed) {
            frames(frame(&digest, 0));
        }
        let held = std::mem::take(&mut role.held);
        for (session, window) in &self.windows {
            // The legs that an upgrade at another role passed meanwhile.
            let low = held.get(session).copied().unwrap_or(window.low);
            for leg in low..window.low.min(low + WINDOW) {
                frames(frame(&window.digest(scope, leg), 0));
            }
            window.register(scope, frames, *session, &mut self.by_digest);
        }
    }

    /// A new session with `window`, registered at each role with a socket. One
    /// that another binary `handed` over can be at the other roles too.
    fn insert(&mut self, window: Window, handed: bool) -> u64 {
        self.serial += 1;
        if handed {
            self.roles.entry(String::new()).or_default();
        }
        for (scope, role) in &mut self.roles {
            match &role.frames {
                Some(frames) => window.register(scope, frames, self.serial, &mut self.by_digest),
                None if handed => {
                    role.held.insert(self.serial, window.low);
                }
                None => {}
            }
        }
        self.windows.insert(self.serial, window);
        self.serial
    }
}

/// The place of a node's tokens at one of several relays, while the node has its
/// pair there. Make it before [`Leases::restore`], so that the tokens of a session that
/// was handed over are withdrawn there too. Its drop forgets what the role holds: the
/// pair is over, or each token ends by itself after [`LIFE_MS`].
pub struct Scope {
    leases: Arc<Leases>,
    name: String,
    serial: u64,
}

impl Scope {
    /// The node's socket to the role of this scope, as [`Leases::attach`]. A newer
    /// scope of the same name has the role alone.
    pub fn attach(&self, frames: Option<Frames>) {
        let mut inner = lock(&self.leases.inner);
        if inner.roles.get(&self.name).is_some_and(|role| role.scope == self.serial) {
            inner.attach(&self.name, frames);
        }
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        let mut inner = lock(&self.leases.inner);
        if inner.roles.get(&self.name).is_some_and(|role| role.scope == self.serial) {
            // The index loses the tokens of the role.
            inner.attach(&self.name, None);
            inner.roles.remove(&self.name);
        }
    }
}
/// The seed of one session's tokens, while the session lives: its end
/// withdraws them at the role.
pub struct Lease {
    leases: Arc<Leases>,
    session: u64,
    seed: Zeroizing<[u8; 32]>,
}

impl Lease {
    pub fn seed(&self) -> &[u8; 32] {
        &self.seed
    }

    /// The seed and the first leg of the window, for the binary that takes
    /// the node's place: the window leaves this node's leases with
    /// no withdrawal at the role, as the next binary registers it again on
    /// its own socket.
    pub fn hand_over(self) -> ([u8; 32], u64) {
        let mut guard = lock(&self.leases.inner);
        let inner = &mut *guard;
        let low = inner.windows.remove(&self.session).map_or(1, |window| window.low);
        inner.by_digest.retain(|_, (session, _)| *session != self.session);
        for role in inner.roles.values_mut() {
            role.held.remove(&self.session);
        }
        drop(guard);
        // Its drop finds no window, and withdraws nothing.
        (*self.seed, low)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.leases.withdraw(self.session);
    }
}

impl Leases {
    /// The socket of a node with one relay to a role that registers tokens, or
    /// `None` once it ended: each session's window is registered again on a new one,
    /// with a new end, as a role that restarted holds none; and the tokens of the
    /// sessions that ended meanwhile are withdrawn there.
    pub fn attach(&self, frames: Option<Frames>) {
        lock(&self.inner).attach("", frames);
    }

    /// The scope `name` of one of the relays of a node with several.
    pub fn scope(self: &Arc<Self>, name: &str) -> Scope {
        let mut inner = lock(&self.inner);
        inner.serial += 1;
        let serial = inner.serial;
        inner.attach(name, None);
        inner.roles.get_mut(name).unwrap().scope = serial;
        Scope { leases: self.clone(), name: name.to_owned(), serial }
    }

    /// A seed for a session that the node lets in, its window registered
    /// first; `None` with no socket to such a role, or no randomness.
    pub fn issue(self: &Arc<Self>) -> Option<Lease> {
        let mut seed = Zeroizing::new([0u8; 32]);
        OsEntropy.fill(&mut seed[..]).ok()?;
        let mut inner = lock(&self.inner);
        if inner.roles.values().all(|role| role.frames.is_none()) {
            return None;
        }
        let session = inner.insert(Window { seed: seed.clone(), low: 1 }, false);
        Some(Lease { leases: self.clone(), session, seed })
    }

    /// The seed and the window of a session that the binary before this one
    /// handed over: registered now on a socket that registers them,
    /// and on each socket after, as a session's of this binary is.
    pub fn restore(self: &Arc<Self>, seed: [u8; 32], low: u64) -> Lease {
        let seed = Zeroizing::new(seed);
        let session = lock(&self.inner).insert(Window { seed: seed.clone(), low: low.max(1) }, true);
        Lease { leases: self.clone(), session, seed }
    }

    /// The role took the token of `digest` (hex) for an upgrade: each token
    /// before it is one that no leg takes any more, and goes; the window
    /// after it is registered, with a new end, at each role with a socket.
    pub fn spent(&self, digest_hex: &str) {
        let Some(spent) = unhex(digest_hex) else { return };
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        let Some((session, index)) = inner.by_digest.remove(&spent) else { return };
        let Some(window) = inner.windows.get_mut(&session) else { return };
        let low = std::mem::replace(&mut window.low, index + 1);
        for (scope, role) in &inner.roles {
            let Some(frames) = &role.frames else { continue };
            for digest in (low..=index).map(|leg| window.digest(scope, leg)).filter(|digest| *digest != spent) {
                inner.by_digest.remove(&digest);
                frames(frame(&digest, 0));
            }
            window.register(scope, frames, session, &mut inner.by_digest);
        }
    }

    /// The session ended: its tokens go, at each role too, now or with the
    /// next socket there.
    fn withdraw(&self, session: u64) {
        let mut guard = lock(&self.inner);
        let inner = &mut *guard;
        let Some(window) = inner.windows.remove(&session) else { return };
        for (scope, role) in &mut inner.roles {
            match &role.frames {
                Some(frames) => {
                    for digest in (window.low..window.low + WINDOW).map(|leg| window.digest(scope, leg)) {
                        inner.by_digest.remove(&digest);
                        frames(frame(&digest, 0));
                    }
                }
                None => {
                    let held = role.held.remove(&session).into_iter().flat_map(|low| low..low + WINDOW);
                    role.owed.extend(held.map(|leg| window.digest(scope, leg)));
                }
            }
        }
    }
    /// How many sessions hold a seed.
    pub fn held(&self) -> usize {
        lock(&self.inner).windows.len()
    }
}

tokio::task_local! {
    /// The operator's tokens of the session that runs in this task.
    static TAKER: Arc<Taker>;
}

/// Run `session`, an operator's session over the relay's legs, with a taker
/// of its tokens of one leg: its channel gives the node's seed, and each leg
/// after the first takes the next token ([`current`]).
pub async fn during<F: Future>(session: F) -> F::Output {
    TAKER.scope(Arc::default(), session).await
}

/// The taker of the session that runs in this task, inside [`during`].
pub fn current() -> Option<Arc<Taker>> {
    TAKER.try_with(Arc::clone).ok()
}

/// An operator's tokens of one leg, from the seed that the node gave.
#[derive(Default)]
pub struct Taker {
    state: Mutex<Taking>,
}

#[derive(Default)]
struct Taking {
    seed: Option<Zeroizing<[u8; 32]>>,
    /// The leg that takes the next token.
    next: u64,
    /// The refusals of a token in a row, since the last one that a leg took.
    refused: u64,
}

/// The token of a leg: the session's own, with its number, or the pair's.
pub enum Pick {
    Leg(u64, Zeroizing<String>),
    Pair,
}

impl Taker {
    /// The seed of the node's verdict; the first one stays, as a session has
    /// one channel.
    pub fn give(&self, seed: [u8; 32]) {
        let mut state = lock(&self.state);
        if state.seed.is_none() {
            (state.seed, state.next) = (Some(Zeroizing::new(seed)), 1);
        }
    }

    /// Whether the node gave a seed.
    pub fn holds(&self) -> bool {
        lock(&self.state).seed.is_some()
    }

    /// The token of the next leg: the session's next one, until twice
    /// [`WINDOW`] refusals in a row, past which the node holds none that
    /// this end could reach; then the pair's.
    pub fn pick(&self) -> Pick {
        self.pick_at("")
    }

    /// [`Taker::pick`] for a leg at the role of the node's scope `name`
    /// ([`Leases::scope`]).
    pub fn pick_at(&self, name: &str) -> Pick {
        let state = lock(&self.state);
        match &state.seed {
            Some(seed) if state.refused < 2 * WINDOW => Pick::Leg(state.next, token_at(seed, state.next, name)),
            _ => Pick::Pair,
        }
    }

    /// The role took the token of leg `index`: the next leg takes the next.
    pub fn upgraded(&self, index: u64) {
        let mut state = lock(&self.state);
        if index == state.next {
            (state.next, state.refused) = (index + 1, 0);
        }
    }

    /// The role refused the token of leg `index` (403). Once, it possibly
    /// restarted, and the node registers it again: the next leg tries it
    /// again. A second time, a leg spent it with no word to the node, or it
    /// ended: the next leg takes the next one.
    pub fn refused(&self, index: u64) {
        let mut state = lock(&self.state);
        if index == state.next {
            state.refused += 1;
            if state.refused.is_multiple_of(2) {
                state.next += 1;
            }
        }
    }

    /// The token of leg `index`, for a check that the role refuses one
    /// that a leg took.
    pub fn token_at(&self, index: u64) -> Option<Zeroizing<String>> {
        lock(&self.state).seed.as_ref().map(|seed| token(seed, index))
    }
}

#[cfg(test)]
#[path = "legs_tests.rs"]
mod tests;
