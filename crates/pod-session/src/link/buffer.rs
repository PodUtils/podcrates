//! The loan of a link's replay buffer: what a far end lends it past its own
//! capacity, so that a window larger than the capacity is of use
//! (`crate::keep`, the module `lend`).

use super::Link;
use crate::replay::{NotKept, Replay};

impl Link {
    /// The offset that the handshake of a resume tells the peer: as an
    /// acknowledgement, it covers the bytes written to the application. The peer
    /// sends the bytes held again, which costs less than a window more in the memory
    /// of this side after each resume.
    pub(crate) fn told(&self) -> u64 {
        self.delivered().max(self.acked)
    }

    /// Whether the client of a new session has its `ACCEPT`, as far as this side can
    /// know: a client that pings says so within seconds.
    pub(crate) fn opened(&self) -> bool {
        self.opened || !self.heartbeat
    }

    /// Bytes came before the `ACCEPT` went: the first `DATA` says nothing of it.
    pub(crate) fn first_bytes_came_early(&mut self) {
        self.early = true;
    }

    /// Check the replay offset before a better road takes the session.
    pub(crate) fn resume_range(&self, peer_received: u64) -> Result<u64, NotKept> {
        let sent = self.outbound.sent();
        let (start, end) = match &self.replay {
            Some(replay) => (replay.start(), replay.end()),
            None => (sent, sent),
        };
        let not_kept = NotKept { asked: peer_received, start, end };
        if peer_received < start || peer_received > end {
            return Err(not_kept);
        }
        Ok(end)
    }

    /// Where this side sends from after a voluntary move whose peer proved
    /// `peer_received` while the old link still ran: the peer has each byte
    /// that it acknowledged since, and this side keeps none of them.
    pub(crate) fn moved_to(&self, peer_received: u64) -> u64 {
        peer_received.max(self.acknowledged())
    }

    /// The replay buffer can use `more` bytes past its own capacity, once
    /// they are lent; nothing on a link with no buffer.
    pub fn want(&mut self, more: usize) {
        if let Some(replay) = &mut self.replay {
            replay.want(more);
        }
    }

    /// The most that a loan adds to the buffer.
    pub(crate) fn wanted(&self) -> usize {
        self.replay.as_ref().map_or(0, Replay::wanted)
    }

    /// What a loan adds to the buffer now.
    pub fn lent(&self) -> usize {
        self.replay.as_ref().map_or(0, Replay::lent)
    }

    /// Lend the buffer `bytes`, as much as it can use; 0 takes the loan back.
    pub(crate) fn lend(&mut self, bytes: usize) {
        if let Some(replay) = &mut self.replay {
            replay.lend(bytes);
        }
    }
}
