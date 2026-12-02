//! The signals of the list (`sys::PROXIED_SIGNALS`) to the launcher before
//! its block (T-1032).
//!
//! The launcher cannot block the list before the entry: the entry is a
//! function of the caller, and its child (`std::process::Command` of Rust)
//! takes the mask of the thread through `execve` (C862). Without a block, a
//! signal of the list with its default action ends the launcher. So the
//! launcher catches the list from its first statement until its block: the
//! handler keeps each signal, and the launcher gives each one to the payload
//! after the block. A handler, not `SIG_IGN`: `execve` sets a caught signal
//! back to its default action, and keeps an ignored one ignored.

use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};

use pod_hostprobe::sys;

/// Each signal of the list that came while the handler was in place, as a
/// mask of `sys::sigbit`. Each number of the list is below 33 on each
/// architecture, so 32 bits are enough, also on a 32-bit target.
static CAUGHT: AtomicU32 = AtomicU32::new(0);
/// The pid of the launcher. A child of the entry before its `execve` takes
/// the handler too, and gets the default action, as with no handler.
static LAUNCHER: AtomicI32 = AtomicI32::new(0);

/// The numbers of the signals of the list.
fn listed() -> impl Iterator<Item = i32> {
    (1..=32i32).filter(|n| sys::PROXIED_SIGNALS & sys::sigbit(*n as u64) != 0)
}

/// Set the action of `sig` to `handler`. Async-signal-safe.
fn set_action(sig: i32, handler: libc::sighandler_t) {
    // SAFETY: an all-zero `sigaction` is a valid value of the C type, with
    // an empty mask; `sigaction` reads it and writes nothing back here.
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = handler;
        // A slow system call of the entry continues after the handler.
        act.sa_flags = libc::SA_RESTART;
        libc::sigaction(sig, &act, std::ptr::null_mut());
    }
}

extern "C" fn on_signal(sig: libc::c_int) {
    // SAFETY: `getpid` and `kill` are async-signal-safe and have no
    // precondition.
    let pid = unsafe { libc::getpid() };
    if pid == LAUNCHER.load(Ordering::Relaxed) {
        CAUGHT.fetch_or(sys::sigbit(sig as u64) as u32, Ordering::Relaxed);
        return;
    }
    // Another process: the default action. The signal is blocked while its
    // handler runs, so the kernel gives it again at the return.
    set_action(sig, libc::SIG_DFL);
    // SAFETY: as above.
    unsafe { libc::kill(pid, sig) };
}

/// Catch the list in this process, and unblock the list in this thread: a
/// payload of the entry then starts with the list unblocked, also when the
/// thread of the caller blocked it. Call it once, in the launcher, before
/// each other step.
pub(super) fn install() {
    CAUGHT.store(0, Ordering::Relaxed);
    // SAFETY: as in `on_signal`.
    LAUNCHER.store(unsafe { libc::getpid() }, Ordering::Relaxed);
    let handler = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    for sig in listed() {
        set_action(sig, handler);
    }
    let mut mask = 0u64;
    if sys::sigblock(0, &mut mask).is_ok() {
        let _ = sys::sigrestore(mask & !sys::PROXIED_SIGNALS);
    }
}

/// Put the default action of the list back, and give the signals that the
/// handler kept. Call it after the block of the list: a signal from then on
/// waits for the signalfd, and the default action of each signal of the
/// list is no ignore, so the change drops no signal that waits.
pub(super) fn release() -> Vec<u32> {
    for sig in listed() {
        set_action(sig, libc::SIG_DFL);
    }
    let caught = CAUGHT.swap(0, Ordering::Relaxed);
    listed().filter(|n| caught & sys::sigbit(*n as u64) as u32 != 0).map(|n| n as u32).collect()
}
