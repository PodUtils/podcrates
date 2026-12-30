//! The buffers of a stack: the packets of its link and the pieces of its TCP
//! streams use the same memory again.
//!
//! A new buffer of 64 KiB for each packet costs more than the work on the
//! packet: an allocator that gives large blocks back to the kernel at once
//! (the one of musl) maps, faults in and unmaps 16 pages each time.
//!
//! A buffer comes from the class of its size (a power of two). The pool holds
//! at most [`MOST`] free bytes, and [`Buffers::trim`] drops the buffers that
//! nobody took since the trim before it: a stack with no traffic holds none.
//!
//! The stack gives its own buffers back. The pump of a link need not: a packet
//! that goes to the allocator has the size that it needs, and no more, until the
//! pump gives the first one back ([`Buffers::give`]).

use std::sync::{Arc, Mutex, MutexGuard};

/// The smallest and the largest size of a class. A smaller buffer comes from
/// the allocator, which keeps such blocks; a larger one is rare.
const LEAST: usize = 512;
const LARGEST: usize = 64 * 1024;
const CLASSES: usize = (LARGEST / LEAST).ilog2() as usize + 1;
/// The most free bytes that a pool holds.
pub const MOST: usize = 2 * 1024 * 1024;

#[derive(Default)]
struct Class {
    free: Vec<Vec<u8>>,
    /// The least number of free buffers since the last trim: nobody needed
    /// these.
    idle: usize,
}

#[derive(Default)]
struct Pool {
    classes: [Class; CLASSES],
    bytes: usize,
    made: u64,
    /// The pump of the link gives its packets back.
    returned: bool,
}

/// The pool of the buffers of one stack. A clone is the same pool.
#[derive(Clone, Default)]
pub struct Buffers(Arc<Mutex<Pool>>);

impl std::fmt::Debug for Buffers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let pool = self.lock();
        f.debug_struct("Buffers").field("free_bytes", &pool.bytes).field("made", &pool.made).finish()
    }
}

/// The class of a capacity of `size` bytes or more.
fn class(size: usize) -> Option<usize> {
    (size > LEAST / 2 && size <= LARGEST).then(|| (size.next_power_of_two().max(LEAST) / LEAST).ilog2() as usize)
}

impl Buffers {
    fn lock(&self) -> MutexGuard<'_, Pool> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// An empty buffer with room for `size` bytes.
    pub fn take(&self, size: usize) -> Vec<u8> {
        let Some(class) = class(size) else {
            return Vec::with_capacity(size);
        };
        let mut pool = self.lock();
        let Class { free, idle } = &mut pool.classes[class];
        if let Some(buffer) = free.pop() {
            *idle = (*idle).min(free.len());
            pool.bytes -= buffer.capacity();
            return buffer;
        }
        pool.made += 1;
        drop(pool);
        Vec::with_capacity(LEAST << class)
    }

    /// The zeroed buffer of a packet of `size` bytes that goes to the pump.
    pub(crate) fn packet(&self, size: usize, loopback: bool) -> Vec<u8> {
        if !loopback && !self.lock().returned {
            // A buffer of the class would cost the size of the class each time.
            return vec![0; size];
        }
        let mut buffer = self.take(size);
        buffer.resize(size, 0);
        buffer
    }

    /// A buffer with a copy of `bytes`.
    pub fn copy(&self, bytes: &[u8]) -> Vec<u8> {
        let mut buffer = self.take(bytes.len());
        buffer.extend_from_slice(bytes);
        buffer
    }

    /// Give a packet of the link back: from the first one on, the packets come
    /// from the pool. A pump that sends many packets saves most of its cost so.
    pub fn give(&self, buffer: Vec<u8>) {
        self.lock().returned = true;
        self.keep(buffer);
    }

    /// Give a buffer of the stack back. A buffer of another size than the
    /// classes, and one past [`MOST`], goes to the allocator.
    pub(crate) fn keep(&self, mut buffer: Vec<u8>) {
        let size = buffer.capacity();
        if !(LEAST..=LARGEST).contains(&size) || !size.is_power_of_two() {
            return;
        }
        let Some(class) = class(size) else { return };
        buffer.clear();
        let mut pool = self.lock();
        if pool.bytes + size <= MOST {
            pool.bytes += size;
            pool.classes[class].free.push(buffer);
        }
    }

    /// Drop the buffers that nobody took since the last trim.
    pub fn trim(&self) {
        let mut old = Vec::new();
        let mut pool = self.lock();
        let mut bytes = 0;
        for class in &mut pool.classes {
            let keep = class.free.len() - class.idle.min(class.free.len());
            old.extend(class.free.drain(keep..));
            class.idle = class.free.len();
            bytes += class.free.iter().map(Vec::capacity).sum::<usize>();
        }
        pool.bytes = bytes;
        drop(pool);
        // The allocator works with no lock held.
        drop(old);
    }

    /// The free bytes that the pool holds.
    pub fn free_bytes(&self) -> usize {
        self.lock().bytes
    }

    /// The buffers that the pool made: a busy stack does not make new ones.
    pub fn made(&self) -> u64 {
        self.lock().made
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each size comes back with room for it, from the pool when it can.
    #[test]
    fn a_buffer_is_used_again_in_its_class() {
        let pool = Buffers::default();
        for (size, pooled) in [
            (0, false),
            (60, false),
            (257, true),
            (512, true),
            (1500, true),
            (65_535, true),
            (65_536, true),
            (65_537, false),
        ] {
            let before = pool.made();
            let bytes = vec![7u8; size];
            let first = pool.copy(&bytes);
            assert_eq!(first, bytes);
            pool.give(first);
            let again = pool.take(size);
            assert!(again.is_empty() && again.capacity() >= size);
            assert_eq!(pool.made() - before, u64::from(pooled), "{size}");
            assert_eq!(pool.free_bytes(), 0, "{size}");
        }
    }

    /// A pump that keeps its packets gets each one in its own size. One that
    /// gives a packet back gets the next ones from the pool.
    #[test]
    fn a_packet_has_its_own_size_until_the_pump_gives_one_back() {
        let pool = Buffers::default();
        pool.keep(pool.take(1280));
        let first = pool.packet(1280, false);
        assert_eq!((first.capacity(), first.len()), (1280, 1280));
        pool.give(first);
        let next = pool.packet(1280, false);
        assert_eq!((next.capacity(), next.len(), pool.free_bytes()), (2048, 1280, 0));
        assert!(next.iter().all(|byte| *byte == 0));
    }

    /// The pool has a bound, and a pool with no use gets empty; a buffer in
    /// use stays.
    #[test]
    fn a_pool_has_a_bound_and_an_idle_pool_gets_empty() {
        let pool = Buffers::default();
        let many: Vec<_> = (0..100).map(|_| pool.take(LARGEST)).collect();
        many.into_iter().for_each(|b| pool.give(b));
        assert_eq!(pool.free_bytes(), MOST);
        pool.trim();
        for _ in 0..10 {
            let one = pool.take(LARGEST);
            pool.give(one);
        }
        pool.trim();
        assert_eq!(pool.free_bytes(), LARGEST, "the buffer that was in use stays");
        pool.trim();
        assert_eq!(pool.free_bytes(), 0, "an idle pool holds buffers");
    }
}
