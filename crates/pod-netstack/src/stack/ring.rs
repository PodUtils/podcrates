use super::*;

// The memory of the socket buffers. On Linux a large buffer is a range of its
// own (`range`): a page costs memory when the ring of smoltcp touches it
// first, so a buffer grows with its use up to `StackConfig::tcp_buffer`, and
// the stack advertises its whole window from the start. An allocator does not
// give this: one that uses old memory again writes the zeros of each buffer.
//
// A closed connection leaves its ranges for the next one, with their pages.

/// The smallest buffer that gets a range. From 32 KiB a range costs no more
/// than a block of the allocator of musl; the default buffer of 64 KiB stays
/// on the heap, so that a stack of many small connections takes no maps.
const LEAST: usize = 128 * 1024;
/// The most ranges of a process: a kernel counts the maps of a process
/// (65,530 by default on Linux), and other users need some.
const MOST_RANGES: usize = 16 * 1024;
/// The most bytes of the free ranges that a stack keeps.
pub(super) const MOST_FREE: usize = 16 * 1024 * 1024;
/// The passes of `trim` that a free range outlives with no use.
const PATIENCE: u32 = 3;

#[cfg(test)]
thread_local! {
    /// A test sets it: the heap holds each buffer, as on a system other than
    /// Linux.
    pub(super) static PLAIN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The memory of the two buffers of one socket. It is there until the socket
/// is gone (`Rings::take`).
pub(super) struct Pair([range::Range; 2]);

/// The free ranges of one stack.
#[derive(Default)]
pub(super) struct Rings {
    /// Each with the number of the trims since it came.
    free: Vec<(Pair, u32)>,
    /// The sockets that took the memory of a closed one.
    pub(super) reused: u64,
}

impl Rings {
    /// The receive and the send buffer of a socket, each of `size` bytes, and
    /// their memory: `None` when the heap holds them (a small buffer, no
    /// range left, or a system with no ranges).
    ///
    /// # Safety
    ///
    /// The pair must outlive the socket that takes the buffers.
    pub(super) unsafe fn take(&mut self, size: usize) -> ([tcp::SocketBuffer<'static>; 2], Option<Pair>) {
        let used = self.free.iter().rposition(|(pair, _)| pair.0[0].len() == size);
        let pair = match used {
            Some(at) => {
                self.reused += 1;
                Some(self.free.swap_remove(at).0)
            }
            #[cfg(test)]
            None if PLAIN.get() => None,
            None if size >= LEAST => range::Range::new(size).zip(range::Range::new(size)).map(|(a, b)| Pair([a, b])),
            None => None,
        };
        match pair {
            Some(mut pair) => {
                // SAFETY: the caller keeps the pair, and `give` takes it back
                // after the socket is gone, so each range has one user.
                let buffers = pair.0.each_mut().map(|range| tcp::SocketBuffer::new(unsafe { range.bytes() }));
                (buffers, Some(pair))
            }
            None => ([(); 2].map(|()| tcp::SocketBuffer::new(vec![0u8; size])), None),
        }
    }

    /// Keep the memory of a closed socket for the next one, up to
    /// [`MOST_FREE`]. The bytes of the closed connection stay in it: smoltcp
    /// gives an app only the bytes that a segment wrote.
    pub(super) fn give(&mut self, pair: Pair) {
        if self.free_bytes() + 2 * pair.0[0].len() <= MOST_FREE {
            self.free.push((pair, 0));
        }
    }

    /// Give back each range that had no use for some passes. The reactor calls
    /// it each second.
    pub(super) fn trim(&mut self) {
        self.free.iter_mut().for_each(|(_, age)| *age += 1);
        self.free.retain(|(_, age)| *age < PATIENCE);
    }

    pub(super) fn free_bytes(&self) -> usize {
        self.free.iter().map(|(pair, _)| 2 * pair.0[0].len()).sum()
    }
}

/// The one owner of mapped memory in this crate, and its unsafe code.
#[cfg(target_os = "linux")]
mod range {
    use std::ptr::{NonNull, null_mut};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rustix::mm::{Advice, MapFlags, ProtFlags, madvise, mmap_anonymous, munmap};

    /// The ranges of the process now.
    static RANGES: AtomicUsize = AtomicUsize::new(0);

    /// A private mapping of zeros.
    pub(super) struct Range {
        start: NonNull<u8>,
        size: usize,
    }

    // SAFETY: the range owns its pages, and nothing in it belongs to a thread.
    unsafe impl Send for Range {}

    impl Range {
        /// A range of `size` bytes. `None` when the process has
        /// `MOST_RANGES`, and when the kernel gives none.
        pub(super) fn new(size: usize) -> Option<Range> {
            if RANGES.fetch_add(1, Ordering::Relaxed) >= super::MOST_RANGES {
                RANGES.fetch_sub(1, Ordering::Relaxed);
                return None;
            }
            // SAFETY: a new private mapping, at an address that the kernel
            // takes: it covers no memory of another owner.
            let start =
                unsafe { mmap_anonymous(null_mut(), size, ProtFlags::READ | ProtFlags::WRITE, MapFlags::PRIVATE) };
            let Some(start) = start.ok().and_then(|start| NonNull::new(start.cast::<u8>())) else {
                RANGES.fetch_sub(1, Ordering::Relaxed);
                return None;
            };
            // A huge page costs 2 MiB for the first byte. An error changes
            // nothing: a kernel with no huge pages refuses the advice.
            // SAFETY: the mapping of this call; the advice changes no byte.
            let _ = unsafe { madvise(start.as_ptr().cast(), size, Advice::LinuxNoHugepage) };
            Some(Range { start, size })
        }

        pub(super) fn len(&self) -> usize {
            self.size
        }

        /// The bytes of the range.
        ///
        /// # Safety
        ///
        /// The range must outlive the slice, and no other slice of it may be
        /// in use.
        pub(super) unsafe fn bytes(&mut self) -> &'static mut [u8] {
            // SAFETY: `size` mapped bytes that a read finds as zeros or as
            // the bytes of an earlier use; the caller keeps the rest.
            unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.size) }
        }
    }

    impl Drop for Range {
        fn drop(&mut self) {
            // SAFETY: the mapping of `new`, and no slice of it is in use (the
            // contract of `bytes`).
            let _ = unsafe { munmap(self.start.as_ptr().cast(), self.size) };
            RANGES.fetch_sub(1, Ordering::Relaxed);
        }
    }
}

/// A system with no ranges: the heap holds each buffer.
#[cfg(not(target_os = "linux"))]
mod range {
    pub(super) enum Range {}

    impl Range {
        pub(super) fn new(_size: usize) -> Option<Range> {
            None
        }

        pub(super) fn len(&self) -> usize {
            match *self {}
        }

        /// # Safety
        ///
        /// There is no value to call it on.
        pub(super) unsafe fn bytes(&mut self) -> &'static mut [u8] {
            match *self {}
        }
    }
}
