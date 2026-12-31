//! The settings of one session that its caller gives at the start: the size
//! of a read, the size of a message that goes out, and the mask of zero.

use std::time::Duration;

use super::RelaySession;

impl<S> RelaySession<S> {
    /// Read the socket in pieces of at most `bytes`, in place of 16 KiB: a
    /// large message then takes fewer reads. A session that read already starts
    /// again with a small read.
    pub fn with_read_chunk(mut self, bytes: usize) -> Self {
        let reader = self.reader.get_mut();
        (reader.read_chunk, reader.read_buf, reader.largest_read) = (bytes.max(1), Vec::new(), 0);
        self
    }

    /// Mask each frame with a key of zero, which a peer reads the same
    /// whether it applies the mask or not: wstunnel's server, by default,
    /// takes a payload without its mask, so a fresh key would change each
    /// byte. The frames keep the mask bit that RFC 6455 asks of a
    /// client.
    pub fn with_zero_mask(mut self) -> Self {
        self.zero_mask = true;
        self
    }

    /// Bound each write by `limit`, in place of the bound of the constructor: for
    /// a far end that takes no bytes for a time and still lives, whose silence
    /// the caller watches ([`RelaySession::last_heard`]).
    pub fn with_write_timeout(mut self, limit: Duration) -> Self {
        self.write_timeout = limit;
        self
    }

    /// Send no binary message over `max` bytes: a larger payload goes as
    /// several messages, never as fragments of one, as a peer that cuts each
    /// message at a size of its own needs (the origin of `cloudflared`).
    pub fn with_max_message(mut self, max: usize) -> Self {
        self.max_message = Some(max.max(1));
        self
    }
}
