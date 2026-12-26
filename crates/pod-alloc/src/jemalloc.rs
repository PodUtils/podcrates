//! jemalloc: two arenas, a purge one second after a free, and no huge page.

use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{CStr, c_char};
use core::ptr;

use tikv_jemalloc_sys as sys;
use tikv_jemallocator::Jemalloc;

/// The allocator that this build has.
pub const NAME: &str = "jemalloc";

/// The settings that jemalloc reads at its start. `thp:never` is a madvise
/// of its own memory, not a switch of the process.
const CONF: &CStr = c"narenas:2,dirty_decay_ms:1000,muzzy_decay_ms:0,thp:never,abort_conf:false";

#[repr(transparent)]
struct Conf(*const c_char);
// SAFETY: the pointer is to a constant that nothing writes.
unsafe impl Sync for Conf {}

// jemalloc has a weak symbol of this name: this one takes its place.
#[used]
#[unsafe(export_name = "_rjem_malloc_conf")]
static MALLOC_CONF: Conf = Conf(CONF.as_ptr());

/// The allocator for `#[global_allocator]`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Alloc;

// SAFETY: each call goes to jemalloc with the caller's own contract.
unsafe impl GlobalAlloc for Alloc {
    #[inline]
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the contract of the caller.
        unsafe { Jemalloc.alloc(layout) }
    }
    #[inline]
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the contract of the caller.
        unsafe { Jemalloc.alloc_zeroed(layout) }
    }
    #[inline]
    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        crate::freed(layout.size());
        // SAFETY: the contract of the caller.
        unsafe { Jemalloc.dealloc(block, layout) }
    }
    #[inline]
    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        // SAFETY: the contract of the caller.
        unsafe { Jemalloc.realloc(block, layout, size) }
    }
}

pub(crate) fn idle() {
    // 4096 is MALLCTL_ARENAS_ALL. A call that fails leaves the memory where
    // it is, and the timed purge gives it back later.
    for name in [c"thread.tcache.flush", c"arena.4096.purge"] {
        // SAFETY: both names take no value and give none.
        unsafe { sys::mallctl(name.as_ptr(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), 0) };
    }
}
