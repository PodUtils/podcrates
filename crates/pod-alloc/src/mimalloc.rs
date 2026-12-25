//! mimalloc: a first arena with no huge page, and a purge of each free page.

use core::alloc::{GlobalAlloc, Layout};
use core::ptr;
use core::sync::atomic::{AtomicU8, Ordering};

use mimalloc::{MiMalloc, sys};

/// The allocator that this build has.
pub const NAME: &str = "mimalloc";

/// The address space of the first arena: 1 GiB as mimalloc itself takes, and
/// less on a target of 32 bits. It costs no memory until a page is used.
const ARENA: usize = if usize::BITS >= 64 { 1 << 30 } else { 128 << 20 };

const NEW: u8 = 0;
const STARTED: u8 = 1;
static STATE: AtomicU8 = AtomicU8::new(NEW);

/// The allocator for `#[global_allocator]`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Alloc;

#[inline(always)]
fn ready() {
    if STATE.load(Ordering::Relaxed) == NEW {
        start();
    }
}

/// Set mimalloc before its first allocation. A second thread that comes here
/// at the same time continues with an allocator that works, and that has its
/// first arena a moment later.
#[cold]
#[inline(never)]
fn start() {
    if STATE.compare_exchange(NEW, STARTED, Ordering::Relaxed, Ordering::Relaxed).is_err() {
        return;
    }
    let space = address_space();
    // SAFETY: each option takes any number, and mimalloc starts itself.
    unsafe {
        // 0 would set PR_SET_THP_DISABLE, which each child process inherits.
        // 2 would give back only whole huge pages, so memory would stay.
        sys::mi_option_set(sys::mi_option_allow_thp, 1);
        sys::mi_option_set(sys::mi_option_arena_reserve, (space / 1024) as _);
    }
    let mut arena = ptr::null_mut();
    // SAFETY: `arena` lives across the call, which writes one id to it.
    let failed = unsafe { sys::mi_reserve_os_memory_ex(space, overcommits(), false, false, &mut arena) } != 0;
    if failed || arena.is_null() {
        return; // mimalloc asks for a smaller arena itself
    }
    let mut size = 0;
    // SAFETY: the id is of the arena above, and `size` lives across the call.
    let area = unsafe { sys::mi_arena_area(arena, &mut size) };
    if !area.is_null() {
        // SAFETY: the range is one mapping of mimalloc. The advice changes no
        // byte of it. A kernel with no huge pages refuses it: no harm.
        unsafe { libc::madvise(area.cast(), size, libc::MADV_NOHUGEPAGE) };
    }
}

/// The size of the first arena. With a limit of the address space
/// (`ulimit -v`), a quarter of it: the stacks of the threads need the rest.
fn address_space() -> usize {
    let mut limit = libc::rlimit { rlim_cur: libc::RLIM_INFINITY, rlim_max: libc::RLIM_INFINITY };
    // SAFETY: `limit` lives across the call, which writes it.
    if unsafe { libc::getrlimit(libc::RLIMIT_AS, &mut limit) } != 0 || limit.rlim_cur == libc::RLIM_INFINITY {
        return ARENA;
    }
    // SAFETY: a constant of mimalloc.
    let least = unsafe { sys::mi_arena_min_size() };
    usize::try_from(limit.rlim_cur / 4).unwrap_or(ARENA).clamp(least, ARENA)
}

/// Whether the kernel gives address space with no memory behind it. With
/// `vm.overcommit_memory=2` a writable gigabyte would count at once.
fn overcommits() -> bool {
    let mut mode = 0u8;
    // SAFETY: the path ends with a NUL, and the read writes one byte at most.
    unsafe {
        let file = libc::open(c"/proc/sys/vm/overcommit_memory".as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
        if file < 0 {
            return false;
        }
        let read = libc::read(file, (&raw mut mode).cast(), 1);
        libc::close(file);
        read == 1 && mode != b'2'
    }
}

// SAFETY: each call goes to mimalloc with the caller's own contract.
unsafe impl GlobalAlloc for Alloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ready();
        // SAFETY: the contract of the caller.
        unsafe { MiMalloc.alloc(layout) }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ready();
        // SAFETY: the contract of the caller.
        unsafe { MiMalloc.alloc_zeroed(layout) }
    }
    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        // SAFETY: the contract of the caller.
        unsafe { MiMalloc.dealloc(block, layout) }
    }
    #[inline]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the contract of the caller.
        unsafe { MiMalloc.realloc(block, layout, size) }
    }
}

pub(crate) fn idle() {
    // SAFETY: a collect is safe on each thread at each time.
    unsafe { sys::mi_collect(true) };
}
