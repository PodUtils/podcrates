//! The peers of the NTP listener, bounded. A UDP source address costs a
//! sender nothing, so an address alone keeps no place: a request of this
//! carrier makes a peer, and a peer whose next request does not name the
//! last reply of the server goes after [`UNPROVEN`]. At [`MOST`] peers, a
//! new one takes the place of the oldest of these; when each peer proved
//! its address, the new one gets no answer and keeps its bytes for its next
//! poll.
//!
//! The time is the caller's.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::time::Duration;

use tokio::io::DuplexStream;
use tokio::sync::mpsc;
use tokio::time::Instant;

use super::MAX_POLL;
use super::wire::{Packet, Timestamp, unassigned};

/// The peers at once.
pub(super) const MOST: usize = 1024;
/// The time that a peer stays after its last request while no request of it
/// named a reply, and after the end of its stream: three of the longest
/// polls, so that one lost reply does not end a client.
pub(super) const UNPROVEN: Duration = Duration::from_secs(3 * MAX_POLL.as_secs());
/// The time that a peer with a proven address stays after its last request.
pub(super) const IDLE: Duration = Duration::from_secs(3600);

/// The end that the listener got was dropped, so no peer comes any more.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Closed;

/// One source address.
pub(super) struct Peer {
    /// The far end of the stream that the listener gave; `None` after its
    /// end. The place then stays for a time: a client that goes on to poll
    /// is not a new peer at each poll.
    pub end: Option<DuplexStream>,
    heard: Instant,
    /// The transmit time of the last reply, which a client that got it names
    /// as the origin of its next request.
    pub answered: Option<Timestamp>,
    proven: bool,
}

impl Peer {
    fn stays(&self) -> Duration {
        if self.proven && self.end.is_some() { IDLE } else { UNPROVEN }
    }
}

/// The peers of one listener.
#[derive(Default)]
pub(super) struct Peers {
    by: HashMap<SocketAddr, Peer>,
}

/// Whether `request` is of this carrier: it has a field of the carrier's
/// types, also when it carries no bytes. A plain NTP client has none.
pub(super) fn of_this_carrier(request: &Packet) -> bool {
    request.fields.iter().any(|field| unassigned(field.kind))
}

impl Peers {
    /// The peer at `from`, whose `request` came at `now`: the one that is
    /// here, or a new one, whose stream (with a ring of `ring` bytes) goes to
    /// `accept`. `None` when there is no room for it now, here or in
    /// `accept`.
    pub fn take(
        &mut self,
        from: SocketAddr,
        request: &Packet,
        now: Instant,
        ring: usize,
        accept: &mpsc::Sender<DuplexStream>,
    ) -> Result<Option<&mut Peer>, Closed> {
        if !self.by.contains_key(&from) {
            if !self.room() {
                return Ok(None);
            }
            let (near, far) = tokio::io::duplex(ring);
            match accept.try_send(near) {
                Ok(()) => {}
                Err(mpsc::error::TrySendError::Full(_)) => return Ok(None),
                Err(mpsc::error::TrySendError::Closed(_)) => return Err(Closed),
            }
            self.by.insert(from, Peer { end: Some(far), heard: now, answered: None, proven: false });
        }
        let Some(peer) = self.by.get_mut(&from) else { return Ok(None) };
        peer.heard = now;
        peer.proven |= peer.answered.is_some_and(|at| at == request.origin);
        Ok(Some(peer))
    }

    /// Whether one more peer fits, after the oldest peer that proved no
    /// address, or whose stream ended, gave its place.
    fn room(&mut self) -> bool {
        if self.by.len() < MOST {
            return true;
        }
        let weak = self.by.iter().filter(|(_, peer)| peer.stays() == UNPROVEN);
        let Some(oldest) = weak.min_by_key(|(_, peer)| peer.heard).map(|(from, _)| *from) else { return false };
        self.by.remove(&oldest);
        true
    }

    /// Remove each peer that was silent for its time.
    pub fn sweep(&mut self, now: Instant) {
        self.by.retain(|_, peer| now.saturating_duration_since(peer.heard) < peer.stays());
        self.by.shrink_to(MOST / 8);
    }

    pub fn len(&self) -> usize {
        self.by.len()
    }
}

#[cfg(test)]
#[path = "peers_tests.rs"]
mod tests;
