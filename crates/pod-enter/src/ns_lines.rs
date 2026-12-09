//! The lines of the optional mounts of the namespace rung, held in the
//! child until the setup passed.
//!
//! A refused optional mount (`ns_optional`) does not stop the rung, but a
//! later step can: the pivot fails and the caller enters again. The child
//! of the failed try then must write nothing. Each line goes into a buffer
//! that the fork copied; the child writes it to the standard error of the
//! payload after its last setup step, just before the exec. A child that
//! reports a failure exits with its buffer, so a refused entry writes no
//! line. The buffer is the standard error of the payload, so a passed
//! descriptor 2 gets the lines too.

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicUsize, Ordering};

use pod_hostprobe::sys;

/// The size of the buffer. The lines of the optional mounts are about ten
/// lines of 200 bytes at most; bytes past the size are dropped.
const SIZE: usize = 4096;

/// A fixed buffer of lines. No allocation: the child cannot allocate.
pub(crate) struct Lines {
    buf: UnsafeCell<[u8; SIZE]>,
    len: AtomicUsize,
}

// SAFETY: a writer reserves its range with a compare-exchange on `len`
// before it writes, so no two writers share a byte, and `take_to` reads
// only the reserved bytes.
unsafe impl Sync for Lines {}

impl Lines {
    pub(crate) const fn new() -> Lines {
        Lines { buf: UnsafeCell::new([0; SIZE]), len: AtomicUsize::new(0) }
    }

    /// Add `bytes`. A piece that does not fit is dropped whole.
    pub(crate) fn put(&self, bytes: &[u8]) {
        let mut at = self.len.load(Ordering::Relaxed);
        loop {
            if bytes.len() > SIZE - at {
                return;
            }
            match self.len.compare_exchange_weak(at, at + bytes.len(), Ordering::AcqRel, Ordering::Relaxed) {
                Ok(_) => break,
                Err(now) => at = now,
            }
        }
        // SAFETY: the range `at..at + len` is ours (see the `Sync` impl).
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), self.buf.get().cast::<u8>().add(at), bytes.len()) };
    }

    /// Write the held bytes to `fd` and empty the buffer.
    pub(crate) fn flush_to(&self, fd: i64) {
        let n = self.len.swap(0, Ordering::AcqRel);
        // SAFETY: the first `n` bytes were written by `put`.
        let held = unsafe { std::slice::from_raw_parts(self.buf.get().cast::<u8>(), n) };
        if !held.is_empty() {
            let _ = sys::write(fd, held);
        }
    }
}

/// The lines of this process. A child gets a copy at the fork.
static LINES: Lines = Lines::new();

/// Hold a piece of a line for the standard error of the payload. No
/// allocation.
pub(crate) fn put(bytes: &[u8]) {
    LINES.put(bytes);
}

/// In the child, after the last setup step: write the held lines to the
/// standard error of the payload. No allocation.
pub(crate) fn flush() {
    LINES.flush_to(2);
}

#[cfg(test)]
mod tests;
