#![cfg_attr(doctest, doc = include_str!("../README.md"))]

//! pod-session: the resumable layer, UDP in a stream, the link over a
//! WebSocket, and the rule that reads a peer's answer.
//!
//! The layer lets a session between two ends outlive its link to a relay.
//! It runs under SSH (or any byte stream), so it carries the stream's bytes
//! as they are. Each side numbers the bytes that it sends with 64-bit
//! offsets from 0 that never reset; the first link of a session sets its id
//! and a 256-bit secret, and after a loss the client proves the secret on a
//! new link through any road and relay host, and each side sends again from
//! the other's received offset. See [`record`] and section 5 of `docs/wire.md`
//! for the records and the handshake.
//!
//! The crate reads no environment variable and keeps no global state: the
//! consumer gives [`Settings`]. The far end sends notices to [`budget::Tell`].
//! Start with [`client::start`]. Pass the client to [`resume::run`] to
//! survive a lost link. Inspect [`client::Outcome`] even after startup
//! succeeds. A UDP failure can retain the stage of the resolver or host.
//!
//! - [`record`] and [`decode`]: the records, their encoding, and a decoder
//!   for a byte stream whose frames mean nothing;
//! - [`offset`]: the offsets of each direction: an overlap is dropped, and
//!   nothing after a gap is ever delivered;
//! - [`secret`]: the session id, the nonces, the secret and the proofs;
//! - [`handshake`]: the state machines of the client and the far end, and
//!   the sessions that a far end keeps;
//! - [`link`]: a session past its handshake, record by record, and
//!   [`replay`]: the bytes that it keeps until the peer acknowledges them;
//! - [`client`] and [`far`]: the two ends over tokio streams, [`pump`]: one
//!   link of a session, [`resume`]: the client's session across links,
//!   [`beside`]: a new link beside the one that carries it, before the
//!   relay's limits or when it went silent, and [`keep`]: the sessions that
//!   a far end keeps across links, charged against its [`budget`];
//! - [`early`]: the first bytes of a session, which go with its `OPEN`;
//! - [`profile`]: the settings under the [`pod_core::Profile`] of a road,
//!   from which each timeout comes;
//! - [`deadline`]: how long each end waits for a new link, and
//!   [`hearing`]: what the client heard from the far end, for a notice of
//!   its silence, with the round trip of the link that [`round_trip`]
//!   times, for a spare link; [`once`]: a session that ends with its
//!   link, at its client's ask; [`half_close`]: the end of one
//!   direction, `END`, where both sides name it;
//! - [`pace`]: the bytes in flight of a link as its path takes them, under the
//!   window of its road;
//! - [`shell`]: the record of a shell session that a reboot keeps, and the
//!   store of the records;
//! - [`sessions`]: the secrets and offsets that a far end keeps, by id;
//! - [`door`]: the word that the answers of a node's admission changed;
//! - [`pipe`]: a bounded pipe in memory between session layers;
//! - [`probe`]: a check of a link before `OPEN`;
//! - [`handover`]: a far end's sessions, with their targets, handed to the
//!   binary that takes its place, and taken there;
//! - [`held`]: one session held to a server that is not a relay, with its
//!   pings, its dials with jitter, its upgrade headers and its frames;
//! - [`udp`]: UDP over a byte stream, each datagram after its length, and
//!   at the far end a flow on a UDP socket; [`ws_link`]: a link over a
//!   WebSocket of `pod-ws`; [`answer`]: the members of a peer's JSON answer.
//!
//! The records, the offsets, the secrets, the handshakes, the link and the
//! replay buffer are sans-IO: bytes and records in, records and events out,
//! with no socket and no clock.

pub mod answer;
pub mod beside;
pub mod budget;
pub mod byte_limit;
pub mod cause;
pub mod client;
pub mod deadline;
pub mod decode;
pub mod door;
pub mod early;
mod failure;
pub mod far;
pub mod half_close;
pub mod handover;
pub mod handshake;
pub mod hearing;
pub mod held;
pub mod keep;
pub mod link;
pub mod offset;
pub mod once;
pub mod pace;
pub mod pipe;
pub mod probe;
pub mod profile;
pub mod pump;
pub mod race;
pub mod record;
pub mod replay;
pub mod resume;
pub mod round_trip;
pub mod secret;
pub mod sessions;
pub mod shell;
pub mod udp;
pub mod ws_link;

pub use decode::{DecodeError, Decoder};
pub use door::Door;
pub use handshake::{Ask, ClientHandshake, Established, FarHandshake, HandshakeError, Step};
pub use hearing::Hearing;
pub use link::{Event, Link, LinkError};
pub use offset::{Inbound, OffsetError, Outbound};
pub use pump::{Carry, End, Ended, GaveUp, GiveUp};
pub use record::{Acceptance, Hello, Opening, Record, RefuseCode, Role};
pub use replay::{NotKept, Replay};
pub use secret::{Entropy, NoRandom, Nonce, OsEntropy, Proof, Secret, SessionId};
pub use sessions::Sessions;

/// The features that this build offers: a side ignores a name that it does
/// not know, and uses a feature only when both sides named it.
pub const FEATURES: &[&str] = &["replay.v1", HEARTBEAT, "move.v1"];

/// Each end pings an idle link, and takes a link with nothing heard for
/// three intervals as dead.
pub const HEARTBEAT: &str = "heartbeat.v1";

/// The far end keeps a shell after its client leaves, for a later client
/// to join. Only a far end that keeps shells names it, never a
/// node, whose SSH server is another program.
pub const KEEP: &str = "keep.v1";

/// The features of `podssh ssh`, which can ask a far end to keep a shell,
/// and of a far end that keeps shells: those of [`FEATURES`], and [`KEEP`].
pub const SHELL_FEATURES: &[&str] = &["replay.v1", HEARTBEAT, "move.v1", KEEP];

/// The chunk of a slow link, for [`Settings::chunk`] and the chunks of the
/// layers above and below the session (`pod-e2e`, `pod-relay`): an SSH
/// packet of a slow path is 8 KiB (podssh's `pace::PACKET`), 66 ms at 1
/// Mbit/s, and a larger frame holds an echo behind it.
pub const SLOW_CHUNK: usize = 8 << 10;

/// What one end of the layer offers and keeps.
#[derive(Debug, Clone, Copy)]
pub struct Settings {
    /// The feature names that this end gives in its first record.
    pub features: &'static [&'static str],
    /// The capacity of the replay buffer in each direction.
    pub replay_capacity: usize,
    /// The most bytes of the peer that this end holds for an application that takes
    /// them slowly; it then reads the link no more. More than the window of each
    /// peer: its acknowledgements wait behind the bytes. 0: two times
    /// [`replay::MAX_CAPACITY`] and some more.
    pub hold: usize,
    /// The most bytes of records that one link carries with no
    /// acknowledgement, the head of each record counted, when fewer than the
    /// buffer's capacity: on the pair's road, under what the
    /// relay holds for a slow receiver. `None`: the buffer alone.
    /// Each link takes it from the settings of its own road, so a session
    /// that resumes on another road takes that road's.
    pub window: Option<usize>,
    /// The window of a link on the pair's road ([`Settings::on_the_pair`]):
    /// under what the relay holds for a slow receiver. The default
    /// [`replay::PAIR_WINDOW`] is for the relay of podssh's contract (1 MiB);
    /// [`replay::pair_window`] gives the one of a relay that publishes what
    /// it holds.
    pub pair_window: usize,
    /// Whether the bytes in flight of a link follow its path ([`pace`]) under
    /// a window of the pair's road that is larger than
    /// [`replay::PAIR_WINDOW`]; `false` keeps the whole window in flight. A
    /// smaller window, the caller's own window and another road follow
    /// nothing ([`Settings::follows_path`]).
    pub paced: bool,
    /// The number that the caller gives the relay of a far end's links: two
    /// links with the same one go over the same relay, and the second one of a
    /// move goes on with the pace of the first ([`pace`]). 0: not known. A
    /// client's links have it from [`resume::Next::SameRelay`].
    pub road: u64,
    /// How long after a loss the session waits for a new link: a
    /// far end keeps a lost session this long, and names it in its
    /// `GREETING`; a client waits this long when the far end names none
    /// (podssh T-306, [`deadline`]).
    pub resume_deadline: std::time::Duration,
    /// A client's own deadline, which its user set: it only
    /// shortens what the far end keeps. `None` waits as long as the far end
    /// keeps the session.
    pub client_deadline: Option<std::time::Duration>,
    /// The wall clock, which a client reads to say how long it was away
    /// when the far end forgot its session; a test gives its own.
    pub wall_clock: fn() -> std::time::SystemTime,
    /// The most bytes of the application in one `DATA` record:
    /// [`pump::CHUNK`], or [`SLOW_CHUNK`] on a slow link. A record reaches
    /// the far end's application whole, so on a link of 1 Mbit/s a key's
    /// echo at the start of a record of 32 KiB waits 262 ms for the rest of
    /// it, and 66 ms in one of 8 KiB (PodUtils/podssh#369). The decoder takes
    /// records of `MAX_DATA` bytes from either; 0 is [`pump::CHUNK`].
    pub chunk: usize,
    /// The bytes of one link, both ways, after which the client moves the
    /// session to a new link: under the relay's cap of a session. 0 is no
    /// move for bytes, for a relay with no cap.
    pub move_bytes: u64,
    /// The age of one link after which the client moves the session: under
    /// the relay's limit of the age of a session.
    pub move_age: std::time::Duration,
    /// Whether the client opens a spare link beside a link that went
    /// silent, so that a new address of the client resumes the session in
    /// seconds: off here, on in podssh's commands.
    pub spare_links: bool,
    /// Whether the client carries the session across links. `false`
    /// is `--no-resume`: the client asks the far end, in its `OPEN`,
    /// to end the session with its link, and carries it on that link alone
    /// ([`once`]). A far end reads its client's ask, never this.
    pub resumes: bool,
    /// Whether a client asks, in its `OPEN`, for the end of one direction
    /// (`end.v1`, [`half_close`], podssh T-632): its application ends its bytes and
    /// reads on, as a pipe's input ends before its reply. A far end names it
    /// in each `GREETING`, and reads its client's ask, never this.
    pub half_close: bool,
    /// A `PING` goes out on a link of the heartbeat when this side sent
    /// nothing for this long: [`pump::PING_EVERY`] by default.
    pub ping_every: std::time::Duration,
    /// A link of the heartbeat that carried nothing from the far end for
    /// this long is dead, and a resume replaces it: [`pump::DEAD_AFTER`] by
    /// default. Longer than `ping_every`, and than the longest outage of the
    /// road ([`Settings::for_profile`]).
    pub dead_after: std::time::Duration,
    /// Whether this end names `heartbeat.v1`. `false` while a relay's
    /// liveness offer holds: the relay's own pings find a dead link, and a
    /// `PING` of the layer on an idle link keeps a relay that sleeps between
    /// frames awake. One side that leaves it out ends the heartbeat of both.
    pub heartbeat: bool,
    /// Whether a client needs the layer: with it, a far end that offers no
    /// layer is [`client::ClientError::NoLayer`], not a plain client, so a
    /// caller that needs the resume does not run without it. A far end
    /// reads this never.
    pub require_layer: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            features: FEATURES,
            replay_capacity: replay::DEFAULT_CAPACITY,
            hold: 0,
            window: None,
            pair_window: replay::PAIR_WINDOW,
            paced: true,
            road: 0,
            resume_deadline: resume::RESUME_DEADLINE,
            client_deadline: None,
            wall_clock: std::time::SystemTime::now,
            chunk: pump::CHUNK,
            move_bytes: resume::MOVE_BYTES,
            move_age: resume::MOVE_AGE,
            spare_links: false,
            resumes: true,
            half_close: false,
            ping_every: pump::PING_EVERY,
            dead_after: pump::DEAD_AFTER,
            heartbeat: true,
            require_layer: false,
        }
    }
}

impl Settings {
    /// These settings on the pair's road: each link carries
    /// [`Settings::pair_window`] at most with no acknowledgement, under the
    /// relay's bound for a slow receiver.
    pub fn on_the_pair(self) -> Settings {
        Settings { window: Some(self.pair_window), ..self }
    }

    /// These settings with `window` as the window of the pair's road, for a
    /// client on that road: its replay buffer is as large as the window at
    /// least. A client carries one session, so the buffer is of that one
    /// alone. A far end keeps its capacity, which its budget counts for each
    /// session, and lends the rest ([`keep`]).
    pub fn with_pair_window(self, window: usize) -> Settings {
        let replay_capacity = self.replay_capacity.max(window);
        Settings { pair_window: window, replay_capacity, ..self }.on_the_pair()
    }

    /// Whether the window is the caller's own, not the one of the pair's road
    /// ([`Settings::on_the_pair`]): what a relay publishes then changes
    /// nothing.
    pub fn has_own_window(&self) -> bool {
        self.window.is_some_and(|window| window != self.pair_window)
    }

    /// Whether the window of a link is the most, and the bytes in flight follow
    /// the path under it ([`Settings::paced`]).
    pub fn follows_path(&self) -> bool {
        self.paced && self.window.is_some() && self.pair_window > replay::PAIR_WINDOW
    }

    /// These settings on a road with no relay of the contract between the
    /// ends (iroh, DERP, a quick tunnel): the replay buffer alone bounds the
    /// bytes in flight.
    pub fn off_the_pair(self) -> Settings {
        Settings { window: None, ..self }
    }

    /// The feature names that this end gives: [`Settings::features`], with
    /// no `heartbeat.v1` when [`Settings::heartbeat`] is off.
    pub fn names(&self) -> Vec<&'static str> {
        self.features.iter().copied().filter(|name| self.heartbeat || *name != HEARTBEAT).collect()
    }

    /// The heartbeat of each link: [`Settings::ping_every`] and
    /// [`Settings::dead_after`].
    pub fn beat(&self) -> pump::Beat {
        pump::Beat { ping_every: self.ping_every, dead_after: self.dead_after }
    }

    /// These settings with no heartbeat: for a link of a relay whose
    /// liveness offer holds.
    pub fn quiet(self) -> Settings {
        Settings { heartbeat: false, ..self }
    }

    /// What the window can use past the capacity of the replay buffer, which
    /// a far end lends while its budget has room.
    pub(crate) fn wanted(&self) -> usize {
        self.window.map_or(0, |window| window.saturating_sub(self.replay_capacity))
    }

    /// The state of a new session: a replay buffer and acknowledgements when
    /// both sides named `replay.v1`, else neither, since a peer that does not
    /// acknowledge would fill the buffer and stop the session; a heartbeat
    /// when both named `heartbeat.v1`, since a peer that does not answer a
    /// `PING` would look dead.
    pub fn link(&self, established: &Established) -> Link {
        let named = |feature: &str| established.features.iter().any(|name| name == feature);
        let mut link = Link::new(established.received, established.peer_received);
        if named("replay.v1") {
            link = link.with_replay(self.replay_capacity);
            link.want(self.wanted());
        }
        if named(HEARTBEAT) {
            link = link.with_heartbeat();
        }
        // A move resends from the far end's offset: it needs the buffer.
        if named("move.v1") && named("replay.v1") {
            link = link.with_moves();
        }
        // The client asked, and the far end knows the ask.
        if named(once::ONCE) {
            link = link.with_once();
        }
        // Each side's end of its bytes is `END`, and the session goes on for
        // the other's.
        if named(half_close::END) {
            link = link.with_ends();
        }
        link
    }
}
