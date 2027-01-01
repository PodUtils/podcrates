//! The bytes of one direction of a pipe: a ring that grows to its limit, and
//! gives its storage back. A write or a read of one byte costs no more than
//! the copy.

#[derive(Default)]
pub(super) struct Ring {
    store: Vec<u8>,
    head: usize,
    len: usize,
}

/// The first storage, so that a few small writes do not each grow it.
const FIRST: usize = 64;

impl Ring {
    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    pub fn capacity(&self) -> usize {
        self.store.len()
    }

    /// Append `src`. The caller keeps the length within `limit`, and the
    /// storage never passes it.
    pub fn push(&mut self, src: &[u8], limit: usize) {
        let need = self.len + src.len();
        if need > self.store.len() {
            self.resize(need.max(self.store.len().saturating_mul(2)).max(FIRST).min(limit));
        }
        let mut tail = self.head + self.len;
        if tail >= self.store.len() {
            tail -= self.store.len();
        }
        let (now, wrapped) = src.split_at(src.len().min(self.store.len() - tail));
        self.store[tail..tail + now.len()].copy_from_slice(now);
        self.store[..wrapped.len()].copy_from_slice(wrapped);
        self.len = need;
    }

    /// The first `count` bytes, in their two parts.
    pub fn front(&self, count: usize) -> (&[u8], &[u8]) {
        let first = count.min(self.store.len() - self.head);
        (&self.store[self.head..self.head + first], &self.store[..count - first])
    }

    pub fn advance(&mut self, count: usize) {
        self.len -= count;
        self.head += count;
        if self.len == 0 {
            self.head = 0;
        } else if self.head >= self.store.len() {
            self.head -= self.store.len();
        }
    }

    /// Keep the storage of the bytes alone.
    pub fn shrink(&mut self) {
        if self.len < self.store.len() {
            self.resize(self.len);
        }
    }

    fn resize(&mut self, size: usize) {
        let mut store = Vec::with_capacity(size);
        let (a, b) = self.front(self.len);
        store.extend_from_slice(a);
        store.extend_from_slice(b);
        store.resize(size, 0);
        (self.store, self.head) = (store, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::Ring;
    use std::collections::VecDeque;

    /// The ring and a queue of the standard library say the same after each
    /// step, at each place of the head, and the storage stays in the limit.
    #[test]
    fn a_ring_gives_the_bytes_of_a_queue() {
        for limit in [1, 2, 63, 64, 65, 200] {
            let (mut ring, mut queue) = (Ring::default(), VecDeque::<u8>::new());
            let mut seed = 0x2545_f491_u32;
            for step in 0..20_000_u32 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let size = (seed >> 8) as usize % (limit + 1);
                if seed.is_multiple_of(2) {
                    let bytes: Vec<u8> =
                        (0..size.min(limit - queue.len())).map(|n| (step as usize + n) as u8).collect();
                    ring.push(&bytes, limit);
                    queue.extend(&bytes);
                } else if seed % 97 == 1 {
                    ring.shrink();
                    assert_eq!(ring.capacity(), queue.len());
                } else {
                    let size = size.min(queue.len());
                    let (a, b) = ring.front(size);
                    assert!(a.iter().chain(b).eq(queue.iter().take(size)), "limit {limit}, step {step}");
                    ring.advance(size);
                    queue.drain(..size);
                }
                assert_eq!((ring.len(), ring.is_empty()), (queue.len(), queue.is_empty()));
                assert!(ring.capacity() <= limit, "{} over {limit}", ring.capacity());
            }
        }
    }
}
