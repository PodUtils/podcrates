use std::ops::{Deref, DerefMut};

use super::*;

// The memory of the socket buffers. On Linux a large buffer is a range of its
// own (`map`): a page costs memory when the ring of smoltcp touches it first,
// so a buffer grows with its use up to `StackConfig::tcp_buffer`, and the
// stack advertises its whole window from the start. An allocator does not give
// this: one that uses old memory again writes the zeros of each buffer.
//
// The buffer of a socket owns its range (`smoltcp::storage::RingOwner`), so
// the range lives as long as each use of it. The drop of the socket leaves the
// range for the next one, with its pages. Heap buffers from 65,535 bytes to less
// than 128 KiB return to the same pool. Both share its byte and time limits.

/// The smallest buffer that gets a range. From 32 KiB a range costs no more
/// than a block of the allocator of musl; the default buffer of 64 KiB stays
/// on the heap, so that a stack of many small connections takes no maps.
pub(super) const LEAST: usize = 128 * 1024;
/// The most ranges of a process: a kernel counts the maps of a process
/// (65,530 by default on Linux), and other users need some.
#[cfg(target_os = "linux")]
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

/// The free ranges of one stack.
#[derive(Default)]
pub(super) struct Rings(Arc<Home>);

/// Where a range goes at the drop of its buffer.
#[derive(Default)]
struct Home {
    /// Each with the number of the trims since it came.
    free: Mutex<Vec<(Storage, u32)>>,
    /// The sockets that took the memory of a closed one.
    reused: AtomicU64,
    /// Set while a socket goes that a panic left (`Rings::discard`).
    discard: AtomicBool,
}

/// Closed sockets return both forms of storage to the same bounded pool.
enum Storage {
    Heap(Vec<u8>),
    #[cfg(target_os = "linux")]
    Mapped(map::Map),
}

impl Deref for Storage {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        match self {
            Self::Heap(bytes) => bytes,
            #[cfg(target_os = "linux")]
            Self::Mapped(map) => map.bytes(),
        }
    }
}

impl DerefMut for Storage {
    fn deref_mut(&mut self) -> &mut [u8] {
        match self {
            Self::Heap(bytes) => bytes,
            #[cfg(target_os = "linux")]
            Self::Mapped(map) => map.bytes_mut(),
        }
    }
}

/// The memory of one buffer of one socket.
struct Range {
    /// None only during the drop.
    map: Option<Storage>,
    home: Arc<Home>,
}

impl Deref for Range {
    type Target = [u8];

    fn deref(&self) -> &[u8] {
        self.map.as_ref().map_or(&[], Deref::deref)
    }
}

impl DerefMut for Range {
    fn deref_mut(&mut self) -> &mut [u8] {
        self.map.as_mut().map_or(&mut [], DerefMut::deref_mut)
    }
}

impl Drop for Range {
    /// Keep the memory for the next socket, up to [`MOST_FREE`]. The bytes of
    /// the closed connection stay in it: smoltcp gives an app only the bytes
    /// that a segment wrote.
    fn drop(&mut self) {
        let Some(map) = self.map.take() else { return };
        if self.home.discard.load(Ordering::Relaxed) {
            return;
        }
        let mut free = self.home.free();
        if bytes(&free) + map.len() <= MOST_FREE {
            free.push((map, 0));
        }
    }
}

impl Home {
    fn free(&self) -> MutexGuard<'_, Vec<(Storage, u32)>> {
        self.free.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// A range of `size` bytes, and true for one of a closed socket. None: the
    /// heap holds the buffer (a small one, no range left, or a system with no
    /// ranges).
    fn take(&self, size: usize) -> Option<(Storage, bool)> {
        let mut free = self.free();
        if let Some(at) = free.iter().rposition(|(map, _)| map.len() == size) {
            return Some((free.swap_remove(at).0, true));
        }
        drop(free);
        #[cfg(test)]
        if PLAIN.get() {
            return None;
        }
        // A TCP window without scaling holds at most 65,535 bytes.
        if (usize::from(u16::MAX)..LEAST).contains(&size) {
            return Some((Storage::Heap(vec![0; size]), false));
        }
        #[cfg(target_os = "linux")]
        if size >= LEAST {
            return map::Map::new(size).map(|map| (Storage::Mapped(map), false));
        }
        None
    }
}

fn bytes(free: &[(Storage, u32)]) -> usize {
    free.iter().map(|(map, _)| map.len()).sum()
}

impl Rings {
    /// The receive and the send buffer of a socket, each of `size` bytes.
    pub(super) fn take(&self, size: usize) -> [tcp::SocketBuffer<'static>; 2] {
        let mut again = false;
        let buffers = [(); 2].map(|()| match self.0.take(size) {
            Some((map, used)) => {
                again |= used;
                tcp::SocketBuffer::with_owner(Box::new(Range { map: Some(map), home: self.0.clone() }))
            }
            None => tcp::SocketBuffer::new(vec![0u8; size]),
        });
        self.0.reused.fetch_add(u64::from(again), Ordering::Relaxed);
        buffers
    }

    /// While `on`, the memory of each socket that goes returns to the kernel,
    /// and no other socket gets it: a panic left that socket half changed.
    pub(super) fn discard(&self, on: bool) {
        self.0.discard.store(on, Ordering::Relaxed);
    }

    /// Give back each range that had no use for some passes. The reactor calls
    /// it each second.
    pub(super) fn trim(&self) {
        let mut free = self.0.free();
        free.iter_mut().for_each(|(_, age)| *age += 1);
        free.retain(|(_, age)| *age < PATIENCE);
    }

    /// The sockets that took the memory of a closed one.
    pub(super) fn reused(&self) -> u64 {
        self.0.reused.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(super) fn free_bytes(&self) -> usize {
        bytes(&self.0.free())
    }
}

/// The one owner of mapped memory in this crate, and all of its unsafe code. A
/// slice of a `Map` borrows it, so no slice outlives the memory.
#[cfg(target_os = "linux")]
mod map {
    use std::ptr::{NonNull, null_mut};
    use std::sync::atomic::{AtomicUsize, Ordering};

    use rustix::mm::{MapFlags, ProtFlags, mmap_anonymous, munmap};

    /// The ranges of the process now.
    static RANGES: AtomicUsize = AtomicUsize::new(0);

    /// A private mapping of `size` bytes at `start`.
    pub(super) struct Map {
        start: NonNull<u8>,
        size: usize,
    }

    // SAFETY: the map is the one owner of its pages, and nothing in it belongs
    // to a thread.
    unsafe impl Send for Map {}
    // SAFETY: a shared map gives shared slices only.
    unsafe impl Sync for Map {}

    impl Map {
        /// `size` bytes of zeros. `None` when the process has `MOST_RANGES`,
        /// and when the kernel gives none.
        pub(super) fn new(size: usize) -> Option<Map> {
            // The bound of a slice: a mapping of a system with 32 bits can be
            // larger.
            isize::try_from(size).ok()?;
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
            // nothing: a kernel with no huge pages refuses the advice. Miri
            // does not know the call.
            // SAFETY: the mapping of this call; the advice changes no byte.
            #[cfg(not(miri))]
            let _ = unsafe { rustix::mm::madvise(start.as_ptr().cast(), size, rustix::mm::Advice::LinuxNoHugepage) };
            Some(Map { start, size })
        }

        pub(super) fn bytes(&self) -> &[u8] {
            // SAFETY: `size` mapped bytes, each a zero or a byte that a slice
            // wrote. They stay until the drop of the map, which the slice
            // borrows.
            unsafe { std::slice::from_raw_parts(self.start.as_ptr(), self.size) }
        }

        pub(super) fn bytes_mut(&mut self) -> &mut [u8] {
            // SAFETY: as `bytes`, and the slice borrows the map alone.
            unsafe { std::slice::from_raw_parts_mut(self.start.as_ptr(), self.size) }
        }
    }

    impl Drop for Map {
        fn drop(&mut self) {
            // SAFETY: the mapping of `new`. No slice of it is left: each one
            // borrowed this map.
            let _ = unsafe { munmap(self.start.as_ptr().cast(), self.size) };
            RANGES.fetch_sub(1, Ordering::Relaxed);
        }
    }
}
