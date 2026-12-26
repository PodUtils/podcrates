use super::*;

// What the reactor and the app of one TCP connection share beside the two
// channels: the bytes that the app took and did not copy yet, and the asks of
// the app.

/// The most bytes that the app of one connection holds. The reactor leaves
/// the other bytes in the socket, so that the window of the peer closes.
pub(crate) const APP_BYTES: usize = 256 * 1024;

/// The most bytes of one event of data to the app: a packet of the largest
/// MTU goes in one event.
pub(crate) const APP_CHUNK: usize = 64 * 1024;

/// The account of one connection, shared by the reactor and the stream.
#[derive(Debug, Default)]
pub(super) struct Held {
    bytes: AtomicUsize,
    /// The reactor found no room: the next read of the app kicks it, so that
    /// the data in the socket moves at once.
    stalled: AtomicBool,
    /// What the app asks for: [`ASK_CLOSE`] and the others. Bits, and no queue:
    /// a full queue loses an ask.
    asks: AtomicU8,
}

/// Close the write side after its bytes.
pub(super) const ASK_CLOSE: u8 = 1;
/// Abort the connection.
pub(super) const ASK_ABORT: u8 = 2;
/// Turn Nagle on, or off. The last ask of the two stays.
const ASK_NAGLE: u8 = 4;
const ASK_NODELAY: u8 = 8;

impl Held {
    /// The bytes that the app can take now.
    pub(super) fn room(&self) -> usize {
        APP_BYTES.saturating_sub(self.bytes.load(Ordering::Acquire))
    }

    /// The bytes that the app holds now.
    #[cfg(test)]
    pub(super) fn bytes(&self) -> usize {
        self.bytes.load(Ordering::Acquire)
    }

    /// The reactor gave `n` bytes to the app.
    pub(super) fn add(&self, n: usize) {
        self.bytes.fetch_add(n, Ordering::AcqRel);
    }

    /// The app copied an event of `n` bytes.
    pub(super) fn release(&self, n: usize) {
        self.bytes.fetch_sub(n, Ordering::AcqRel);
    }

    /// The reactor found no room. The caller looks for room again after it:
    /// a read between the first look and the mark kicks nothing.
    pub(super) fn stall(&self) {
        self.stalled.store(true, Ordering::Release);
    }

    /// True one time after a stall: the app made room, and kicks the reactor.
    pub(super) fn unstall(&self) -> bool {
        self.stalled.swap(false, Ordering::AcqRel)
    }

    /// The app asks for `what`. The caller kicks the reactor.
    pub(super) fn ask(&self, what: u8) {
        self.asks.fetch_or(what, Ordering::AcqRel);
    }

    pub(super) fn ask_nodelay(&self, enabled: bool) {
        let (on, off) = if enabled { (ASK_NODELAY, ASK_NAGLE) } else { (ASK_NAGLE, ASK_NODELAY) };
        self.asks.update(Ordering::AcqRel, Ordering::Acquire, |asks| asks & !off | on);
    }

    /// The asks since the last call.
    pub(super) fn asks(&self) -> u8 {
        // A pass finds no ask on nearly each connection: a load costs less.
        if self.asks.load(Ordering::Acquire) == 0 { 0 } else { self.asks.swap(0, Ordering::AcqRel) }
    }
}

/// The Nagle setting that `asks` holds: true for no Nagle.
pub(super) fn asked_nodelay(asks: u8) -> Option<bool> {
    (asks & (ASK_NAGLE | ASK_NODELAY) != 0).then_some(asks & ASK_NODELAY != 0)
}
