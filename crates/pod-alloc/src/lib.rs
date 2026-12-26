//! The one memory allocator of the static Linux binaries of PodUtils, with
//! its settings.
//!
//! ```
//! #[global_allocator]
//! static ALLOC: pod_alloc::Alloc = pod_alloc::Alloc;
//! ```
//!
//! On Linux with musl, [`Alloc`] is mimalloc in its secure mode. On powerpc64
//! and on each other target, it is the allocator of the system. [`NAME`] says
//! which one.
//!
//! The crate sets the allocator at the first allocation. It starts no
//! thread, and it changes no attribute of the process: a program that this
//! one starts gets the same huge pages as before.
//!
//! An allocator keeps the memory that a program freed, for as long as its
//! threads sleep. A program on tokio builds its runtime with `runtime` (the
//! feature `tokio`), and the memory goes back to the kernel when the work
//! pauses. Another program calls [`idle`].
#![no_std]
#![forbid(unsafe_op_in_unsafe_fn)]

use core::sync::atomic::{AtomicUsize, Ordering};

#[cfg(all(
    target_os = "linux",
    target_env = "musl",
    not(target_arch = "powerpc64"),
    not(pod_alloc = "system"),
    not(miri),
    feature = "mimalloc"
))]
#[path = "mimalloc.rs"]
mod chosen;
#[cfg(not(all(
    target_os = "linux",
    target_env = "musl",
    not(target_arch = "powerpc64"),
    not(pod_alloc = "system"),
    not(miri),
    feature = "mimalloc"
)))]
#[path = "system.rs"]
mod chosen;

pub use chosen::{Alloc, NAME};

#[cfg(feature = "tokio")]
mod runtime;
#[cfg(feature = "tokio")]
pub use runtime::runtime;

/// The clock of the frees: each look of a runtime moves `now`, and a free
/// copies it to `last`. So each runtime sees the frees since its own look.
#[repr(align(64))]
#[allow(dead_code)]
struct Frees {
    now: AtomicUsize,
    last: AtomicUsize,
}

static FREES: Frees = Frees { now: AtomicUsize::new(1), last: AtomicUsize::new(0) };

/// Note the free of a block of a kilobyte or more. Both numbers are read each
/// time and written one time for each look, so the threads share their line.
#[inline(always)]
#[allow(dead_code)]
fn freed(size: usize) {
    if size >= 1024 {
        let now = FREES.now.load(Ordering::Relaxed);
        if FREES.last.load(Ordering::Relaxed) != now {
            FREES.last.store(now, Ordering::Relaxed);
        }
    }
}

/// The level of [`secure_level`] in a binary that ships: 4 where the crate has
/// mimalloc, by the target and not by the features of the build.
pub const SHIPS: Option<u32> = if cfg!(all(
    target_os = "linux",
    target_env = "musl",
    not(target_arch = "powerpc64"),
    not(pod_alloc = "system"),
    not(miri)
)) {
    Some(4)
} else {
    None
};

/// Ask the allocator of this program which level of its secure mode it runs:
/// `Some(4)` for the whole mode, `Some(0)` for mimalloc with no checks. `None`
/// when a block of the program is not of mimalloc, as in a program that has no
/// `#[global_allocator]` of this crate. A test of each binary compares it with
/// [`SHIPS`].
pub fn secure_level() -> Option<u32> {
    chosen::secure_level()
}

/// Give the memory that the program freed back to the kernel.
///
/// Call it when the work ends, not after each request: the next allocations
/// ask the kernel for memory again. It works on the memory of the calling
/// thread and on the memory that no thread holds, so call it on each thread
/// that did the work. [`runtime`] does that for the threads of tokio. It does
/// nothing with the allocator of the system.
pub fn idle() {
    chosen::idle();
}
