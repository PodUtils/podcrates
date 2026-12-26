//! mimalloc: a first arena with no huge page, and a purge of each free page.

extern crate alloc;

use alloc::boxed::Box;
use core::alloc::{GlobalAlloc, Layout};
use core::ffi::{CStr, c_char, c_int, c_void};
use core::ptr;
use core::sync::atomic::{AtomicU8, Ordering};

use mimalloc::{MiMalloc, sys};

/// The allocator that this build has.
pub const NAME: &str = "mimalloc";

/// The least address space of the first arena that is worth a try.
const LEAST: usize = 64 << 20;
/// The most: 64 GiB, and less on a target of 32 bits.
const MOST: usize = if usize::BITS >= 64 { 64 << 30 } else { 256 << 20 };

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

/// mimalloc reads the environment in a constructor of the priority 101, before
/// the first allocation. This one comes before it.
#[used]
#[unsafe(link_section = ".init_array.00100")]
static EARLY: extern "C" fn() = early;

extern "C" fn early() {
    ready();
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
    // SAFETY: each option takes any number, and mimalloc starts itself.
    unsafe {
        // 0 at the start of mimalloc would set PR_SET_THP_DISABLE, which each
        // child process inherits.
        sys::mi_option_set(sys::mi_option_allow_thp, 1);
        // The secure mode takes these and the one above from the environment:
        // a value that is set here stays.
        sys::mi_option_set(sys::mi_option_verbose, 0);
        sys::mi_option_set(sys::mi_option_show_stats, 0);
        sys::mi_option_set(sys::mi_option_show_errors, 0);
        // A block that grows past 32 MiB would leave the arena.
        sys::mi_option_set(sys::mi_option_remap_threshold, 0);
        sys::mi_process_init();
        // From here 0 only stops the madvise that asks for huge pages.
        sys::mi_option_set(sys::mi_option_allow_thp, 0);
        sys::mi_register_error(Some(fault), ptr::null_mut());
    }
    let (address, data) = (limit(libc::RLIMIT_AS), limit(libc::RLIMIT_DATA));
    // Writable memory counts at once under a limit of the data, and with
    // `vm.overcommit_memory=2`: then each part is made writable at its use.
    // The books of an arena are writable from its start, 3 MiB for each GiB,
    // so the arena is small then.
    let commit = overcommits() && data.is_none();
    let mut space = address_space(address);
    if !commit {
        let room = data.map_or(1 << 30, |data| data.saturating_mul(2).min(1 << 30));
        space = space.min(room as usize).max(LEAST);
    }
    // SAFETY: each option takes any number.
    unsafe {
        if !commit {
            sys::mi_option_set(sys::mi_option_arena_eager_commit, 0);
        }
        if let Some(limit) = address.into_iter().chain(data).min() {
            // The next arenas in small steps, to the end of the limit.
            let step = (limit / 16).clamp(sys::mi_arena_min_size() as u64, 1 << 30);
            sys::mi_option_set(sys::mi_option_arena_reserve, (step / 1024) as _);
        }
    }
    let mut arena = ptr::null_mut();
    // SAFETY: `arena` lives across the call, which writes one id to it.
    while unsafe { sys::mi_reserve_os_memory_ex(space, commit, false, false, &mut arena) } != 0 || arena.is_null() {
        space /= 2;
        if space < LEAST {
            return; // mimalloc asks for a small arena itself
        }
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

/// End the process at a fault that mimalloc finds: a double free, a pointer
/// that is not its own, a broken list. Without this it goes on.
unsafe extern "C" fn fault(code: c_int, _: *mut c_void) {
    if matches!(code, libc::EAGAIN | libc::EFAULT) {
        let words = b"the memory of the program is damaged: a block was freed two times or written after its end\n";
        // SAFETY: the write reads `words` alone, and abort does not return.
        unsafe {
            libc::write(libc::STDERR_FILENO, words.as_ptr().cast(), words.len());
            libc::abort()
        }
    }
}

/// A limit of this process, in bytes; none when it has no such limit.
fn limit(resource: c_int) -> Option<u64> {
    // SAFETY: the struct is plain numbers, and the call writes it.
    unsafe {
        let mut limit: libc::rlimit = core::mem::zeroed();
        // The type of the resource is not one of the same sign in each C library.
        let known = libc::getrlimit(resource as _, &mut limit) == 0 && limit.rlim_cur != libc::RLIM_INFINITY;
        known.then_some(limit.rlim_cur)
    }
}

/// The size of the first arena: the memory of the host, or two times the
/// limit of the container when that is less, so that a program needs no
/// second one. It is address space, and costs no memory until a page is used.
/// With a `limit` of the address space (`ulimit -v`), a quarter of it: the
/// stacks of the threads need the rest.
fn address_space(limit: Option<u64>) -> usize {
    // SAFETY: the struct is plain numbers, and the call writes it.
    let host = unsafe {
        let mut info: libc::sysinfo = core::mem::zeroed();
        match libc::sysinfo(&mut info) {
            0 => (info.totalram as u64).saturating_mul(info.mem_unit.into()),
            _ => 1 << 30,
        }
    };
    let container = [c"/sys/fs/cgroup/memory.max", c"/sys/fs/cgroup/memory/memory.limit_in_bytes"]
        .into_iter()
        .find_map(number)
        .map_or(u64::MAX, |bytes| bytes.saturating_mul(2).max(256 << 20));
    let limit = limit.map_or(u64::MAX, |bytes| bytes / 4);
    let space = usize::try_from(host.max(1 << 30).min(container).min(limit)).unwrap_or(MOST);
    space.clamp(LEAST, MOST)
}

/// Whether the kernel gives address space with no memory behind it. With
/// `vm.overcommit_memory=2` a writable gigabyte would count at once.
fn overcommits() -> bool {
    matches!(number(c"/proc/sys/vm/overcommit_memory"), Some(0 | 1))
}

/// The number at the start of a file of the kernel, with no allocation.
fn number(path: &CStr) -> Option<u64> {
    let mut text = [0u8; 24];
    // SAFETY: the path ends with a NUL, and the read writes into `text` alone.
    let read = unsafe {
        let file = libc::open(path.as_ptr(), libc::O_RDONLY | libc::O_CLOEXEC);
        if file < 0 {
            return None;
        }
        let read = libc::read(file, text.as_mut_ptr().cast(), text.len());
        libc::close(file);
        read
    };
    let digits = text.get(..usize::try_from(read).ok()?)?.split(|byte| !byte.is_ascii_digit()).next()?;
    core::str::from_utf8(digits).ok()?.parse().ok()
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
        crate::freed(layout.size());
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

/// The answer comes from mimalloc's own print of its build, and only when a
/// block of the program is mimalloc's.
pub(crate) fn secure_level() -> Option<u32> {
    let block = core::hint::black_box(Box::new([0u8; 64]));
    // SAFETY: the call only compares the address with the areas of mimalloc.
    if !unsafe { sys::mi_any_heap_contains(block.as_ptr().cast()) } {
        return None;
    }
    let mut level: Option<u32> = None;
    // SAFETY: `read_level` takes the argument as what it is here, and mimalloc
    // calls it before this call returns.
    unsafe { sys::mi_options_print_out(Some(read_level), (&raw mut level).cast()) };
    level
}

unsafe extern "C" fn read_level(line: *const c_char, level: *mut c_void) {
    // SAFETY: mimalloc gives a text that ends with a NUL.
    let line = unsafe { CStr::from_ptr(line) }.to_str().unwrap_or("");
    if let Some((_, value)) = line.split_once("secure level:") {
        let value = value.split_whitespace().next().and_then(|value| value.parse().ok());
        // SAFETY: `level` is the `Option<u32>` of `secure_level`.
        unsafe { *level.cast::<Option<u32>>() = value };
    }
}
