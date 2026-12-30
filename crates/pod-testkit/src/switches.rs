//! A gate of no blocking call in a hot path (T-838, VF-3 of the ingest
//! study). A call that blocks (a read of a file, a wait on a lock, a sleep,
//! a write to a full pipe) gives up the processor: the kernel counts a
//! voluntary switch of context for the thread. [`count`] gives the
//! voluntary switches of this thread while a closure runs, so that a test
//! holds one turn of a state machine to none. A switch
//! that the scheduler forces (the time slice ended) is involuntary and does
//! not count.
//!
//! Linux only (`getrusage(RUSAGE_THREAD)`); elsewhere the count is `None`.
//! Under a user-mode emulator (qemu-user) the count is `None` too: the
//! emulator blocks for its own work (a translation of code, a lock of its
//! own), and the thread counts those switches.
//!
//! A page fault can also give up the processor, and it is not a call of
//! the code: a major fault waits for the disk, and a minor fault waits for
//! a page that the kernel migrates (compaction under load) or locks. A
//! gate warms its path first, so that the closure makes no fault of its
//! own. [`count`] subtracts the faults of the thread (major and minor) from
//! its voluntary switches. A fault in the same sample can hide a wait.
//! A read from the page cache can complete without a switch.
//!
//! For a computation that needs only the allocator, [`assert_computes`]
//! checks the calls themselves on native Linux.
//!
//! Put each switch-count gate in a test binary of its own, with no other test. The
//! threads of one process share the lock of the address space and the lock
//! of the allocator: musl's allocator unmaps and maps its groups while the
//! closure runs, and when another test thread holds the lock of the address
//! space, the call sleeps and counts as a voluntary switch (T-1082).

/// The value of `f`, and the voluntary switches of context of this thread
/// while it ran, less its page faults; `None` where the system does
/// not count them or an emulator runs the test.
pub fn count<R>(f: impl FnOnce() -> R) -> (R, Option<u64>) {
    let before = usage();
    let value = f();
    let after = usage();
    if crate::host::emulated() {
        return (value, None);
    }
    let switches = before.zip(after).map(|((sb, fb), (sa, fa))| {
        let faults = fa.saturating_sub(fb);
        sa.saturating_sub(sb).saturating_sub(faults)
    });
    (value, switches)
}

/// The voluntary switches and the page faults (major and minor) of this thread.
#[cfg(target_os = "linux")]
fn usage() -> Option<(u64, u64)> {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::zeroed();
    // SAFETY: `usage` is a valid place for one `rusage`, which the call
    // fills; RUSAGE_THREAD reads the counts of the calling thread.
    let rc = unsafe { libc::getrusage(libc::RUSAGE_THREAD, usage.as_mut_ptr()) };
    if rc != 0 {
        return None;
    }
    // SAFETY: the call returned 0, so it filled `usage`.
    let usage = unsafe { usage.assume_init() };
    let faults = usage.ru_majflt.checked_add(usage.ru_minflt)?;
    Some((u64::try_from(usage.ru_nvcsw).ok()?, u64::try_from(faults).ok()?))
}

#[cfg(not(target_os = "linux"))]
fn usage() -> Option<(u64, u64)> {
    None
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;

    #[test]
    fn a_sleep_counts_and_a_computation_does_not() {
        if crate::host::emulated() {
            eprintln!("skipped: an emulator blocks for its own work, so the count is None");
            assert_eq!(count(|| ()).1, None);
            return;
        }
        let nap = || std::thread::sleep(std::time::Duration::from_millis(2));
        nap();
        let ((), slept) = count(|| (0..8).for_each(|_| nap()));
        assert!(slept.unwrap() >= 1, "a sleep gives up the processor");
        let (sum, computed) = count(|| (0..200_000u64).map(std::hint::black_box).sum::<u64>());
        assert_eq!(sum, 199_999 * 200_000 / 2);
        assert_eq!(computed, Some(0), "a computation blocks on nothing");
    }
}

#[cfg(target_os = "linux")]
mod calls;

/// Call from a named test thread. Each native Linux child runs the test
/// from the start. Keep the order of calls the same in each run.
/// After setup the child permits
/// only memory management and exit in the computation. A sleep, a lock
/// wait and a file read fail even when the file is in the page cache.
/// If the host refuses the filter, the child uses [`count`]. Other targets
/// and emulators check the return value alone.
pub fn assert_computes<F: FnOnce() -> bool>(prepare: impl FnOnce() -> F) {
    #[cfg(target_os = "linux")]
    if !crate::host::emulated() {
        return calls::check(prepare);
    }
    assert!(prepare()(), "the computation failed");
}
