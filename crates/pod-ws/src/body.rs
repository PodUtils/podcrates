//! The bytes of one message in a buffer that the session uses again.
//!
//! A frame of 64 KiB that asks the allocator for a block at each layer costs
//! more than its cipher: an allocator that maps each large block by itself
//! takes a system call for the block, one for its end, and a page fault for
//! each page. So a [`Body`] has [`ROOM`] in front of its payload, where each
//! layer writes its head, and one buffer goes from the read of the application
//! to the socket. It then goes back to the [`Pool`] of its session.
//!
//! A pool keeps some buffers and no more. Those that no message needed for
//! [`REST`] go at the next message, so a far end that sends one byte at a time
//! after a burst holds none; after [`REST`] with nothing to read the session
//! gives back all ([`Pool::rest`]), so an idle session holds none.

use std::collections::VecDeque;
use std::fmt;
use std::io;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::time::Instant;

/// The bytes before a payload: the head of a frame with its mask (14), and what
/// the caller puts there (the 32 bytes of an id of the reverse road).
pub const ROOM: usize = 64;
/// How long nothing comes before the buffers that wait for it go.
pub const REST: Duration = Duration::from_secs(1);

/// A payload of this size or less has a buffer of its own: a small block costs
/// little, and a key press must not hold a large one while it waits.
const SMALL: usize = 4 << 10;
/// A quiet application usually sends only a key or a short greeting.
const FIRST_READ: usize = 512;
/// A new buffer has a multiple of this size.
const STEP: usize = 1 << 10;
/// The bytes and the buffers that a pool keeps, and the largest one that it
/// keeps. A fast stream has a queue of messages in flight, whose length moves:
/// the pool holds the buffers between two peaks of it.
const KEPT: usize = 4 << 20;
const COUNT: usize = 128;
const LARGEST: usize = 128 << 10;

/// The buffers of a session that no message uses now.
#[derive(Default)]
pub struct Pool {
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    /// The one that came back first is in front.
    free: VecDeque<Vec<u8>>,
    /// The bytes of `free`.
    bytes: usize,
    /// The fewest buffers of `free` since `since`: no message needed them.
    unused: usize,
    since: Option<Instant>,
    /// The session rests: a buffer that comes back late goes too.
    rests: bool,
    /// The last return sets the rest of a pool that has no waiting reader.
    until: Option<Instant>,
    timer: bool,
}

impl Kept {
    /// Take the buffer at `at` out.
    fn remove(&mut self, at: usize) -> Option<Vec<u8>> {
        let bytes = self.free.remove(at)?;
        self.bytes -= bytes.len();
        self.unused = self.unused.min(self.free.len());
        Some(bytes)
    }

    /// Each [`REST`], drop the buffers that no message needed in it.
    fn age(&mut self) {
        if self.free.is_empty() {
            return;
        }
        let now = Instant::now();
        if self.since.is_some_and(|since| now.duration_since(since) < REST) {
            return;
        }
        // The first look starts the count, and drops nothing.
        for _ in 0..self.since.replace(now).map_or(0, |_| self.unused) {
            self.remove(0);
        }
        self.unused = self.free.len();
    }
}

impl Pool {
    fn lock(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A body of `len` bytes with [`ROOM`] before them. The bytes are those of
    /// an earlier message of the session, or zero: the caller writes each one.
    pub fn take(self: &Arc<Self>, len: usize) -> Body {
        let need = ROOM + len;
        if len <= SMALL {
            self.lock().age();
            return Body { bytes: vec![0; need], start: ROOM, end: need, pool: None };
        }
        // Not one that is much larger: a queue counts the payload of what waits
        // in it, and its memory must stay near that count.
        let most = need + need / 4 + STEP;
        let kept = {
            let mut kept = self.lock();
            kept.rests = false;
            kept.age();
            // The last one that came back: those that nothing needs stay in
            // front, and go.
            let fits = kept.free.iter().rposition(|bytes| (need..=most).contains(&bytes.len()));
            fits.and_then(|at| kept.remove(at))
        };
        let bytes = kept.unwrap_or_else(|| vec![0; need.next_multiple_of(STEP)]);
        Body { bytes, start: ROOM, end: need, pool: Some(self.clone()) }
    }

    fn give(self: &Arc<Self>, mut bytes: Vec<u8>) {
        if bytes.capacity() > LARGEST {
            return;
        }
        // A fragment can grow the allocation past its length. Reuse and count all of it.
        bytes.resize(bytes.capacity(), 0);
        let mut kept = self.lock();
        if kept.rests {
            return;
        }
        kept.bytes += bytes.len();
        kept.free.push_back(bytes);
        // The oldest one gives way, so that a stream whose messages changed
        // their size finds its own.
        while kept.bytes > KEPT || kept.free.len() > COUNT {
            kept.remove(0);
        }
        kept.until = Some(Instant::now() + REST);
        if !kept.timer
            && let Ok(runtime) = tokio::runtime::Handle::try_current()
        {
            kept.timer = true;
            drop(kept);
            runtime.spawn(Idle(Arc::downgrade(self)).wait());
        }
    }

    /// Give back each buffer that waits, and those that messages use now once
    /// they end, until the next [`Pool::take`].
    pub fn rest(&self) {
        let gone = {
            let mut kept = self.lock();
            let timer = kept.timer;
            std::mem::replace(&mut *kept, Kept { rests: true, timer, ..Kept::default() })
        };
        drop(gone);
    }

    /// The bytes of the buffers that wait.
    pub fn kept(&self) -> usize {
        self.lock().bytes
    }
}

/// A session can send without ever starting a read.
struct Idle(Weak<Pool>);

impl Idle {
    async fn wait(mut self) {
        loop {
            let until = {
                let Some(pool) = self.0.upgrade() else { return };
                let mut kept = pool.lock();
                if let Some(until) = kept.until
                    && until > Instant::now()
                {
                    until
                } else {
                    let gone = std::mem::replace(&mut *kept, Kept { rests: true, ..Kept::default() });
                    self.0 = Weak::new();
                    drop(kept);
                    drop(gone);
                    return;
                }
            };
            tokio::time::sleep_until(until).await;
        }
    }
}

impl Drop for Idle {
    fn drop(&mut self) {
        if let Some(pool) = self.0.upgrade() {
            let gone = std::mem::replace(&mut *pool.lock(), Kept { rests: true, ..Kept::default() });
            drop(gone);
        }
    }
}

impl fmt::Debug for Pool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Pool({} bytes)", self.kept())
    }
}

/// The payload of one message, with room in front of it. It reads as its
/// payload.
pub struct Body {
    bytes: Vec<u8>,
    start: usize,
    end: usize,
    pool: Option<Arc<Pool>>,
}

impl Body {
    /// A body of `len` bytes with no room and no pool, whose vector is the
    /// payload ([`Body::into_vec`]).
    pub(crate) fn bare(len: usize) -> Body {
        Body { bytes: vec![0; len], start: 0, end: len, pool: None }
    }

    /// Keep the first `len` bytes.
    pub fn truncate(&mut self, len: usize) {
        self.end = self.end.min(self.start + len);
    }

    /// Drop the first `len` bytes: a head that was read. They are room now.
    pub fn skip(&mut self, len: usize) {
        self.start = self.end.min(self.start + len);
    }

    /// Put `head` before the payload, in the room where it fits.
    pub fn prepend(&mut self, head: &[u8]) {
        if self.start < head.len() {
            let mut bytes = Vec::with_capacity(ROOM + head.len() + self.len());
            bytes.resize(ROOM + head.len(), 0);
            bytes.extend_from_slice(self);
            (self.start, self.end) = (ROOM + head.len(), bytes.len());
            self.bytes = bytes;
        }
        self.start -= head.len();
        self.bytes[self.start..self.start + head.len()].copy_from_slice(head);
    }

    /// Put `more` after the payload: the next fragment of a message.
    pub(crate) fn append(&mut self, more: &[u8]) {
        self.bytes.truncate(self.end);
        self.bytes.extend_from_slice(more);
        self.end = self.bytes.len();
    }

    /// The payload as a vector of its own.
    pub fn into_vec(mut self) -> Vec<u8> {
        self.pool = None;
        let mut bytes = std::mem::take(&mut self.bytes);
        bytes.truncate(self.end);
        if self.start > 0 {
            bytes.drain(..self.start);
        }
        bytes
    }

    /// The buffer, and where the payload is in it: for a head that goes into
    /// the room.
    pub(crate) fn placed(&mut self) -> (&mut [u8], usize, usize) {
        (&mut self.bytes, self.start, self.end)
    }
}

impl Deref for Body {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        &self.bytes[self.start..self.end]
    }
}

impl DerefMut for Body {
    fn deref_mut(&mut self) -> &mut [u8] {
        &mut self.bytes[self.start..self.end]
    }
}

impl From<Vec<u8>> for Body {
    fn from(bytes: Vec<u8>) -> Body {
        let end = bytes.len();
        Body { bytes, start: 0, end, pool: None }
    }
}

impl Drop for Body {
    fn drop(&mut self) {
        if let Some(pool) = self.pool.take() {
            pool.give(std::mem::take(&mut self.bytes));
        }
    }
}

impl fmt::Debug for Body {
    // Not the bytes: they are of the application.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Body({} bytes)", self.len())
    }
}

/// The reads of one application into the bodies of a pool: a small buffer waits
/// for the first bytes, and a large one while they fill it.
pub struct Reads {
    pool: Arc<Pool>,
    most: usize,
    large: bool,
}

impl Reads {
    /// Reads of `most` bytes at most into bodies of `pool`.
    pub fn new(pool: Arc<Pool>, most: usize) -> Reads {
        Reads { pool, most: most.max(1), large: false }
    }

    /// One read of `from`; an empty body at the end. After [`REST`] with no byte
    /// the large buffer goes. A drop of this future loses no byte.
    pub async fn next<R: AsyncRead + Unpin>(&mut self, from: &mut R) -> io::Result<Body> {
        self.next_within(from, usize::MAX).await
    }

    /// [`Reads::next`] of `limit` bytes at most, 1 at least.
    pub async fn next_within<R: AsyncRead + Unpin>(&mut self, from: &mut R, limit: usize) -> io::Result<Body> {
        let most = self.most.min(limit.max(1));
        if self.large {
            let mut body = self.pool.take(most);
            if let Ok(read) = tokio::time::timeout(REST, from.read(&mut body)).await {
                let read = read?;
                if read > most / 4 || body.pool.is_none() {
                    body.truncate(read);
                    return Ok(body);
                }
                // A small read in a small buffer: the large one serves the next
                // read while this one waits in a queue.
                let mut small = self.pool.take(read);
                small.copy_from_slice(&body[..read]);
                return Ok(small);
            }
            // Not back to the pool: nothing says when the next byte comes.
            self.pool.rest();
            drop(body);
            self.large = false;
        }
        let mut body = self.pool.take(most.min(FIRST_READ));
        let read = from.read(&mut body).await?;
        self.large = read == FIRST_READ;
        body.truncate(read);
        Ok(body)
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::AsyncWriteExt;

    use super::*;

    const LARGE: usize = 64 << 10;

    #[test]
    fn a_head_goes_into_the_room_and_a_read_head_becomes_room() {
        let pool = Arc::new(Pool::default());
        let mut body = pool.take(LARGE);
        body.fill(7);
        let at = body.as_ptr();
        body.prepend(b"id");
        assert_eq!((&body[..3], body.len()), (&b"id\x07"[..], LARGE + 2));
        body.skip(2);
        assert_eq!((body.as_ptr(), body.len()), (at, LARGE), "no byte of the payload moved");
        body.truncate(3);
        assert_eq!(body.into_vec(), [7; 3]);
        // More than the room, and a body with none.
        let mut small = Body::from(b"payload".to_vec());
        small.prepend(&[1; 2 * ROOM]);
        small.prepend(b"x");
        assert_eq!((small[0], small.len()), (b'x', 1 + 2 * ROOM + 7));
        assert_eq!(&small[1 + 2 * ROOM..], b"payload");
        small.append(b"!");
        assert!(small.ends_with(b"payload!"));
    }

    #[test]
    fn a_pool_gives_a_buffer_again_keeps_some_and_holds_none_after_a_rest() {
        let pool = Arc::new(Pool::default());
        let body = pool.take(LARGE);
        let at = body.as_ptr();
        drop(body);
        assert!(pool.kept() >= LARGE);
        let again = pool.take(LARGE - 100);
        assert_eq!(again.as_ptr(), at, "the same buffer");
        assert_eq!(pool.kept(), 0);
        // One of 64 KiB is not for a message of 16 KiB, which can wait long in
        // a queue that counts 16 KiB.
        drop(again);
        assert_ne!(pool.take(16 << 10).as_ptr(), at);
        let many: Vec<Body> = (0..3 * KEPT / LARGE).map(|_| pool.take(LARGE)).collect();
        drop(many);
        assert!((KEPT / 2..=KEPT).contains(&pool.kept()), "{} bytes", pool.kept());
        let used = pool.take(LARGE);
        pool.rest();
        drop(used);
        assert_eq!(pool.kept(), 0, "a buffer that comes back in the rest goes too");
        drop(pool.take(LARGE));
        assert!(pool.kept() >= LARGE, "the next message ends the rest");
        drop(pool.take(LARGEST + 1));
        assert!(pool.kept() < 2 * LARGEST, "a very large one is not kept");
    }

    #[test]
    fn small_pooled_bodies_obey_the_count_limit() {
        let pool = Arc::new(Pool::default());
        let burst: Vec<_> = (0..=COUNT).map(|_| pool.take(SMALL + 1)).collect();
        drop(burst);
        assert_eq!(pool.lock().free.len(), COUNT);
    }

    #[test]
    fn a_fragmented_message_charges_its_capacity_to_the_pool() {
        let pool = Arc::new(Pool::default());
        for size in [32 << 10, 96 << 10] {
            let mut body = pool.take(size);
            body.append(&[0; 2 << 10]);
            let capacity = body.bytes.capacity();
            drop(body);
            let expected = if capacity <= LARGEST { capacity } else { 0 };
            assert_eq!(pool.kept(), expected);
            let _read = pool.take(capacity - ROOM);
            assert_eq!(pool.kept(), 0);
            pool.rest();
        }
    }

    /// The buffers of a burst go once the messages after it need fewer, also
    /// when a byte each half second keeps the session awake.
    #[tokio::test(start_paused = true)]
    async fn the_buffers_of_a_burst_go_while_small_messages_come() {
        let pool = Arc::new(Pool::default());
        let burst: Vec<Body> = (0..16).map(|_| pool.take(LARGE)).collect();
        drop(burst);
        assert!(pool.kept() >= 16 * LARGE);
        for _ in 0..6 {
            tokio::time::sleep(REST / 2).await;
            let (one, two) = (pool.take(LARGE), pool.take(LARGE));
            drop((one, two));
        }
        assert!((2 * LARGE..3 * LARGE).contains(&pool.kept()), "{} bytes: the two in use stay", pool.kept());
        for _ in 0..6 {
            tokio::time::sleep(REST / 2).await;
            drop(pool.take(1));
        }
        assert_eq!(pool.kept(), 0);
    }

    /// A read that waits holds a large buffer for a second at most, a small read
    /// leaves the large one for the next, and a key press after a rest asks for
    /// none.
    #[tokio::test(start_paused = true)]
    async fn a_read_that_waits_long_holds_no_large_buffer() {
        let pool = Arc::new(Pool::default());
        let mut reads = Reads::new(pool.clone(), LARGE);
        let (mut near, mut far) = tokio::io::duplex(1 << 20);
        near.write_all(&vec![1; FIRST_READ + LARGE]).await.unwrap();
        assert_eq!(reads.next(&mut far).await.unwrap().len(), FIRST_READ, "the first read is small");
        assert_eq!(reads.next(&mut far).await.unwrap().len(), LARGE);
        near.write_all(b"key").await.unwrap();
        let key = reads.next(&mut far).await.unwrap();
        assert_eq!((&key[..], key.bytes.len()), (&b"key"[..], ROOM + 3));
        assert!(pool.kept() >= LARGE);
        let burst: Vec<_> = (0..8).map(|_| pool.take(LARGE)).collect();
        drop(burst);
        let late = pool.take(LARGE);
        for text in [&b"late"[..], b"later"] {
            {
                let waits = reads.next(&mut far);
                tokio::pin!(waits);
                assert!(tokio::time::timeout(2 * REST, waits.as_mut()).await.is_err());
                assert_eq!(pool.kept(), 0);
                near.write_all(text).await.unwrap();
                assert_eq!(&waits.await.unwrap()[..], text);
            }
            assert!(!reads.large);
        }
        drop(late);
        assert_eq!(pool.kept(), 0);
        drop(near);
        assert!(reads.next(&mut far).await.unwrap().is_empty(), "the end");
    }
}
