//! The replay buffer: the bytes that a side sent and its peer has not
//! acknowledged, so that a resume can send them again.
//!
//! It never drops a byte that is not acknowledged, and it never grows past
//! its capacity: when it is full, the writer waits for an `ACK`, and SSH's
//! window then stops the server. A resume from an offset that it no longer
//! keeps is refused with both offsets, never answered with a gap (the rule
//! of PodUtils/podssh#31).

use std::collections::VecDeque;
use std::fmt;

use super::offset::OffsetError;

/// The capacity in each direction: the relay holds at most 1 MiB for a slow
/// receiver and the SSH window is 512 KiB, so 4 MiB keeps the bytes of a lost
/// link (the decision of podssh T-152).
pub const DEFAULT_CAPACITY: usize = 4 << 20;
/// The largest capacity that the setting gives.
pub const MAX_CAPACITY: usize = 16 << 20;

/// The capacity that `value` gives (a consumer reads it from its own
/// setting, as podssh's `PODSSH_REPLAY_BUFFER`): a whole number of bytes
/// from [`DEFAULT_CAPACITY`] to [`MAX_CAPACITY`]. Another value, or none,
/// gives [`DEFAULT_CAPACITY`].
pub fn capacity(value: Option<&str>) -> usize {
    value
        .and_then(|v| v.trim().parse::<usize>().ok())
        .filter(|n| (DEFAULT_CAPACITY..=MAX_CAPACITY).contains(n))
        .unwrap_or(DEFAULT_CAPACITY)
}

/// The most bytes of records that one link of the pair's road carries with
/// no acknowledgement, the head of each record counted: the relay holds at
/// most 1 MiB for a slow receiver, and past it drops a frame and closes
/// with `1011 relay backpressure`, so a quarter of it stays free for the
/// heads of the frames.
/// The buffer keeps its capacity, for the links of other roads. A relay that
/// publishes how much it holds has a window of its own ([`pair_window`]).
pub const PAIR_WINDOW: usize = 768 << 10;

/// The largest window of a link of the pair's road, whatever the relay
/// holds. A node keeps twice [`DEFAULT_CAPACITY`], 8 MiB, for a target that
/// reads slowly, and ends a session past it: three quarters of that leave
/// room for the small records, also at a node that knows no window but its
/// own.
pub const PAIR_WINDOW_MAX: usize = 6 << 20;
const _: () = assert!(PAIR_WINDOW_MAX < 2 * DEFAULT_CAPACITY && PAIR_WINDOW_MAX <= MAX_CAPACITY);

/// The window of a link at a relay that holds `queue` bytes for one slow
/// receiver (`limits.reverse_queue_bytes` of its `/relays.json`): three
/// quarters of them, [`PAIR_WINDOW_MAX`] at most. [`PAIR_WINDOW`] where the
/// relay publishes nothing.
pub fn pair_window(queue: Option<u64>) -> usize {
    match queue.filter(|queue| *queue > 0) {
        Some(queue) => usize::try_from(queue / 4 * 3).unwrap_or(usize::MAX).clamp(1, PAIR_WINDOW_MAX),
        None => PAIR_WINDOW,
    }
}

/// A resume from an offset that the buffer does not keep.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotKept {
    /// The peer's received offset, where the resume would send from.
    pub asked: u64,
    /// The first offset that the buffer keeps: the highest acknowledged.
    pub start: u64,
    /// The offset after the last byte sent.
    pub end: u64,
}

impl fmt::Display for NotKept {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let NotKept { asked, start, end } = self;
        if asked < start {
            write!(
                f,
                "the peer asks for bytes from offset {asked}, but they were acknowledged; this side keeps {start} to {end}"
            )
        } else {
            write!(f, "the peer asks for bytes from offset {asked}, but this side sent only {end}")
        }
    }
}

impl std::error::Error for NotKept {}

impl NotKept {
    /// The peer has the bytes since it asked: the resume was late on its way. An
    /// offset that this side never sent is no late one.
    pub(crate) fn late(&self) -> bool {
        self.asked < self.start
    }

    /// The `REFUSE` that ends the session: both offsets in its reason.
    pub fn refusal(&self) -> super::record::Record {
        super::record::Record::Refuse { code: super::record::RefuseCode::NOT_KEPT, reason: self.to_string() }
    }
}

/// Bytes that do not fit the room that is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Full {
    pub room: usize,
    pub asked: usize,
}

impl fmt::Display for Full {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} bytes do not fit the replay buffer, which has room for {}", self.asked, self.room)
    }
}

impl std::error::Error for Full {}

/// The bytes from the acknowledged offset to the sent offset of one
/// direction. A buffer has a capacity of its own, and a far end can lend it
/// more while its budget has room (`crate::keep`).
#[derive(Debug, Clone)]
pub struct Replay {
    /// The offset of the first byte kept.
    start: u64,
    bytes: VecDeque<u8>,
    /// The capacity that the buffer always has.
    own: usize,
    /// The most that a loan adds to `own`.
    wanted: usize,
    /// What the loan adds now.
    lent: usize,
}

impl Replay {
    /// An empty buffer whose next byte is at `start`. Its memory is taken as
    /// bytes arrive, not at once.
    pub fn new(start: u64, capacity: usize) -> Replay {
        Replay { start, bytes: VecDeque::new(), own: capacity, wanted: 0, lent: 0 }
    }

    /// A buffer that keeps `bytes` from `start` on, as a handover gives them
    /// back.
    pub(crate) fn restored(start: u64, capacity: usize, bytes: Vec<u8>) -> Replay {
        Replay { start, bytes: VecDeque::from(bytes), own: capacity, wanted: 0, lent: 0 }
    }

    /// The bytes kept, in order, for a handover.
    pub(crate) fn contents(&self) -> Vec<u8> {
        let (a, b) = self.bytes.as_slices();
        [a, b].concat()
    }

    /// The most bytes that the buffer takes now, a loan counted.
    pub fn capacity(&self) -> usize {
        self.own + self.lent
    }

    /// The capacity of a buffer that takes this one's place with no loan:
    /// its own, or the bytes kept where a loan let in more.
    pub(crate) fn capacity_alone(&self) -> usize {
        self.own.max(self.bytes.len())
    }

    /// The buffer can use `more` bytes past its own capacity; it only rises,
    /// as bytes past a smaller one can be kept already.
    pub(crate) fn want(&mut self, more: usize) {
        self.wanted = self.wanted.max(more);
    }

    /// The most that a loan adds.
    pub(crate) fn wanted(&self) -> usize {
        self.wanted
    }

    /// What the loan adds now.
    pub(crate) fn lent(&self) -> usize {
        self.lent
    }

    /// Lend the buffer `bytes`, or take the loan back with 0: the bytes kept
    /// stay, and no new one goes in until they fit again.
    pub(crate) fn lend(&mut self, bytes: usize) {
        self.lent = bytes.min(self.wanted);
        self.trim_to_budget();
    }

    /// The bytes kept.
    pub fn kept(&self) -> usize {
        self.bytes.len()
    }

    /// The bytes that still fit.
    pub fn room(&self) -> usize {
        self.capacity().saturating_sub(self.bytes.len())
    }

    /// The offset of the first byte kept.
    pub fn start(&self) -> u64 {
        self.start
    }

    /// The offset after the last byte kept, which is the sent offset.
    pub fn end(&self) -> u64 {
        self.start + self.bytes.len() as u64
    }

    /// Keep bytes sent at [`Replay::end`]. Bytes past the room are refused
    /// whole and nothing is kept: the writer waits for room instead. A writer
    /// that looked at the room before a loan was taken back is not refused.
    pub fn keep(&mut self, bytes: &[u8]) -> Result<(), Full> {
        let after = self.bytes.len() + bytes.len();
        if after > self.own + self.wanted {
            return Err(Full { room: self.room(), asked: bytes.len() });
        }
        // Twice the memory at each growth, and never more than the capacity:
        // the budget of a far end counts the capacity.
        if after > self.bytes.capacity() {
            let to = (2 * self.bytes.capacity()).min(self.capacity()).max(after);
            self.bytes.reserve_exact(to - self.bytes.len());
        }
        self.bytes.extend(bytes);
        Ok(())
    }

    /// The peer has each byte below `offset`: they are freed. An offset
    /// below the start frees nothing; one past the end is an error, as the
    /// peer cannot have bytes never sent.
    pub fn release(&mut self, offset: u64) -> Result<(), OffsetError> {
        if offset > self.end() {
            return Err(OffsetError::Ahead { sent: self.end(), acknowledged: offset });
        }
        if offset > self.start {
            let n = (offset - self.start) as usize;
            self.bytes.drain(..n);
            self.start = offset;
        }
        // Keep the allocation for the next send while its budget covers it.
        self.trim_to_budget();
        Ok(())
    }

    fn trim_to_budget(&mut self) {
        // Wait until the outstanding bytes fit after a loan is taken back.
        let limit = self.capacity();
        if self.bytes.capacity() > limit && self.bytes.len() <= limit {
            self.bytes.shrink_to_fit();
        }
    }

    /// Nothing moves: an empty buffer gives its memory back, so an idle session
    /// holds none.
    pub fn rest(&mut self) {
        if self.bytes.is_empty() {
            self.bytes = VecDeque::new();
        }
    }

    /// The bytes from `offset` to the end, to send again, in the two parts
    /// of the ring. `offset` must be kept: from the start to the end.
    pub fn since(&self, offset: u64) -> Result<(&[u8], &[u8]), NotKept> {
        if offset < self.start || offset > self.end() {
            return Err(NotKept { asked: offset, start: self.start, end: self.end() });
        }
        let skip = (offset - self.start) as usize;
        let (a, b) = self.bytes.as_slices();
        Ok(if skip < a.len() { (&a[skip..], b) } else { (&b[skip - a.len()..], &[][..]) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIB: usize = 1 << 20;

    /// The window goes by what the relay publishes: three quarters of it, and
    /// 6 MiB at most; nothing published keeps the window of 768 KiB.
    #[test]
    fn the_window_of_the_pair_s_road_follows_the_published_queue() {
        let rows = [
            (None, PAIR_WINDOW),
            (Some(0), PAIR_WINDOW),
            (Some(256 << 10), 192 << 10),
            (Some(1 << 20), PAIR_WINDOW),
            (Some(4 << 20), 3 * MIB),
            (Some(8 << 20), 6 * MIB),
            (Some(64 << 20), PAIR_WINDOW_MAX),
            (Some(u64::MAX), PAIR_WINDOW_MAX),
            (Some(1), 1),
        ];
        for (queue, window) in rows {
            assert_eq!(pair_window(queue), window, "{queue:?}");
        }
        assert_eq!((PAIR_WINDOW, PAIR_WINDOW_MAX), (768 << 10, 6 * MIB));
    }

    /// A loan gives room, and one taken back takes the room and no byte. A
    /// writer that looked at the room before that still keeps its bytes.
    #[test]
    fn a_loan_taken_back_keeps_each_byte_and_gives_no_room() {
        let mut replay = Replay::new(0, 100);
        replay.lend(50);
        assert_eq!(replay.capacity(), 100, "a buffer that wants no loan gets none");
        replay.want(50);
        replay.lend(80);
        assert_eq!((replay.capacity(), replay.room()), (150, 150), "as much as it can use");
        replay.keep(&[1; 140]).unwrap();
        replay.lend(0);
        assert_eq!((replay.capacity(), replay.room(), replay.kept()), (100, 0, 140));
        replay.keep(&[2; 10]).expect("the bytes of a writer that saw room for them");
        assert_eq!(replay.keep(&[3]), Err(Full { room: 0, asked: 1 }));
        assert_eq!(replay.capacity_alone(), 150, "a handover keeps each byte");
        replay.release(60).unwrap();
        assert_eq!((replay.kept(), replay.room()), (90, 10));
        assert!(replay.bytes.capacity() <= 100);
        assert_eq!(replay.contents(), [&[1; 80][..], &[2; 10]].concat());
    }

    #[test]
    fn an_ack_keeps_the_buffer_for_the_next_burst_until_rest() {
        let mut replay = Replay::new(0, 2 * MIB);
        let bytes = vec![0; 2 * MIB];
        for _ in 0..2 {
            replay.keep(&bytes).unwrap();
            replay.release(replay.end()).unwrap();
            assert_eq!(replay.bytes.capacity(), bytes.len());
        }
        replay.rest();
        assert_eq!(replay.bytes.capacity(), 0);
    }

    /// The memory of a buffer is its capacity at most: the budget of a far
    /// end counts the capacity.
    #[test]
    fn a_full_buffer_takes_no_more_memory_than_its_capacity() {
        let mut replay = Replay::new(0, 6 * MIB);
        while replay.room() > 0 {
            replay.keep(&[7; 32 << 10]).unwrap();
        }
        assert_eq!((replay.kept(), replay.bytes.capacity()), (6 * MIB, 6 * MIB));
    }
}
