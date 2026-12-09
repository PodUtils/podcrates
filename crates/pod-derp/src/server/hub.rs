//! The state of a DERP server, sans-IO: the clients that are up, one for
//! each key; where a packet goes; the frames of the handshake; and the rate
//! of the lines of a refused key. A client's queue is the caller's type
//! `Q` (the road on tokio gives a channel's sender), and the caller gives
//! each time, so this state reads no clock and does no I/O.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use crate::frame::{self, KEY, MAGIC, MAX_PACKET, NONCE, kind};
use crate::key::{Key, Secret};

/// The packets that wait for one receiver: iroh-relay's depth. A packet
/// past them is dropped: WireGuard and the TCP inside it send again. derper
/// keeps 32: a burst of one TCP segment of 64 KiB inside WireGuard (about
/// 45 packets) overflows that while the writer drains, and each loss
/// stalls the TCP stream inside.
pub const QUEUE: usize = 512;
/// The most bytes that wait for one receiver: four such bursts, also of
/// DERP's largest packets.
pub const QUEUE_BYTES: usize = 256 * 1024;
/// A refused key is said at most this often; the refusals between are
/// counted, and said with the next line.
pub const SAID_EVERY: Duration = Duration::from_secs(600);
/// The most refused keys that the rate holds; past it, the oldest go.
pub const SAID_MOST: usize = 4096;
/// What the server says of itself in its info.
pub const SERVER_INFO: &[u8] = br#"{"version":2}"#;

/// The clients that are up, and the refused keys that were said.
pub struct Hub<Q> {
    clients: HashMap<Key, (u64, Q)>,
    next: u64,
    said: HashMap<Key, (Instant, u64)>,
}

impl<Q> Default for Hub<Q> {
    fn default() -> Hub<Q> {
        Hub { clients: HashMap::new(), next: 0, said: HashMap::new() }
    }
}

impl<Q> Hub<Q> {
    pub fn new() -> Hub<Q> {
        Hub::default()
    }

    /// `key` up on a new connection with `queue`: its number, and the queue
    /// of an older connection of the same key, which the caller ends, as
    /// derper keeps the newest.
    pub fn join(&mut self, key: Key, queue: Q) -> (u64, Option<Q>) {
        let id = self.next;
        self.next += 1;
        let older = self.clients.insert(key, (id, queue)).map(|(_, q)| q);
        (id, older)
    }

    /// The connection `id` of `key` ended: its entry goes, unless a newer
    /// connection took the key. `true` when it went.
    pub fn leave(&mut self, key: &Key, id: u64) -> bool {
        if self.clients.get(key).is_some_and(|(at, _)| *at == id) {
            self.clients.remove(key);
            return true;
        }
        false
    }

    /// Whether the connection `id` of `key` is the one up.
    pub fn is_up(&self, key: &Key, id: u64) -> bool {
        self.clients.get(key).is_some_and(|(at, _)| *at == id)
    }

    /// The clients that are up.
    pub fn len(&self) -> usize {
        self.clients.len()
    }

    pub fn is_empty(&self) -> bool {
        self.clients.is_empty()
    }

    /// The body of a SendPacket of `from`: the queue of the key that it
    /// names, and the RecvPacket that names `from`. `Err` for a body too
    /// short to name a key or a packet past DERP's largest, and for a key
    /// that is not up: each is dropped.
    pub fn route(&self, from: &Key, body: &[u8]) -> Result<(&Q, Vec<u8>), Unrouted> {
        if body.len() < KEY || body.len() - KEY > MAX_PACKET {
            return Err(Unrouted::Malformed);
        }
        let mut to = [0u8; KEY];
        to.copy_from_slice(&body[..KEY]);
        let (_, queue) = self.clients.get(&Key(to)).ok_or(Unrouted::NoPeer)?;
        Ok((queue, frame::encode(kind::RECV_PACKET, &[&from.0[..], &body[KEY..]])))
    }

    /// Whether the refusal of `key` at `now` is to say: `Some` with the
    /// refusals not said since its last line, at most once in
    /// [`SAID_EVERY`]; a key that floods the log says one line in ten
    /// minutes.
    pub fn to_say(&mut self, key: &Key, now: Instant) -> Option<u64> {
        let fresh = |at: Instant| now.saturating_duration_since(at) < SAID_EVERY;
        if self.said.len() >= SAID_MOST && !self.said.contains_key(key) {
            self.said.retain(|_, (at, _)| fresh(*at));
            if self.said.len() >= SAID_MOST {
                self.said.clear();
            }
        }
        match self.said.get_mut(key) {
            Some((at, quiet)) if fresh(*at) => {
                *quiet += 1;
                None
            }
            Some((at, quiet)) => {
                *at = now;
                Some(std::mem::take(quiet))
            }
            None => {
                self.said.insert(*key, (now, 0));
                Some(0)
            }
        }
    }
}

/// Why [`Hub::route`] found no queue for a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unrouted {
    /// A body too short to name a key, or a packet past DERP's largest.
    Malformed,
    /// A key with no connection here.
    NoPeer,
}

/// The counts of a server's links and packets since its start, as derper's
/// `/debug/vars` keeps them: each packet that a client sends reaches its
/// peer's queue, or is dropped for one of the reasons here.
#[derive(Debug, Default)]
pub struct Counts {
    /// Links that passed the handshake and the list.
    pub accepted: AtomicU64,
    /// Handshakes of a key that the list does not admit.
    pub refused: AtomicU64,
    /// Packets that reached a peer's queue.
    pub forwarded: AtomicU64,
    /// The bytes of those packets, with no header.
    pub forwarded_bytes: AtomicU64,
    /// Packets to a key with no link here.
    pub dropped_no_peer: AtomicU64,
    /// Packets to a peer whose queue was full, as derper drops them.
    pub dropped_queue_full: AtomicU64,
    /// Packets whose write to the peer failed or timed out: its link ends.
    pub dropped_write: AtomicU64,
}

/// `n` more of `counter`.
pub fn add(counter: &AtomicU64, n: u64) {
    counter.fetch_add(n, Ordering::Relaxed);
}

/// The server's first frame: the magic and its key.
pub fn server_key_frame(public: &Key) -> Vec<u8> {
    frame::encode(kind::SERVER_KEY, &[&MAGIC[..], &public.0[..]])
}

/// The key of a client's info (the body of its first frame), once its box
/// opens with `secret`: a box that does not open was not sealed by the key
/// that it names.
pub fn client_key(secret: &Secret, body: &[u8]) -> Result<Key, String> {
    if body.len() < KEY + NONCE + 16 {
        return Err(format!("a client's info of {} bytes, too short", body.len()));
    }
    let mut raw = [0u8; KEY];
    raw.copy_from_slice(&body[..KEY]);
    let key = Key(raw);
    secret.open(&key, &body[KEY..])?;
    Ok(key)
}

/// The server's info, sealed to `to` under `nonce`.
pub fn server_info_frame(secret: &Secret, to: &Key, nonce: [u8; NONCE]) -> Vec<u8> {
    frame::encode(kind::SERVER_INFO, &[&secret.seal(to, SERVER_INFO, nonce)])
}

/// DERP's restart frame of a planned stop: when to connect again, and how
/// long to try (`pod_relay_core::stop::derp`), each in milliseconds.
pub fn restarting_frame() -> Vec<u8> {
    use pod_relay_core::stop::derp::{RECONNECT_MS, TRY_MS};
    frame::encode(kind::RESTARTING, &[&RECONNECT_MS.to_be_bytes()[..], &TRY_MS.to_be_bytes()[..]])
}

/// What a frame of a client asks of the server, after the handshake.
#[derive(Debug, PartialEq, Eq)]
pub enum Asked<'a> {
    /// A packet for another key: the body of a SendPacket.
    Send(&'a [u8]),
    /// A ping, which the server answers with this pong.
    Pong(Vec<u8>),
    /// NotePreferred, WatchConns, a frame of a mesh or a later version:
    /// nothing here.
    Nothing,
}

/// What the frame `t` with `body` of a client asks.
pub fn asked(t: u8, body: &[u8]) -> Asked<'_> {
    match t {
        kind::SEND_PACKET => Asked::Send(body),
        kind::PING if body.len() >= 8 => Asked::Pong(frame::encode(kind::PONG, &[&body[..8]])),
        _ => Asked::Nothing,
    }
}

#[cfg(test)]
#[path = "hub_tests.rs"]
mod tests;
