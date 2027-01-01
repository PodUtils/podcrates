//! A session past its handshake, record by record: `DATA` both ways, and
//! `ACK`, `PING`, `PONG`, `REFUSE`, `CLOSE` and `END`. Sans-IO: records in,
//! events and records out. The state outlives a link: its offsets and its replay
//! buffer carry the session onto the next link.

use std::fmt;

use super::decode::DecodeError;
use super::offset::{Inbound, OffsetError, Outbound};
use super::record::{MAX_DATA, Record, RefuseCode};
use super::replay::{Full, NotKept, Replay};

mod buffer;
// The records in flight, whose heads the window counts.
mod flight;
use flight::Flight;
pub use flight::HEAD;
mod head;
// The state as values, for a handover.
mod parts;
pub use parts::{LinkParts, ReplayParts};

/// A receiver acknowledges at least each this many bytes.
pub const ACK_EVERY: u64 = 64 * 1024;

/// The bytes of records, their heads counted, that reach the application
/// before an `ACK` goes out at once, on a link of a road with `window`:
/// [`ACK_EVERY`], or half the window where that is less. Both ends of a
/// road take its window, so a sender whose window is under 64 KiB gets an
/// `ACK` before it waits, not after the 200 ms of the delay (T-1452).
pub fn ack_every(window: Option<usize>) -> u64 {
    window.map_or(ACK_EVERY, |window| ((window / 2).max(1) as u64).min(ACK_EVERY))
}

/// What a record from the peer gives.
#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    /// New bytes of the session, in order.
    Deliver(Vec<u8>),
    /// Send this record back (a `PONG`).
    Reply(Record),
    /// The peer ended the session, with its reason.
    Closed(String),
    /// The peer retired this link: the session goes on over another one.
    Retired,
    /// The peer's bytes ended (`END`, podssh T-632): the application's write side is
    /// shut once it has each byte before the end. `closes` when this side's
    /// own `END` went out before: its `CLOSE` is due now.
    Ended { closes: bool },
    /// Nothing for the application: an old `DATA`, an `ACK`, a `PONG`.
    Nothing,
}

/// Why a link can carry the session no further. Each but `Refused` ends the
/// link only: a resume can carry the session on a new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// Bytes that are not records of the layer.
    Decode(DecodeError),
    /// An offset that the session cannot take, a gap first of all.
    Offset(OffsetError),
    /// A record of the handshake on a link past it.
    Unexpected(&'static str),
    /// The peer refused the session, with its code and its reason.
    Refused { code: RefuseCode, reason: String },
    /// Bytes past the room of the replay buffer: the writer did not wait.
    Full(Full),
    /// An `END` that the session cannot take, or bytes after one.
    End(&'static str),
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LinkError::Decode(e) => write!(f, "the link carried {e}"),
            LinkError::Offset(e) => e.fmt(f),
            LinkError::Unexpected(what) => write!(f, "{what} after the handshake"),
            LinkError::Refused { code, reason } if reason.is_empty() => {
                write!(f, "the far end refused the session ({code})")
            }
            LinkError::Refused { code, reason } => {
                write!(f, "the far end refused the session ({code}): {}", pod_core::text::one_line(reason))
            }
            LinkError::Full(e) => e.fmt(f),
            LinkError::End(what) => f.write_str(what),
        }
    }
}

impl std::error::Error for LinkError {}

impl From<DecodeError> for LinkError {
    fn from(e: DecodeError) -> Self {
        LinkError::Decode(e)
    }
}

impl From<OffsetError> for LinkError {
    fn from(e: OffsetError) -> Self {
        LinkError::Offset(e)
    }
}

/// The offsets of a session, and its replay buffer when the peer
/// acknowledges. After an error the link takes no record, so nothing after a
/// gap is ever delivered; [`Link::resume`] starts the next link.
#[derive(Debug)]
pub struct Link {
    inbound: Inbound,
    outbound: Outbound,
    replay: Option<Replay>,
    /// The records sent and not acknowledged, with a replay buffer.
    flight: Flight,
    /// Whether to acknowledge: the peer keeps a replay buffer.
    acks: bool,
    /// The offset of the last acknowledgement sent.
    acked: u64,
    /// The heads of the `DATA` records with new bytes since the last
    /// acknowledgement: a sender's window counts them (T-1450).
    heads: u64,
    /// Bytes received and not yet written to the application, as the pump
    /// says them: an acknowledgement covers the bytes written, so that the
    /// peer's replay window bounds what this side holds while the link is
    /// read on. A caller that writes each byte as it comes says none.
    held: u64,
    /// Whether each end pings when idle: both named `heartbeat.v1`.
    heartbeat: bool,
    /// Whether the client moves the session to a new link before the
    /// relay's limits: both named `move.v1`.
    moves: bool,
    /// Whether the session ends with its link: its client asked, and the far
    /// end knows the ask.
    once: bool,
    /// Whether each side ends its own bytes with `END`, and the session goes
    /// on for the other's: both named `end.v1`.
    ends: bool,
    /// Whether this side's `END` went out: its application ended its bytes.
    end_sent: bool,
    /// The reason, when this side's application failed to read or write: its
    /// end is the whole session's, with `CLOSE` and this reason, never `END`.
    app_failed: Option<String>,
    /// Whether the peer's `END` came: none of its bytes follow it.
    peer_ended: bool,
    /// A record came that the client of a new session sends after its `ACCEPT`.
    opened: bool,
    /// The first bytes of the peer came with its `OPEN`.
    early: bool,
    failed: Option<LinkError>,
}

impl Link {
    /// A link whose side has each byte below `received` and sends from
    /// `send_from` (0 and 0 for a new session), with no replay buffer and no
    /// acknowledgement.
    pub fn new(received: u64, send_from: u64) -> Link {
        Link {
            inbound: Inbound::new(received),
            outbound: Outbound::new(send_from),
            replay: None,
            flight: Flight::default(),
            acks: false,
            acked: received,
            heads: 0,
            held: 0,
            heartbeat: false,
            moves: false,
            once: false,
            ends: false,
            end_sent: false,
            app_failed: None,
            peer_ended: false,
            opened: false,
            early: false,
            failed: None,
        }
    }

    /// Send a `PING` when idle, and take a link that carries nothing for
    /// three intervals as dead: both sides named `heartbeat.v1`.
    pub fn with_heartbeat(mut self) -> Link {
        self.heartbeat = true;
        self
    }

    /// Whether the link pings when idle.
    pub fn heartbeat(&self) -> bool {
        self.heartbeat
    }

    /// Move the session to a new link before the relay's limits, and retire
    /// the old one: both sides named `move.v1`.
    pub fn with_moves(mut self) -> Link {
        self.moves = true;
        self
    }

    /// Whether the session moves before the relay's limits.
    pub fn moves(&self) -> bool {
        self.moves
    }

    /// End the session with its link, whatever the end: both sides
    /// named `once.v1`.
    pub fn with_once(mut self) -> Link {
        self.once = true;
        self
    }

    /// Whether the session ends with its link.
    pub fn once(&self) -> bool {
        self.once
    }

    /// Each side ends its own bytes with `END`, and the session goes on until
    /// both did: both sides named `end.v1`.
    pub fn with_ends(mut self) -> Link {
        self.ends = true;
        self
    }

    /// Whether each side ends its own bytes with `END`.
    pub fn ends(&self) -> bool {
        self.ends
    }

    /// Whether the peer's `END` came: its bytes are over.
    pub fn peer_ended(&self) -> bool {
        self.peer_ended
    }

    /// This side's application failed to read or write, for `reason`
    /// ([`crate::cause`]): its end ends the whole session with `CLOSE` that
    /// carries the reason, as an application that is gone takes nothing
    /// more of the peer's. The first reason stays.
    pub fn app_failed(&mut self, reason: String) {
        self.app_failed.get_or_insert(reason);
    }

    /// The reason of this side's `CLOSE`: empty for a clean end.
    pub fn close_reason(&self) -> String {
        self.app_failed.clone().unwrap_or_default()
    }

    /// Whether an end of this side's bytes ends the session with `CLOSE`: the
    /// sides do not both name `end.v1`, the peer's own `END` came, or the
    /// application failed to read.
    pub fn closes_at_end(&self) -> bool {
        !self.ends || self.peer_ended || self.app_failed.is_some()
    }

    /// The record that follows this side's last byte once its application
    /// ended them: `END`, with the offset after that byte, where the session
    /// goes on for the peer's bytes; `None` where `CLOSE` ends the session
    /// ([`Link::closes_at_end`]). Each link of the session sends it again,
    /// as the peer may not have had it, and the peer takes it once.
    pub fn end(&mut self) -> Option<Record> {
        if self.closes_at_end() {
            return None;
        }
        self.end_sent = true;
        Some(Record::End { offset: self.outbound.sent() })
    }

    /// Whether each side acknowledges the other's bytes: both named
    /// `replay.v1`.
    pub fn acknowledges(&self) -> bool {
        self.acks
    }

    /// Keep each byte sent until the peer acknowledges it, `capacity` bytes
    /// at most, and acknowledge the peer's bytes in turn: both sides named
    /// `replay.v1`.
    pub fn with_replay(mut self, capacity: usize) -> Link {
        self.replay = Some(Replay::new(self.outbound.sent(), capacity));
        self.acks = true;
        self
    }

    pub fn received(&self) -> u64 {
        self.inbound.received()
    }

    /// The offset up to which the application has each byte: what an
    /// acknowledgement says.
    fn delivered(&self) -> u64 {
        self.inbound.received() - self.held
    }

    /// `n` bytes received are held, not yet written to the application.
    pub fn holding(&mut self, n: u64) {
        self.held = n.min(self.inbound.received());
    }

    /// The bytes received and held, not yet written to the application.
    pub fn held(&self) -> u64 {
        self.held
    }

    pub fn sent(&self) -> u64 {
        self.outbound.sent()
    }

    /// The highest offset that the peer acknowledged.
    pub fn acknowledged(&self) -> u64 {
        self.outbound.acknowledged()
    }

    /// The bytes that the replay buffer keeps, 0 with none.
    pub fn kept(&self) -> usize {
        self.replay.as_ref().map_or(0, Replay::kept)
    }

    /// How many bytes the application may send now: the room of the replay
    /// buffer, and no limit with none.
    pub fn room(&self) -> usize {
        self.replay.as_ref().map_or(usize::MAX, Replay::room)
    }

    /// The error that ended the link, if one did.
    pub fn failed(&self) -> Option<&LinkError> {
        self.failed.as_ref()
    }

    /// Take a record from the peer.
    pub fn on_record(&mut self, record: Record) -> Result<Event, LinkError> {
        if let Some(failed) = &self.failed {
            return Err(failed.clone());
        }
        self.opened |= !(self.early && matches!(record, Record::Data { offset: 0, .. }));
        let event = self.event(record);
        if let Err(e) = &event {
            self.failed = Some(e.clone());
        }
        event
    }

    /// Mark the link as ended by an error found outside it (the decoder's).
    pub fn fail(&mut self, error: LinkError) -> LinkError {
        self.failed.get_or_insert(error).clone()
    }

    fn event(&mut self, record: Record) -> Result<Event, LinkError> {
        match record {
            Record::Data { offset, mut bytes } => {
                // A byte past the peer's end: never delivered.
                if self.peer_ended && offset.saturating_add(bytes.len() as u64) > self.inbound.received() {
                    return Err(LinkError::End("DATA after the peer's END"));
                }
                let fresh = self.inbound.accept(offset, &bytes)?.len();
                if fresh == 0 {
                    return Ok(Event::Nothing);
                }
                bytes.drain(..bytes.len() - fresh);
                self.heads += HEAD as u64;
                Ok(Event::Deliver(bytes))
            }
            Record::Ack { offset } | Record::Pong { offset, .. } => {
                self.acknowledged_to(offset)?;
                Ok(Event::Nothing)
            }
            Record::Ping { value } => {
                // A `PONG` acknowledges too, the bytes written.
                let offset = self.delivered().max(self.acked);
                self.acked = offset;
                self.heads = 0;
                Ok(Event::Reply(Record::Pong { value, offset }))
            }
            Record::Close { reason } => Ok(Event::Closed(reason)),
            Record::Retire => Ok(Event::Retired),
            Record::End { offset } => self.peer_end(offset),
            Record::Refuse { code, reason } => Err(LinkError::Refused { code, reason }),
            other => Err(LinkError::Unexpected(other.name())),
        }
    }

    /// The peer's `END` at `offset`, after each of its bytes: the received
    /// offset. One past it is a gap; one below it, bytes after the end. A
    /// second `END`, which a resume sends again, is nothing.
    fn peer_end(&mut self, offset: u64) -> Result<Event, LinkError> {
        if !self.ends {
            return Err(LinkError::End("an END, which this side did not ask for"));
        }
        let received = self.inbound.received();
        if offset > received {
            return Err(OffsetError::Gap { expected: received, got: offset }.into());
        }
        if offset < received {
            return Err(LinkError::End("an END below bytes that came before it"));
        }
        if self.peer_ended {
            return Ok(Event::Nothing);
        }
        self.peer_ended = true;
        Ok(Event::Ended { closes: self.end_sent })
    }

    fn acknowledged_to(&mut self, offset: u64) -> Result<(), LinkError> {
        self.outbound.acknowledge(offset)?;
        if let Some(replay) = &mut self.replay {
            replay.release(offset)?;
        }
        self.flight.acknowledged(offset);
        Ok(())
    }

    /// Append `DATA` records for `bytes` to `out`, each of [`MAX_DATA`]
    /// bytes at most, and keep the bytes for a resume. More bytes than
    /// [`Link::room`] are refused, and nothing is sent.
    pub fn send(&mut self, bytes: &[u8], out: &mut Vec<u8>) -> Result<(), LinkError> {
        if let Some(failed) = &self.failed {
            return Err(failed.clone());
        }
        if let Some(replay) = &mut self.replay {
            replay.keep(bytes).map_err(LinkError::Full)?;
        }
        for chunk in bytes.chunks(MAX_DATA) {
            let offset = self.outbound.take(chunk.len())?;
            // `DATA` of up to MAX_DATA bytes always fits the table, so the
            // encoder cannot refuse it.
            push_data(out, offset, chunk);
            if self.replay.is_some() {
                self.flight.sent(offset + chunk.len() as u64);
            }
        }
        Ok(())
    }

    /// Whether [`ACK_EVERY`] bytes or more reached the application since
    /// the last acknowledgement: one goes out at once.
    pub fn ack_due(&self) -> bool {
        self.ack_due_within(None)
    }

    /// Whether [`ack_every`] of `window` bytes of records reached the
    /// application since the last acknowledgement, their heads counted: one
    /// goes out at once.
    pub fn ack_due_within(&self, window: Option<usize>) -> bool {
        let fresh = self.delivered().saturating_sub(self.acked);
        self.acks && fresh > 0 && fresh.saturating_add(self.heads) >= ack_every(window)
    }

    /// Whether bytes reached the application that are not acknowledged yet:
    /// one goes out after a short wait (the pump's 200 ms).
    pub fn ack_pending(&self) -> bool {
        self.acks && self.delivered() > self.acked
    }

    /// The `PONG` of the `PING` of `value` on a link that acknowledges no
    /// new byte: the last offset acknowledged.
    pub fn pong_held(&self, value: u64) -> Record {
        Record::Pong { value, offset: self.acked }
    }

    /// An `ACK` of each byte written to the application so far.
    pub fn ack(&mut self) -> Record {
        self.acked = self.delivered().max(self.acked);
        self.heads = 0;
        Record::Ack { offset: self.acked }
    }

    /// Carry the session onto a new link, from `peer_received`, the offset
    /// that the peer's handshake gave: the peer has each byte below it, and
    /// the bytes from it on go out again as `DATA` records appended to
    /// `out`. Their count is the result. An offset that this side no longer
    /// keeps, or never sent, is refused: never a silent gap.
    pub fn resume(&mut self, peer_received: u64, out: &mut Vec<u8>) -> Result<u64, NotKept> {
        let end = self.resume_range(peer_received)?;
        if self.acknowledged_to(peer_received).is_err() {
            return Err(NotKept { asked: peer_received, start: self.acknowledged(), end });
        }
        let mut again = 0u64;
        if let Some(replay) = &self.replay {
            self.flight.again(peer_received, end);
            let (a, b) = replay.since(peer_received)?;
            let mut offset = peer_received;
            for chunk in a.chunks(MAX_DATA).chain(b.chunks(MAX_DATA)) {
                push_data(out, offset, chunk);
                offset += chunk.len() as u64;
                again += chunk.len() as u64;
            }
        }
        // The handshake told the peer this side's received offset: an
        // acknowledgement in effect.
        self.acked = self.inbound.received();
        self.heads = 0;
        self.opened = true;
        self.failed = None;
        Ok(again)
    }
}

/// A `DATA` record written straight into `out`, with no copy of the bytes
/// into a `Record` first.
fn push_data(out: &mut Vec<u8>, offset: u64, bytes: &[u8]) {
    out.push(super::record::kind::DATA);
    out.extend_from_slice(&((8 + bytes.len()) as u32).to_be_bytes());
    out.extend_from_slice(&offset.to_be_bytes());
    out.extend_from_slice(bytes);
}
