//! The signals of a provision: a handler that writes the number of the
//! signal into a pipe, and one thread that reads the pipe and runs the undo
//! steps. The handler does one `write` only, which is async-signal-safe;
//! the steps run on a normal thread, so a step can allocate and lock.
//!
//! The list is not `pod_hostprobe::sys::PROXIED_SIGNALS` of
//! `pod-supervise`: that list holds the signals that a launcher gives to
//! its payload, and this crate depends on no other pod crate.

use std::io::{self, Read};
use std::os::fd::IntoRawFd;
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};

use super::{Steps, hold, undo, wait_for_the_end};

/// The signals that stop a provision: an interrupt of the terminal, a stop
/// of a service manager, and the end of the terminal.
pub const SIGNALS: [i32; 3] = [libc::SIGINT, libc::SIGTERM, libc::SIGHUP];

/// The write end of the pipe of the handler; -1 before the first guard.
/// The end is not blocking: a full pipe drops a byte, and a signal that
/// came before it already stops the process.
static PIPE: AtomicI32 = AtomicI32::new(-1);
/// A signal started the end of the process.
static STOPPING: AtomicBool = AtomicBool::new(false);

/// The live provisions in the order of their start, and the action of each
/// signal before the first of them.
struct Live {
    list: Vec<Weak<Mutex<Steps>>>,
    earlier: Vec<(libc::c_int, libc::sigaction)>,
}

static LIVE: Mutex<Live> = Mutex::new(Live { list: Vec::new(), earlier: Vec::new() });

fn live() -> std::sync::MutexGuard<'static, Live> {
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

extern "C" fn on_signal(sig: libc::c_int) {
    let fd = PIPE.load(Ordering::Relaxed);
    if fd >= 0 {
        let byte = sig as u8;
        // SAFETY: `write` is async-signal-safe, and `byte` lives for the
        // call. A write that succeeds does not change `errno`; the pipe
        // fails only when it is full.
        unsafe { libc::write(fd, (&raw const byte).cast(), 1) };
    }
}

/// The action of `sig`; with `new`, set it too.
fn action(sig: libc::c_int, new: Option<&libc::sigaction>) -> io::Result<libc::sigaction> {
    // SAFETY: an all-zero `sigaction` is a valid value of the C type, and
    // `sigaction` reads `new` and writes `old` only.
    unsafe {
        let mut old: libc::sigaction = std::mem::zeroed();
        let new = new.map_or(std::ptr::null(), |n| n as *const libc::sigaction);
        if libc::sigaction(sig, new, &mut old) != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(old)
    }
}

/// Catch each signal of the list that is not ignored, and keep its
/// earlier action.
fn install(earlier: &mut Vec<(libc::c_int, libc::sigaction)>) -> io::Result<()> {
    // SAFETY: as in `action`.
    let mut act: libc::sigaction = unsafe { std::mem::zeroed() };
    act.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    // A slow system call of the caller continues after the handler.
    act.sa_flags = libc::SA_RESTART;
    for sig in SIGNALS {
        let old = action(sig, None)?;
        if old.sa_sigaction == libc::SIG_IGN {
            continue;
        }
        action(sig, Some(&act))?;
        earlier.push((sig, old));
    }
    Ok(())
}

/// Put back each action that [`install`] kept.
fn restore(earlier: &mut Vec<(libc::c_int, libc::sigaction)>) {
    for (sig, old) in earlier.drain(..) {
        let _ = action(sig, Some(&old));
    }
}

/// Make the pipe and its thread, once for the process.
fn watch() -> io::Result<()> {
    if PIPE.load(Ordering::Relaxed) >= 0 {
        return Ok(());
    }
    let (mut read, write) = UnixStream::pair()?;
    write.set_nonblocking(true)?;
    std::thread::Builder::new().name("pod-provision".into()).spawn(move || {
        let mut byte = [0u8];
        loop {
            match read.read(&mut byte) {
                Ok(1) => stop(libc::c_int::from(byte[0])),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                _ => return,
            }
        }
    })?;
    // The write end lives for the process: the handler can run at any time.
    PIPE.store(write.into_raw_fd(), Ordering::Relaxed);
    Ok(())
}

/// Record a new live provision; the first one catches the signals.
pub(super) fn enter(steps: &Arc<Mutex<Steps>>) -> io::Result<()> {
    let mut live = live();
    if STOPPING.load(Ordering::Relaxed) {
        drop(live);
        wait_for_the_end();
    }
    live.list.retain(|w| w.strong_count() > 0);
    if live.list.is_empty() {
        watch()?;
        let mut earlier = Vec::new();
        if let Err(e) = install(&mut earlier) {
            restore(&mut earlier);
            return Err(e);
        }
        live.earlier = earlier;
    }
    live.list.push(Arc::downgrade(steps));
    Ok(())
}

/// Forget a provision; after the last one, the signals have their earlier
/// actions again.
pub(super) fn leave(steps: &Arc<Mutex<Steps>>) {
    let mut live = live();
    let gone = Arc::as_ptr(steps);
    live.list.retain(|w| w.strong_count() > 0 && w.as_ptr() != gone);
    if live.list.is_empty() {
        let mut earlier = std::mem::take(&mut live.earlier);
        restore(&mut earlier);
    }
}

/// Run the steps of each live provision, the last first, then end the
/// process with `sig`. A signal with no live provision goes to the action
/// that [`leave`] put back.
fn stop(sig: libc::c_int) {
    let provisions: Vec<Arc<Mutex<Steps>>> = {
        let live = live();
        if live.list.is_empty() {
            // SAFETY: `raise` has no precondition.
            unsafe { libc::raise(sig) };
            return;
        }
        STOPPING.store(true, Ordering::Relaxed);
        live.list.iter().filter_map(Weak::upgrade).collect()
    };
    // One lock at a time: a make of the caller that holds another guard
    // ends, and each later make waits for the end.
    for steps in provisions.iter().rev() {
        let mut steps = hold(steps);
        steps.ended = true;
        undo(&mut steps);
    }
    // SAFETY: an all-zero `sigaction` with `SIG_DFL` is the default action;
    // the mask calls read a set that this frame owns.
    unsafe {
        let mut act: libc::sigaction = std::mem::zeroed();
        act.sa_sigaction = libc::SIG_DFL;
        libc::sigaction(sig, &act, std::ptr::null_mut());
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        libc::sigaddset(&mut set, sig);
        libc::pthread_sigmask(libc::SIG_UNBLOCK, &set, std::ptr::null_mut());
        libc::raise(sig);
    }
    // The default action of each signal of the list ends the process; this
    // line runs only when a later handler of the caller took the signal.
    std::process::exit(128 + sig);
}
